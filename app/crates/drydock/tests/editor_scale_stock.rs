// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool's box in the editor with boards and panels in the selection
//! (`docs/specs/m21-stock-scale-box.md`). Their own handles are in `editor_resize.rs`.

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::board::{BoardParams, EndCut, PanelParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::select::{Entity, instance_segments};
use drydock_kernel::stock_items::StockItem;
use drydock_kernel::tools::scale::ScaleStage;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::Unit;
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

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
}

fn has(lines: &[(DVec3, DVec3)], (a, b): (DVec3, DVec3)) -> bool {
    let near = |p: DVec3, q: DVec3| p.distance(q) < 1e-6;
    lines
        .iter()
        .any(|&(p, q)| near(p, a) && near(q, b) || near(p, b) && near(q, a))
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    /// Seen from a corner, so that no two handles of the box are at the same place.
    fn new() -> World {
        let mut camera = Camera::default();
        camera.set_standard_view(StandardView::Iso);
        camera.projection = Projection::Parallel;
        camera.zoom_extents(
            &Bounds {
                min: DVec3::splat(-1.0),
                max: DVec3::splat(1.5),
            },
            800.0 / 600.0,
        );
        World {
            model: Model::new(),
            editor: Editor::new(),
            view: Viewport {
                camera,
                size_px: (800.0, 600.0),
            },
        }
    }

    fn part(&mut self, params: impl Into<PartParams>, at: DVec3) -> InstanceId {
        let at = DMat4::from_translation(at);
        self.model
            .add_board(BodyId::Root, &params.into(), at, &mut ModelEdit::new())
            .unwrap()
    }

    /// A board along +x from `at`, its ends cut at `miters`.
    fn board(&mut self, length: f64, miters: [f64; 2], at: DVec3) -> InstanceId {
        let oak = StockItem::board("Oak", T, W);
        let stock = self
            .model
            .add_stock_item(oak, &mut ModelEdit::new())
            .unwrap();
        let mut params = BoardParams::new(stock, length);
        params.ends = miters.map(|miter| EndCut::new(miter, 0.0));
        self.part(params, at)
    }

    fn line(&mut self, a: DVec3, b: DVec3) {
        let mut undo = UndoStack::new();
        let mut target = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut target, &[(a, b)], "Draw").expect("draw");
    }

    /// Two boards whose ends don't line up, in a box from the origin to (1, 0.6, `T`).
    fn pair() -> (World, [InstanceId; 2]) {
        let mut w = World::new();
        let parts = [
            w.board(1.0, [45.0, -45.0], DVec3::ZERO),
            w.board(0.6, [0.0, 0.0], v(0.2, 0.5, 0.0)),
        ];
        w.scale(parts.map(Entity::Instance).to_vec());
        (w, parts)
    }

    fn scale(&mut self, selection: Vec<Entity>) {
        self.editor.select(selection);
        self.editor.set_tool(Tool::Scale);
    }

    fn move_to(&mut self, p: DVec3) -> DVec2 {
        let c = self.view.project(p).expect("visible");
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
        c
    }

    fn click(&mut self, p: DVec3) -> bool {
        let c = self.move_to(p);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1)
    }

    /// Grab the box's handle at `p`.
    #[track_caller]
    fn grab(&mut self, p: DVec3) {
        assert!(!self.click(p));
        assert_eq!(self.stage(), ScaleStage::Drag);
    }

    fn stage(&self) -> ScaleStage {
        self.editor.scale_tool().expect("scale tool").stage()
    }

    fn enter(&mut self, text: &str) -> bool {
        assert!(self.editor.text(text));
        self.editor.key(EditKey::Enter, &mut self.model)
    }

    fn size(&self, part: InstanceId) -> (f64, Option<f64>) {
        let definition = self.model.root().instance(part).unwrap().definition;
        match self.model.board_params(definition).expect("a part") {
            PartParams::Board(p) => (p.length, None),
            PartParams::Panel(p) => (p.length, Some(p.width)),
        }
    }
}

/// The middle of the pair's box at its right side.
const RIGHT: DVec3 = DVec3::new(1.0, 0.3, T / 2.0);

