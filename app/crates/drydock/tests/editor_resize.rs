// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool in the editor while one board or panel is selected
//! (`docs/specs/m21-stock-scale-tool.md`). The box is in `editor_scale.rs`.

use drydock::board_info::board_info;
use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock::overlay::{self, Primitive, Style};
use drydock_kernel::board::{BoardParams, PanelParams, PartParams};
use drydock_kernel::cutlist::{Scope, parts};
use drydock_kernel::infer::Snap;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::StockItem;
use drydock_kernel::tools::scale::ScaleStage;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

const CTRL: Modifiers = Modifiers {
    shift: false,
    ctrl: true,
    alt: false,
};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
};

const INCH: f64 = 0.0254;
/// The board's width and thickness.
const W: f64 = 0.1;
const T: f64 = 0.04;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// About 200 pixels to the metre.
fn view(standard: StandardView) -> Viewport {
    let mut camera = Camera::default();
    camera.set_standard_view(standard);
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

/// One part, selected, with the Scale tool, seen from the top. Millimetres.
struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
    /// Where the part is.
    body: BodyId,
    part: InstanceId,
}

impl World {
    fn place(panel: bool, transform: DMat4) -> World {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        let params: PartParams = if panel {
            let ply = StockItem::sheet("Ply", 0.018, 1.2, 0.9);
            PanelParams::new(model.add_stock_item(ply, &mut log).unwrap(), 1.0, 0.5).into()
        } else {
            let oak = StockItem::board("Oak", T, W);
            BoardParams::new(model.add_stock_item(oak, &mut log).unwrap(), 1.0).into()
        };
        let part = model
            .add_board(BodyId::Root, &params, transform, &mut log)
            .unwrap();
        let mut w = World {
            model,
            editor: Editor::new(),
            view: view(StandardView::Top),
            body: BodyId::Root,
            part,
        };
        w.units(LengthFormat::Decimal {
            unit: Unit::Millimeter,
            decimals: 0,
        });
        w.editor.select(vec![Entity::Instance(part)]);
        w.editor.set_tool(Tool::Scale);
        w
    }

    /// 1 m along +x from the origin.
    fn board() -> World {
        World::place(false, DMat4::IDENTITY)
    }

    /// 1 m along +x and 0.5 m along +y from the origin; its sheet is 1.2 m by 0.9 m.
    fn panel() -> World {
        World::place(true, DMat4::IDENTITY)
    }

    fn units(&mut self, format: LengthFormat) {
        self.model
            .set_length_format(format, &mut ModelEdit::new())
            .unwrap();
    }

