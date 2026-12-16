// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Board tool infers from its own start point like the Line tool, and lies Flat or On edge
//! (`docs/specs/m14-board-axis-inference.md`).

use drydock::board_tool::{BoardOrientation, board_orientation_ui, board_transform_oriented};
use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock::look;
use drydock_kernel::board::{BoardParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn assert_vec(actual: DVec3, want: DVec3, what: &str) {
    assert!(
        actual.distance(want) < 1e-9,
        "{what}: {actual:?} != {want:?}"
    );
}

fn frame(m: &DMat4) -> (DVec3, DVec3, DVec3, DVec3) {
    (
        m.x_axis.truncate(),
        m.y_axis.truncate(),
        m.z_axis.truncate(),
        m.w_axis.truncate(),
    )
}

fn view(standard: StandardView) -> Viewport {
    let mut camera = Camera::default();
    camera.set_standard_view(standard);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::splat(-5.0),
            max: DVec3::splat(5.0),
        },
        800.0 / 600.0,
    );
    Viewport {
        camera,
        size_px: (800.0, 600.0),
    }
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    /// A model in meters with a 2x4 (thickness 0.038, width 0.089), seen from above.
    fn new() -> World {
        let mut model = Model::new();
        model
            .set_length_format(
                LengthFormat::Decimal {
                    unit: Unit::Meter,
                    decimals: 3,
                },
                &mut ModelEdit::new(),
            )
            .unwrap();
        model
            .add_stock_item(StockItem::board("2x4", 0.038, 0.089), &mut ModelEdit::new())
            .unwrap();
        let mut editor = Editor::new();
        editor.set_tool(Tool::Board);
        World {
            model,
            editor,
            view: view(StandardView::Top),
        }
    }

    fn px(&self, p: DVec3) -> DVec2 {
        self.view.project(p).expect("visible")
    }

    fn move_with(&mut self, p: DVec3, mods: Modifiers) {
        let c = self.px(p);
        self.editor
            .pointer_move(&mut self.model, &self.view, c, mods);
    }

    fn move_to(&mut self, p: DVec3) {
        self.move_with(p, NONE);
    }

    fn click(&mut self, p: DVec3) -> bool {
        self.move_to(p);
        let c = self.px(p);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1)
    }

    fn key(&mut self, key: EditKey) -> bool {
        self.editor.key(key, &mut self.model)
    }

    /// The only board placed: its frame and length.
    fn only_board(&self) -> ((DVec3, DVec3, DVec3, DVec3), f64) {
        let all: Vec<_> = self.model.root().instances().collect();
        assert_eq!(all.len(), 1, "one instance in the root");
        let instance = all[0].1;
        let PartParams::Board(board) = self
            .model
            .board_params(instance.definition)
            .expect("a board definition")
        else {
            panic!("not a board");
        };
        (frame(&instance.transform), board.length)
    }
}

// -- inference from the start point ------------------------------------------------------------

#[test]
fn a_pointer_near_red_snaps_the_board_onto_red() {
    let mut w = World::new();
    w.click(v(0.0, 0.0, 0.0));
    // A few pixels off the red axis (the scale is about 50 px per meter).
    assert!(w.click(v(3.0, 0.05, 0.0)));
    let ((x, y, z, o), length) = w.only_board();
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis: exactly along +x");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(o, v(0.0, 0.0, 0.0), "start corner");
    assert!((length - 3.0).abs() < 1e-6, "length {length}");
}

#[test]
fn the_hint_says_red_and_the_preview_follows_the_snap() {
    let mut w = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 0.05, 0.0));
    assert_eq!(w.editor.hint().expect("a hint").axis, Some(0), "red");
    let edges = w.editor.preview();
    assert_eq!(edges.len(), 12);
    // Every corner of the preview lies at y within the board's width of the red axis: none is
    // tilted towards the pointer's raw y of 0.05 at x = 3.
    let far: Vec<_> = edges
        .iter()
        .flat_map(|(a, b)| [*a, *b])
        .filter(|p| p.x > 2.9)
        .collect();
    assert!(!far.is_empty());
    for p in far {
        assert!(p.y >= -1e-9 && p.y <= 0.089 + 1e-9, "far corner {p:?}");
    }
}