#[test]
fn dragging_the_box_to_a_line_stores_the_new_lengths() {
    let (mut w, [long, short]) = World::pair();
    w.line(v(1.4, 0.3, T / 2.0), v(1.4, 0.3, 0.5));
    let before = w.model.clone();
    w.grab(RIGHT);
    assert!(w.click(v(1.4, 0.3, T / 2.0)));
    near(w.size(long).0, 1.4);
    near(w.size(short).0, 0.84);
    assert_eq!(w.editor.undo_stack().undo_label(), Some("Scale"));
    assert_eq!(w.editor.message(), None);
    assert!(w.editor.key(EditKey::Undo, &mut w.model));
    assert_eq!(w.model, before);
}

#[test]
fn typed_factors_store_the_new_lengths_and_can_be_typed_again() {
    let (mut w, [long, short]) = World::pair();
    w.grab(RIGHT);
    assert!(w.enter("1.5"));
    near(w.size(long).0, 1.5);
    near(w.size(short).0, 0.9);
    assert!(w.enter("0.5"));
    near(w.size(long).0, 0.5);
    near(w.size(short).0, 0.3);
    assert_eq!(w.editor.undo_stack().undo_count(), 1);
}

#[test]
fn a_board_with_something_else_selected_stores_its_length() {
    let mut w = World::new();
    let board = w.board(1.0, [0.0, 0.0], DVec3::ZERO);
    w.line(v(0.0, 0.6, 0.0), v(1.0, 0.6, 0.0));
    let edge = w.model.root().geometry().edges().next().unwrap().0;
    w.scale(vec![Entity::Edge(edge), Entity::Instance(board)]);
    w.grab(RIGHT);
    assert!(w.enter("1.5"));
    near(w.size(board).0, 1.5);
    let far = w.model.root().geometry().vertices();
    near(far.map(|(_, p)| p.position.x).fold(0.0, f64::max), 1.5);
}

/// While dragging, the lines shown for the boards are the ones they get: cuts at 45 degrees,
/// not stretched with the box.
#[test]
fn the_preview_keeps_the_end_cuts() {
    let (mut w, parts) = World::pair();
    w.line(v(1.4, 0.3, T / 2.0), v(1.4, 0.3, 0.5));
    w.grab(RIGHT);
    let still = w.editor.preview();
    for part in parts {
        for line in instance_segments(&w.model, BodyId::Root, part) {
            assert!(has(&still, line), "{line:?} before the first move");
        }
    }
    w.move_to(v(1.4, 0.3, T / 2.0));
    let shown = w.editor.preview();
    assert!(w.click(v(1.4, 0.3, T / 2.0)));
    let mut lines = 0;
    for part in parts {
        for line in instance_segments(&w.model, BodyId::Root, part) {
            assert!(has(&shown, line), "{line:?} isn't in the preview");
            lines += 1;
        }
    }
    // The box's twelve edges and the boards', nothing stretched beside them.
    assert_eq!(shown.len(), lines + 12);
    assert!(w.editor.preview().is_empty());
}

#[test]
fn a_size_a_panel_can_not_have_is_refused_and_says_why() {
    let mut w = World::new();
    let board = w.board(0.6, [0.0, 0.0], v(0.2, 0.5, 0.0));
    let ply = StockItem::sheet("Ply", T, 1.2, 1.2);
    let ply = w.model.add_stock_item(ply, &mut ModelEdit::new()).unwrap();
    let panel = w.part(PanelParams::new(ply, 1.0, 0.4), DVec3::ZERO);
    w.scale(vec![Entity::Instance(board), Entity::Instance(panel)]);
    let before = w.model.clone();
    w.grab(RIGHT);
    assert!(!w.enter("1.5"));
    assert_eq!(
        w.editor.message(),
        Some("A panel would outgrow its sheet, or a board be too short for its cuts")
    );
    assert_eq!(w.model, before);
    assert_eq!(w.stage(), ScaleStage::Drag);
    assert!(w.enter("1.1"));
    assert_eq!(w.editor.message(), None);
    near(w.size(panel).0, 1.1);
    near(w.size(panel).1.unwrap(), 0.4);
    near(w.size(board).0, 0.66);
}

#[test]
fn escape_drops_the_preview() {
    let (mut w, _) = World::pair();
    let before = w.model.clone();
    w.grab(RIGHT);
    w.move_to(v(1.3, 0.3, T / 2.0));
    w.editor.key(EditKey::Cancel, &mut w.model);
    assert!(w.editor.preview().is_empty());
    assert_eq!(w.model, before);
}