    fn line(&mut self, a: DVec3, b: DVec3) {
        let mut undo = UndoStack::new();
        let mut target = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut target, &[(a, b)], "Line").unwrap();
    }

    fn px(&self, p: DVec3) -> DVec2 {
        self.view.project(p).expect("visible")
    }

    fn move_how(&mut self, p: DVec3, mods: Modifiers) {
        let c = self.px(p);
        self.editor
            .pointer_move(&mut self.model, &self.view, c, mods);
    }

    fn move_to(&mut self, p: DVec3) {
        self.move_how(p, NONE);
    }

    fn click_how(&mut self, p: DVec3, mods: Modifiers) -> bool {
        self.move_how(p, mods);
        let c = self.px(p);
        self.editor.click(&mut self.model, &self.view, c, mods, 1)
    }

    fn click(&mut self, p: DVec3) -> bool {
        self.click_how(p, NONE)
    }

    fn enter(&mut self, text: &str) -> bool {
        assert!(self.editor.text(text));
        self.editor.key(EditKey::Enter, &mut self.model)
    }

    fn params(&self) -> PartParams {
        let selected = self.editor.selection().to_vec();
        board_info(&self.model, self.body, &selected)
            .expect("the part is still selected")
            .params
    }

    /// What Entity Info shows as Length.
    fn length(&self) -> f64 {
        match self.params() {
            PartParams::Board(p) => p.length,
            PartParams::Panel(p) => p.length,
        }
    }

    fn width(&self) -> f64 {
        match self.params() {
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

    /// Grab the board's end at x = 1.
    fn grab_end(&mut self) {
        assert!(!self.click(v(1.0, W / 2.0, T / 2.0)));
        assert!(self.editor.resize_drag().is_some(), "grabbed");
    }
}

fn text(label: &'static str, value: &str) -> (&'static str, String) {
    (label, value.to_string())
}

// -- which handles ------------------------------------------------------------------------

#[test]
fn a_board_shows_two_handles_and_a_panel_four() {
    let w = World::board();
    assert_eq!(w.editor.resize_grips(&w.model).len(), 2);
    let w = World::panel();
    assert_eq!(w.editor.resize_grips(&w.model).len(), 4);
    assert!(w.editor.resizes(&w.model));
}

#[test]
fn other_tools_and_other_selections_have_none() {
    let mut w = World::board();
    w.line(v(-1.0, -1.0, 0.0), v(-0.5, -1.0, 0.0));
    let edge = w.model.root().geometry().edges().next().unwrap().0;
    w.editor
        .select(vec![Entity::Edge(edge), Entity::Instance(w.part)]);
    assert!(!w.editor.resizes(&w.model));
    assert!(w.editor.resize_grips(&w.model).is_empty());
    assert_eq!(w.measurement().0, "Scale");
    assert!(w.editor.resize_hint(&w.model).is_none());
    w.editor.select(vec![Entity::Instance(w.part)]);
    assert!(w.editor.resizes(&w.model));
    w.editor.set_tool(Tool::Move);
    assert!(!w.editor.resizes(&w.model));
    assert!(w.editor.resize_grips(&w.model).is_empty());
    assert!(w.editor.resize_hint(&w.model).is_none());
}

#[test]
fn the_box_still_scales_a_board_with_something_else() {
    let mut w = World::board();
    w.line(v(0.0, -1.0, 0.0), v(1.0, -1.0, 0.0));
    let edge = w.model.root().geometry().edges().next().unwrap().0;
    w.editor
        .select(vec![Entity::Edge(edge), Entity::Instance(w.part)]);
    w.click(v(1.0, -1.0, T));
    assert_eq!(
        w.editor.scale_tool().map(|t| t.stage()),
        Some(ScaleStage::Drag)
    );
    assert!(w.editor.scale_dragging());
    assert!(!w.editor.resizes(&w.model));
    assert!(w.enter("2"));
    assert_eq!(w.measurement(), text("Scale", "2.000"));
}

#[test]
fn the_handle_under_the_cursor_lights_up() {
    let mut w = World::board();
    w.move_to(v(0.5, 0.5, 0.0));
    assert_eq!(w.editor.resize_hover(), None);
    w.move_to(v(1.02, W / 2.0, T / 2.0));
    assert_eq!(w.editor.resize_hover(), Some(0));
    assert_eq!(w.editor.scale_hover(), None);
    w.move_to(v(-0.02, W / 2.0, T / 2.0));
    assert_eq!(w.editor.resize_hover(), Some(1));
    // The box's corner is no handle here.
    w.move_to(v(1.0, W + 0.06, 0.0));
    assert_eq!(w.editor.resize_hover(), None);
    assert_eq!(w.editor.scale_hover(), None);
}

#[test]
fn a_click_away_from_the_handles_says_so() {
    let mut w = World::board();
    assert!(!w.click(v(0.5, 0.5, 0.0)));
    assert_eq!(w.editor.message(), Some("Click a handle to scale"));
    assert!(!w.editor.scale_dragging());
}

#[test]
fn the_handles_are_drawn_without_a_box() {
    let mut w = World::board();
    w.move_to(v(1.0, W / 2.0, T / 2.0));
    let grips = w.editor.resize_grips(&w.model);
    let drawn = overlay::resize_grips(&grips, w.editor.resize_hover(), None);
    assert_eq!(
        drawn,
        [
            Primitive::Marker {
                at: grips[0].center,
                style: Style::HandleHover
            },
            Primitive::Marker {
                at: grips[1].center,
                style: Style::Handle
            },
        ]
    );
    let at = v(1.3, 0.0, 0.0);
    assert_eq!(
        overlay::resize_grips(&grips, Some(0), Some(at)),
        [Primitive::Marker {
            at,
            style: Style::HandleGrabbed
        }]
    );
}

#[test]
fn the_status_bar_says_what_to_do() {
    let mut w = World::board();
    assert_eq!(
        w.editor.resize_hint(&w.model),
        Some("Drag a handle to resize the part.")
    );
    w.grab_end();
    assert_eq!(
        w.editor.resize_hint(&w.model),
        Some("Click the new end, or type how much and press Enter. Esc cancels.")
    );
}

// -- dragging -----------------------------------------------------------------------------

#[test]
fn dragging_to_a_line_sets_the_length_to_it() {
    let mut w = World::board();
    // Square to the board and off to its side, so only the line itself can be meant.
    w.line(v(1.3, 0.4, 0.0), v(1.3, 1.4, 0.0));
    w.grab_end();
    // Six pixels short of the line, away from its ends and middle.
    w.move_to(v(1.27, 0.65, 0.0));
    let hint = w.editor.hint().expect("snapped");
    assert!(matches!(hint.snap, Snap::OnEdge(_)), "{:?}", hint.snap);
    near(hint.point.x, 1.3);
    assert!(w.click(v(1.27, 0.65, 0.0)));
    near(w.length(), 1.3);
    assert_eq!(w.undo_count(), 1);
    assert!(!w.editor.scale_dragging());
    assert!(w.editor.hint().is_none());
}

#[test]
fn dragging_shorter_snaps_to_a_corner_beside_the_board() {
    let mut w = World::board();
    w.line(v(0.6, 0.5, 0.0), v(0.4, 1.0, 0.0));
    w.grab_end();
    w.move_to(v(0.62, 0.48, 0.0));
    let hint = w.editor.hint().expect("snapped");
    assert!(matches!(hint.snap, Snap::Endpoint(_)), "{:?}", hint.snap);
    assert!(w.click(v(0.62, 0.48, 0.0)));
    near(w.length(), 0.6);
}

#[test]
fn dragging_snaps_to_where_a_line_crosses_another_parts_edge() {
    let mut w = World::board();
    // A second board across the first one's path, its near side at x = 1.3.
    let PartParams::Board(params) = w.params() else {
        panic!("a board")
    };
    let quarter = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2);
    let across = DMat4::from_translation(v(1.3 + W, 0.2, 0.0)) * quarter;
    w.model
        .add_board(
            BodyId::Root,
            &PartParams::Board(params),
            across,
            &mut ModelEdit::new(),
        )
        .unwrap();
    w.line(v(1.0, 0.45, T), v(1.9, 0.45, T));
    w.grab_end();
    w.move_to(v(1.28, 0.44, T));
    let hint = w.editor.hint().expect("snapped");
    assert!(matches!(hint.snap, Snap::Intersection(..)), "{hint:?}");
    assert!(w.click(v(1.28, 0.44, T)));
    near(w.length(), 1.3);
}