#[test]
fn a_typed_length_goes_along_the_snapped_direction() {
    let mut w = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 0.05, 0.0));
    assert!(w.editor.text("1.5"));
    assert!(w.key(EditKey::Enter));
    let ((x, _, _, o), length) = w.only_board();
    assert_vec(x, v(1.0, 0.0, 0.0), "exactly along +x");
    assert_vec(o, v(0.0, 0.0, 0.0), "start corner");
    assert!((length - 1.5).abs() < 1e-6, "length {length}");
}

#[test]
fn near_green_snaps_to_green_and_near_blue_to_blue() {
    let mut w = World::new();
    w.click(v(1.0, 1.0, 0.0));
    assert!(w.click(v(1.05, 4.0, 0.0)));
    let ((x, _, _, _), _) = w.only_board();
    assert_vec(x, v(0.0, 1.0, 0.0), "green");

    let mut w = World::new();
    w.view = view(StandardView::Front);
    w.click(v(0.0, 0.0, 0.0));
    assert!(w.click(v(0.05, 0.0, 3.0)));
    let ((x, _, _, _), length) = w.only_board();
    assert_vec(x, v(0.0, 0.0, 1.0), "blue");
    assert!((length - 3.0).abs() < 1e-6, "length {length}");
}

// -- arrow keys and Shift ----------------------------------------------------------------------

#[test]
fn an_arrow_key_locks_the_board_to_an_axis_wherever_the_pointer_is() {
    let mut w = World::new();
    w.click(v(-1.0, 1.0, 0.0));
    w.key(EditKey::Lock(1)); // green
    assert_eq!(w.editor.lock(), Some(v(0.0, 1.0, 0.0)));
    w.move_to(v(3.0, 2.0, 0.0));
    assert!(w.click(v(3.0, 2.0, 0.0)));
    let ((x, _, _, o), length) = w.only_board();
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis: along +y");
    assert_vec(o, v(-1.0, 1.0, 0.0), "start corner");
    assert!((length - 1.0).abs() < 1e-6, "length {length}");
    assert_eq!(w.editor.lock(), None, "the lock ends with the board");
}

#[test]
fn a_typed_length_follows_an_arrow_lock() {
    let mut w = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.key(EditKey::Lock(1));
    w.move_to(v(2.0, -3.0, 0.0));
    assert!(w.editor.text("2"));
    assert!(w.key(EditKey::Enter));
    let ((x, _, _, _), length) = w.only_board();
    assert_vec(x, v(0.0, -1.0, 0.0), "along -y, the pointer's side");
    assert!((length - 2.0).abs() < 1e-6, "length {length}");
}

#[test]
fn the_same_arrow_key_again_unlocks_and_escape_and_tool_changes_drop_the_lock() {
    let mut w = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.key(EditKey::Lock(0));
    assert_eq!(w.editor.lock(), Some(v(1.0, 0.0, 0.0)));
    w.key(EditKey::Lock(0));
    assert_eq!(w.editor.lock(), None);
    w.key(EditKey::Lock(2));
    assert!(w.editor.lock().is_some());
    w.key(EditKey::Cancel);
    assert_eq!(w.editor.lock(), None);
    assert!(w.editor.board_start().is_none());
    w.click(v(0.0, 0.0, 0.0));
    w.key(EditKey::Lock(0));
    w.editor.set_tool(Tool::Select);
    assert_eq!(w.editor.lock(), None);
}

#[test]
fn shift_keeps_the_direction_the_board_had() {
    let mut w = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 0.05, 0.0)); // snaps to red
    w.move_with(v(3.0, 0.05, 0.0), SHIFT); // Shift down: lock red
    assert_eq!(w.editor.lock(), Some(v(1.0, 0.0, 0.0)));
    w.move_with(v(3.0, 2.0, 0.0), SHIFT);
    assert!(w.editor.text("2"));
    assert!(w.key(EditKey::Enter));
    let ((x, _, _, _), length) = w.only_board();
    assert_vec(x, v(1.0, 0.0, 0.0), "still along +x");
    assert!((length - 2.0).abs() < 1e-6, "length {length}");
    assert_eq!(w.editor.lock(), None);
}

#[test]
fn shift_before_the_start_point_locks_nothing() {
    let mut w = World::new();
    w.move_with(v(1.0, 1.0, 0.0), SHIFT);
    assert_eq!(w.editor.lock(), None);
}

// -- Flat and On edge --------------------------------------------------------------------------

