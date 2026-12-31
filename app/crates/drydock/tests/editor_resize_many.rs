// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool in the editor with several boards and panels selected
//! (`docs/specs/m21-stock-scale-many.md`). One part is in `editor_resize.rs`.

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::board::{BoardParams, PanelParams, PartParams};
use drydock_kernel::infer::Snap;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::StockItem;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

/// The boards' width and thickness.
const W: f64 = 0.1;
const T: f64 = 0.04;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// From the top, about 200 pixels to the metre.
fn view() -> Viewport {
    let mut camera = Camera::default();
    camera.set_standard_view(StandardView::Top);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::splat(-1.5),
            max: DVec3::splat(1.5),
        },
        800.0 / 600.0,
    );
    Viewport {
        camera,
        size_px: (800.0, 600.0),
    }
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
}

fn text(label: &'static str, value: &str) -> (&'static str, String) {
    (label, value.to_string())
}

/// Parts in the root body and the editor. Millimetres.
struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    fn new() -> World {
        let mut model = Model::new();
        model
            .set_length_format(
                LengthFormat::Decimal {
                    unit: Unit::Millimeter,
                    decimals: 0,
                },
                &mut ModelEdit::new(),
            )
            .unwrap();
        World {
            model,
            editor: Editor::new(),
            view: view(),
        }
    }

    fn add(&mut self, params: PartParams, transform: DMat4) -> InstanceId {
        self.model
            .add_board(BodyId::Root, &params, transform, &mut ModelEdit::new())
            .unwrap()
    }

    /// A board along +x from `at`.
    fn board(&mut self, length: f64, at: DVec3) -> InstanceId {
        let oak = StockItem::board("Oak", T, W);
        let stock = self
            .model
            .add_stock_item(oak, &mut ModelEdit::new())
            .unwrap();
        self.add(
            BoardParams::new(stock, length).into(),
            DMat4::from_translation(at),
        )
    }

    /// A panel 1 m along +x and `width` along +y from `at`.
    fn panel(&mut self, width: f64, at: DVec3) -> InstanceId {
        let ply = StockItem::sheet("Ply", 0.018, 2.4, 1.2);
        let stock = self
            .model
            .add_stock_item(ply, &mut ModelEdit::new())
            .unwrap();
        self.add(
            PanelParams::new(stock, 1.0, width).into(),
            DMat4::from_translation(at),
        )
    }

    fn scale(&mut self, parts: &[InstanceId]) {
        self.editor
            .select(parts.iter().map(|&p| Entity::Instance(p)).collect());
        self.editor.set_tool(Tool::Scale);
    }

    /// Two boards ending at x = 1, of 1 m and 0.6 m, selected with the Scale tool.
    fn pair() -> (World, [InstanceId; 2]) {
        let mut w = World::new();
        let parts = [w.board(1.0, DVec3::ZERO), w.board(0.6, v(0.4, 0.5, 0.0))];
        w.scale(&parts);
        (w, parts)
    }

    /// Grab the pair's handle, between the two ends.
    fn grab_pair(&mut self) {
        assert!(!self.click(v(1.0, (0.5 + W) / 2.0, T / 2.0)));
        assert!(self.editor.resize_drag().is_some(), "grabbed");
    }

    fn px(&self, p: DVec3) -> DVec2 {
        self.view.project(p).expect("visible")
    }

    fn move_to(&mut self, p: DVec3) {
        let c = self.px(p);
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
    }

    fn click(&mut self, p: DVec3) -> bool {
        self.move_to(p);
        let c = self.px(p);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1)
    }

    fn enter(&mut self, text: &str) -> bool {
        assert!(self.editor.text(text));
        self.editor.key(EditKey::Enter, &mut self.model)
    }

    fn params(&self, part: InstanceId) -> PartParams {
        let definition = self.model.root().instance(part).unwrap().definition;
        self.model.board_params(definition).expect("a part").clone()
    }

    fn length(&self, part: InstanceId) -> f64 {
        match self.params(part) {
            PartParams::Board(p) => p.length,
            PartParams::Panel(p) => p.length,
        }
    }

    fn width(&self, part: InstanceId) -> f64 {
        match self.params(part) {
            PartParams::Board(_) => panic!("a board"),
            PartParams::Panel(p) => p.width,
        }
    }

    fn measurement(&self) -> (&'static str, String) {
        self.editor.measurement(&self.model).expect("a measurement")
    }

    fn undo_count(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }
}

#[test]
fn boards_that_line_up_at_one_side_get_one_handle_there() {
    let (w, _) = World::pair();
    let grips = w.editor.resize_grips(&w.model);
    assert_eq!(grips.len(), 1);
    assert!(grips[0].center.distance(v(1.0, (0.5 + W) / 2.0, T / 2.0)) < 1e-9);
    assert!(w.editor.resizes(&w.model));
    assert_eq!(
        w.editor.resize_hint(&w.model),
        Some("Drag a handle to resize the parts.")
    );
}