#[test]
fn the_cut_list_agrees() {
    let mut w = World::board();
    w.grab_end();
    assert!(w.click(v(1.25, 0.5, 0.0)));
    near(w.length(), 1.25);
    let list = parts(&w.model, &Scope::Model);
    assert_eq!(list.len(), 1);
    near(list[0].size.max_element(), w.length());
}

#[test]
fn away_from_everything_the_end_stays_on_the_boards_line() {
    // A standing board: the ground under the cursor must not pull its top down.
    let mut w = World::place(false, DMat4::from_rotation_y(-std::f64::consts::FRAC_PI_2));
    w.view = view(StandardView::Iso);
    let top = w.editor.resize_grips(&w.model)[0].center;
    near(top.z, 1.0);
    w.click(top);
    let to = v(top.x, top.y, 1.35);
    w.move_to(to);
    assert!(w.editor.hint().is_none(), "nothing to snap to");
    let end = w.editor.resize_drag().expect("dragging").end();
    assert!(end.distance(to) < 1e-6, "{end}");
    assert!(w.click(to));
    near(w.length(), 1.35);
}

#[test]
fn a_panels_side_changes_its_width() {
    let mut w = World::panel();
    w.click(v(0.5, 0.5, 0.009));
    w.move_to(v(0.2, 0.7, 0.0));
    assert_eq!(w.measurement(), text("Wider by", "200mm (700mm)"));
    assert!(w.click(v(0.2, 0.7, 0.0)));
    near(w.width(), 0.7);
    near(w.length(), 1.0);
}