#[test]
fn flat_is_the_default_and_is_remembered_between_boards() {
    let mut w = World::new();
    assert_eq!(w.editor.board_orientation(), BoardOrientation::Flat);
    w.editor.set_board_orientation(BoardOrientation::OnEdge);
    w.click(v(0.0, 0.0, 0.0));
    assert!(w.click(v(2.0, 0.0, 0.0)));
    assert_eq!(w.editor.board_orientation(), BoardOrientation::OnEdge);
    w.click(v(0.0, 2.0, 0.0));
    w.key(EditKey::Cancel);
    w.editor.set_tool(Tool::Select);
    w.editor.set_tool(Tool::Board);
    assert_eq!(w.editor.board_orientation(), BoardOrientation::OnEdge);
}

#[test]
fn flat_on_the_ground_has_the_thickness_up() {
    let m = board_transform_oriented(
        v(1.0, 2.0, 3.0),
        v(4.0, 2.0, 3.0),
        None,
        BoardOrientation::Flat,
    )
    .unwrap();
    let (x, y, z, o) = frame(&m);
    assert_vec(x, v(1.0, 0.0, 0.0), "length");
    assert_vec(y, v(0.0, 1.0, 0.0), "width");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness");
    assert_vec(o, v(1.0, 2.0, 3.0), "start");
}

#[test]
fn on_edge_on_the_ground_has_the_width_up() {
    let m = board_transform_oriented(
        v(1.0, 2.0, 3.0),
        v(4.0, 2.0, 3.0),
        None,
        BoardOrientation::OnEdge,
    )
    .unwrap();
    let (x, y, z, o) = frame(&m);
    assert_vec(x, v(1.0, 0.0, 0.0), "length");
    assert_vec(y, v(0.0, 0.0, 1.0), "width: up");
    assert_vec(z, v(0.0, -1.0, 0.0), "thickness: to the right of the line");
    assert_vec(o, v(1.0, 2.0, 3.0), "start");
    assert_vec(x.cross(y), z, "right-handed");
}

#[test]
fn on_edge_on_a_face_has_the_width_along_the_face_normal() {
    let normal = v(1.0, 0.0, 0.0);
    let flat = board_transform_oriented(
        v(0.0, 1.0, 1.0),
        v(0.0, 3.0, 1.0),
        Some(normal),
        BoardOrientation::Flat,
    )
    .unwrap();
    let edge = board_transform_oriented(
        v(0.0, 1.0, 1.0),
        v(0.0, 3.0, 1.0),
        Some(normal),
        BoardOrientation::OnEdge,
    )
    .unwrap();
    let (_, _, flat_z, _) = frame(&flat);
    assert_vec(flat_z, normal, "flat: thickness out of the face");
    let (x, y, z, _) = frame(&edge);
    assert_vec(x, v(0.0, 1.0, 0.0), "length");
    assert_vec(y, normal, "on edge: width out of the face");
    assert_vec(z, v(0.0, 0.0, -1.0), "thickness lies in the face");
}

#[test]
fn flat_gives_the_same_frame_as_board_transform() {
    for (a, b) in [
        (v(0.0, 0.0, 0.0), v(1.0, 0.0, 1.0)),
        (v(0.0, 0.0, 0.0), v(0.0, 0.0, 2.0)),
        (v(0.0, 0.0, 0.0), v(0.0, -1.0, 0.0)),
    ] {
        let want = drydock::board_tool::board_transform(a, b, None).unwrap();
        let got = board_transform_oriented(a, b, None, BoardOrientation::Flat).unwrap();
        assert!(got.abs_diff_eq(want, 1e-12), "{a:?} -> {b:?}");
    }
}

#[test]
fn a_zero_length_line_has_no_frame_either_way() {
    for o in [BoardOrientation::Flat, BoardOrientation::OnEdge] {
        assert!(board_transform_oriented(v(1.0, 1.0, 1.0), v(1.0, 1.0, 1.0), None, o).is_none());
    }
}