#[test]
fn boards_that_dont_line_up_keep_the_box() {
    let mut w = World::new();
    let parts = [w.board(1.0, DVec3::ZERO), w.board(0.5, v(0.2, 0.5, 0.0))];
    w.scale(&parts);
    assert!(w.editor.resize_grips(&w.model).is_empty());
    assert!(!w.editor.resizes(&w.model));
    assert!(w.editor.resize_hint(&w.model).is_none());
    assert_eq!(w.measurement().0, "Scale");
}

#[test]
fn dragging_to_a_line_moves_every_end_by_the_same_distance() {
    let (mut w, [long, short]) = World::pair();
    let mut undo = UndoStack::new();
    let mut target = Target {
        model: &mut w.model,
        body: BodyId::Root,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &[(v(1.3, 0.4, 0.0), v(1.3, 1.4, 0.0))], "Line").unwrap();
    w.grab_pair();
    w.move_to(v(1.27, 0.65, 0.0));
    let hint = w.editor.hint().expect("snapped");
    assert!(matches!(hint.snap, Snap::OnEdge(_)), "{:?}", hint.snap);
    assert_eq!(w.editor.preview().len(), 24);
    assert_eq!(w.measurement(), text("Longer by", "300mm"));
    assert!(w.click(v(1.27, 0.65, 0.0)));
    near(w.length(long), 1.3);
    near(w.length(short), 0.9);
    assert_eq!(w.undo_count(), 1);
    // Both stay selected, with the handle at the new ends.
    assert_eq!(w.editor.selection().len(), 2);
    let grips = w.editor.resize_grips(&w.model);
    assert_eq!(grips.len(), 1);
    near(grips[0].center.x, 1.3);
}

#[test]
fn a_typed_amount_goes_to_each_board() {
    let (mut w, [long, short]) = World::pair();
    w.grab_pair();
    w.move_to(v(0.8, 0.3, 0.0));
    assert!(w.enter("50"));
    near(w.length(long), 0.95);
    near(w.length(short), 0.55);
    assert_eq!(w.measurement(), text("Shorter by", "50mm"));
    assert_eq!(w.undo_count(), 1);
}

#[test]
fn a_board_too_short_for_the_amount_stops_both() {
    let (mut w, [long, short]) = World::pair();
    w.grab_pair();
    assert!(!w.click(v(0.3, 0.3, 0.0)));
    assert_eq!(w.editor.message(), Some("Can't make it that short"));
    near(w.length(long), 1.0);
    near(w.length(short), 0.6);
}

/// A panel 1 m wide and a 1 m board turned to run along +y: their ends line up in y.
fn panel_and_board(panel_first: bool) -> (World, InstanceId, InstanceId) {
    let mut w = World::new();
    let panel = w.panel(1.0, v(-1.0, 0.0, 0.0));
    let board = w.board(1.0, DVec3::ZERO);
    let mut placed = w.model.root().instance(board).unwrap().clone();
    placed.transform = DMat4::from_translation(v(0.5, 0.0, 0.0))
        * DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2);
    w.model
        .set_instance(BodyId::Root, board, placed, &mut ModelEdit::new())
        .unwrap();
    if panel_first {
        w.scale(&[panel, board]);
    } else {
        w.scale(&[board, panel]);
    }
    (w, panel, board)
}

#[test]
fn a_width_and_a_length_together_are_called_longer_and_short() {
    for panel_first in [true, false] {
        let (mut w, panel, board) = panel_and_board(panel_first);
        let grips = w.editor.resize_grips(&w.model);
        assert_eq!(grips.len(), 2);
        let top = grips
            .iter()
            .find(|g| g.out.y > 0.5)
            .expect("the +y side")
            .center;
        w.click(top);
        assert!(!w.click(v(top.x, -0.5, 0.0)));
        assert_eq!(w.editor.message(), Some("Can't make it that short"));
        w.move_to(v(top.x, 1.1, 0.0));
        assert_eq!(w.measurement(), text("Longer by", "100mm"));
        assert!(w.click(v(top.x, 1.1, 0.0)));
        near(w.width(panel), 1.1);
        near(w.length(panel), 1.0);
        near(w.length(board), 1.1);
    }
}

#[test]
fn only_widths_are_called_wider_and_narrow() {
    let mut w = World::new();
    let parts = [
        w.panel(0.5, v(-1.2, 0.0, 0.0)),
        w.panel(0.5, v(0.1, 0.0, 0.0)),
    ];
    w.scale(&parts);
    let grips = w.editor.resize_grips(&w.model);
    assert_eq!(grips.len(), 2);
    let top = grips
        .iter()
        .find(|g| g.out.y > 0.5)
        .expect("the +y side")
        .center;
    w.click(top);
    assert!(!w.click(v(top.x, -0.3, 0.0)));
    assert_eq!(w.editor.message(), Some("Can't make it that narrow"));
    w.move_to(v(top.x, 0.7, 0.0));
    assert_eq!(w.measurement(), text("Wider by", "200mm"));
    assert!(w.click(v(top.x, 0.7, 0.0)));
    near(w.width(parts[0]), 0.7);
    near(w.width(parts[1]), 0.7);
}