#[test]
fn ctrl_resizes_about_the_centre_and_shift_does_nothing() {
    let mut w = World::board();
    w.grab_end();
    w.move_how(v(1.1, 0.5, 0.0), SHIFT);
    assert_eq!(w.measurement(), text("Longer by", "100mm (1100mm)"));
    w.move_how(v(1.1, 0.5, 0.0), CTRL);
    assert_eq!(w.measurement(), text("Longer by", "200mm (1200mm)"));
    assert!(w.click_how(v(1.1, 0.5, 0.0), CTRL));
    near(w.length(), 1.2);
    // Typed right after, it is still the total.
    assert!(w.enter("100"));
    near(w.length(), 1.1);
    let placed = w.model.root().instance(w.part).unwrap().transform;
    near(placed.w_axis.x, -0.05);
}

#[test]
fn the_preview_shows_the_new_part_only_while_dragging() {
    let mut w = World::board();
    assert!(w.editor.preview().is_empty());
    w.grab_end();
    w.move_to(v(1.25, 0.5, 0.0));
    let lines = w.editor.preview();
    assert_eq!(lines.len(), 12);
    let far = lines
        .iter()
        .flat_map(|(a, b)| [a.x, b.x])
        .fold(f64::NEG_INFINITY, f64::max);
    near(far, 1.25);
    near(w.length(), 1.0);
    w.click(v(1.25, 0.5, 0.0));
    assert!(w.editor.preview().is_empty());
}

#[test]
fn a_panel_cant_outgrow_its_sheet() {
    let mut w = World::panel();
    w.click(v(1.0, 0.25, 0.009));
    w.move_to(v(1.15, 0.8, 0.0));
    assert!(!w.click(v(1.4, 0.8, 0.0)));
    assert_eq!(w.editor.message(), Some("That is bigger than the sheet."));
    assert!(w.editor.scale_dragging());
    assert_eq!(w.measurement(), text("Longer by", "150mm (1150mm)"));
    assert_eq!(w.undo_count(), 0);
    assert!(w.click(v(1.1, 0.8, 0.0)));
    assert_eq!(w.editor.message(), None);
    near(w.length(), 1.1);
}

#[test]
fn a_part_cant_be_turned_inside_out() {
    let mut w = World::board();
    w.grab_end();
    assert!(!w.click(v(-0.5, 0.5, 0.0)));
    assert_eq!(w.editor.message(), Some("Can't make it that short"));
    let mut w = World::panel();
    w.click(v(0.5, 0.5, 0.009));
    assert!(!w.click(v(0.2, -0.5, 0.0)));
    assert_eq!(w.editor.message(), Some("Can't make it that narrow"));
}

// -- typing -------------------------------------------------------------------------------

#[test]
fn one_and_a_half_adds_an_inch_and_a_half() {
    let mut w = World::board();
    w.units(LengthFormat::Architectural { denominator: 16 });
    w.grab_end();
    w.move_to(v(1.2, 0.5, 0.0));
    assert!(w.enter("1.5"));
    near(w.length(), 1.0 + 1.5 * INCH);
    assert_eq!(w.undo_count(), 1);
    assert!(!w.editor.scale_dragging());
    let (label, value) = w.measurement();
    assert_eq!(label, "Longer by");
    assert!(value.starts_with("1 1/2\" ("), "{value}");
}

#[test]
fn dragging_shorter_takes_it_off() {
    let mut w = World::board();
    w.units(LengthFormat::Architectural { denominator: 16 });
    w.grab_end();
    w.move_to(v(0.8, 0.5, 0.0));
    assert!(w.enter("1.5"));
    near(w.length(), 1.0 - 1.5 * INCH);
    assert_eq!(w.measurement().0, "Shorter by");
}

#[test]
fn typing_right_after_changes_the_resize() {
    let mut w = World::board();
    w.grab_end();
    w.click(v(0.8, 0.5, 0.0));
    assert_eq!(w.measurement(), text("Shorter by", "200mm (800mm)"));
    assert!(w.enter("150"));
    near(w.length(), 0.85);
    assert_eq!(w.measurement(), text("Shorter by", "150mm (850mm)"));
    assert_eq!(w.undo_count(), 1);
    assert!(w.editor.key(EditKey::Undo, &mut w.model));
    near(w.length(), 1.0);
    assert_eq!(w.measurement(), text("Resize", ""));
}