#[test]
fn an_on_edge_board_is_placed_standing_on_its_edge() {
    let mut w = World::new();
    w.editor.set_board_orientation(BoardOrientation::OnEdge);
    w.click(v(0.0, 0.0, 0.0));
    assert!(w.click(v(2.0, 0.03, 0.0)));
    let ((x, y, z, _), length) = w.only_board();
    assert_vec(x, v(1.0, 0.0, 0.0), "length");
    assert_vec(y, v(0.0, 0.0, 1.0), "width up");
    assert_vec(z, v(0.0, -1.0, 0.0), "thickness sideways");
    assert!((length - 2.0).abs() < 1e-6);
    // The same stock, length and cross-section: the definition is the flat one's.
    let (_, params) = w
        .model
        .board_definitions()
        .next()
        .map(|(id, _)| (id, w.model.board_params(id).unwrap().clone()))
        .unwrap();
    let PartParams::Board(board) = params else {
        panic!("not a board")
    };
    let stock = board.stock;
    assert_eq!(board, BoardParams::new(stock, board.length));
}

#[test]
fn the_preview_follows_the_orientation() {
    let mut w = World::new();
    w.editor.set_board_orientation(BoardOrientation::OnEdge);
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(2.0, 0.03, 0.0));
    let edges = w.editor.preview();
    assert_eq!(edges.len(), 12);
    let top = edges
        .iter()
        .flat_map(|(a, b)| [a.z, b.z])
        .fold(f64::MIN, f64::max);
    assert!((top - 0.089).abs() < 1e-6, "the width stands up: {top}");
    let low = edges
        .iter()
        .flat_map(|(a, b)| [a.y, b.y])
        .fold(f64::MAX, f64::min);
    assert!((low + 0.038).abs() < 1e-6, "thickness to the right: {low}");
}

#[test]
fn an_on_edge_board_on_a_face_stands_out_of_it() {
    let mut w = World::new();
    // A 4 m wall in the plane x = 0.
    let corners = [
        v(0.0, 0.0, 0.0),
        v(0.0, 4.0, 0.0),
        v(0.0, 4.0, 4.0),
        v(0.0, 0.0, 4.0),
    ];
    let segments: Vec<_> = (0..4).map(|i| (corners[i], corners[(i + 1) % 4])).collect();
    let mut undo = UndoStack::new();
    let mut target = Target {
        model: &mut w.model,
        body: BodyId::Root,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &segments, "Wall").expect("wall");
    w.view = view(StandardView::Iso);
    w.editor.set_board_orientation(BoardOrientation::OnEdge);
    let toward_viewer = -w.view.ray(w.px(v(0.0, 1.0, 1.0))).1;
    w.click(v(0.0, 1.0, 1.0));
    assert!(w.click(v(0.0, 3.0, 1.0)));
    let ((x, y, _, _), _) = w.only_board();
    assert_vec(x, v(0.0, 1.0, 0.0), "length");
    assert!(
        y.dot(toward_viewer) > 0.0,
        "the width stands out of the wall"
    );
    assert!(y.x.abs() > 0.999, "along the wall's normal: {y:?}");
}

// -- the options window ------------------------------------------------------------------------

struct Options {
    orientation: BoardOrientation,
    changes: u32,
}

fn options(orientation: BoardOrientation) -> Harness<'static, Options> {
    let mut h = Harness::new_ui_state(
        |ui, s: &mut Options| {
            if board_orientation_ui(ui, &mut s.orientation) {
                s.changes += 1;
            }
        },
        Options {
            orientation,
            changes: 0,
        },
    );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

fn checked(h: &Harness<'_, Options>, label: &str) -> bool {
    h.query_by_role_and_label(Role::RadioButton, label)
        .unwrap_or_else(|| panic!("no radio button {label}"))
        .accesskit_node()
        .toggled()
        == Some(Toggled::True)
}

#[test]
fn the_options_offer_flat_and_on_edge_with_the_current_one_checked() {
    let h = options(BoardOrientation::Flat);
    assert!(checked(&h, "Flat"));
    assert!(!checked(&h, "On edge"));
    let h = options(BoardOrientation::OnEdge);
    assert!(!checked(&h, "Flat"));
    assert!(checked(&h, "On edge"));
}

#[test]
fn clicking_the_other_choice_changes_it_and_clicking_the_same_does_not() {
    let mut h = options(BoardOrientation::Flat);
    h.get_by_role_and_label(Role::RadioButton, "Flat").click();
    h.run();
    assert_eq!(h.state().changes, 0);
    h.get_by_role_and_label(Role::RadioButton, "On edge")
        .click();
    h.run();
    assert_eq!(h.state().orientation, BoardOrientation::OnEdge);
    assert_eq!(h.state().changes, 1);
    assert!(checked(&h, "On edge"));
}