#[test]
fn what_cant_be_typed_says_why() {
    let mut w = World::board();
    assert_eq!(w.measurement(), text("Resize", ""));
    assert!(!w.enter("1"));
    assert_eq!(w.editor.message(), Some("Click a handle first"));
    w.grab_end();
    assert_eq!(w.editor.message(), None);
    assert!(!w.enter("1,2"));
    assert_eq!(w.editor.message(), Some("Not a length"));
    assert!(w.editor.scale_dragging());
    assert!(!w.enter("-5000"));
    assert_eq!(w.editor.message(), Some("Can't make it that short"));
    near(w.length(), 1.0);
}

#[test]
fn letting_go_after_enter_grabs_nothing() {
    // The app clicks when the button comes up only while `scale_dragging`.
    let mut w = World::board();
    assert!(!w.editor.scale_dragging());
    w.grab_end();
    assert!(w.editor.scale_dragging());
    w.move_to(v(1.2, 0.5, 0.0));
    assert!(w.enter("10"));
    assert!(!w.editor.scale_dragging());
}

// -- other keys and commands --------------------------------------------------------------

#[test]
fn escape_undo_and_a_tool_switch_drop_the_drag() {
    for way in 0..3 {
        let mut w = World::board();
        w.grab_end();
        w.move_to(v(1.2, 0.5, 0.0));
        match way {
            0 => {
                w.editor.key(EditKey::Cancel, &mut w.model);
            }
            1 => {
                w.editor.key(EditKey::Undo, &mut w.model);
            }
            _ => w.editor.set_tool(Tool::Scale),
        }
        assert!(!w.editor.scale_dragging(), "way {way}");
        assert!(w.editor.preview().is_empty(), "way {way}");
        near(w.length(), 1.0);
    }
}

#[test]
fn a_tool_switch_forgets_the_last_resize() {
    let mut w = World::board();
    w.grab_end();
    w.click(v(1.2, 0.5, 0.0));
    w.editor.set_tool(Tool::Scale);
    assert_eq!(w.measurement(), text("Resize", ""));
    assert!(!w.enter("10"));
    near(w.length(), 1.2);
}

#[test]
fn flip_waits_for_the_drag() {
    let mut w = World::board();
    w.grab_end();
    assert!(!w.editor.flip(0, &mut w.model));
    w.editor.key(EditKey::Cancel, &mut w.model);
    assert!(w.editor.flip(0, &mut w.model));
}

#[test]
fn inside_an_open_group_amounts_are_the_stored_length() {
    let mut w = World::board();
    assert!(w.editor.make_component(&mut w.model, "Frame", false));
    let (frame, mut placed) = {
        let (id, instance) = w.model.root().instances().next().unwrap();
        (id, instance.clone())
    };
    placed.transform =
        DMat4::from_translation(v(-1.0, 0.3, 0.0)) * DMat4::from_scale(DVec3::splat(1.5));
    w.model
        .set_instance(BodyId::Root, frame, placed.clone(), &mut ModelEdit::new())
        .unwrap();
    assert!(w.editor.open_instance(&w.model, frame));
    w.body = BodyId::Definition(placed.definition);
    w.part = w.model.body(w.body).unwrap().instances().next().unwrap().0;
    w.editor.select(vec![Entity::Instance(w.part)]);
    w.editor.set_tool(Tool::Scale);
    let grip = w.editor.resize_grips(&w.model)[0].center;
    let world = |p: DVec3| placed.transform.transform_point3(p);
    w.click(world(grip));
    assert!(w.editor.scale_dragging());
    w.move_to(world(grip + v(0.1, 0.3, 0.0)));
    assert_eq!(w.measurement(), text("Longer by", "100mm (1100mm)"));
    let far = w
        .editor
        .preview()
        .iter()
        .flat_map(|(a, b)| [a.x, b.x])
        .fold(f64::NEG_INFINITY, f64::max);
    near(far, world(v(1.1, 0.0, 0.0)).x);
    assert!(w.enter("50"));
    near(w.length(), 1.05);
}
