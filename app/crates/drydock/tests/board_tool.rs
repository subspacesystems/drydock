// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Board tool (`docs/specs/m14-board-tool.md`): the placement rule, the options window, the
//! tool in the editor (clicks and typed lengths), and its menu, toolbar, key and guide entries.

use drydock::board_tool::{
    HINT_END, HINT_START, NO_STOCK_TEXT, board_options_ui, board_stock_items, board_transform,
    effective_stock,
};
use drydock::chrome::{TOOL_BUTTONS, TOOL_GROUPS, tool_shortcut};
use drydock::editor::*;
use drydock::icons;
use drydock::input::{self, Action, EditKey, Modifiers, Tool};
use drydock::look;
use drydock::toolbars::{ToolbarLayout, tool_from_key, tool_key};
use drydock_kernel::board::{BoardParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

fn assert_vec(actual: DVec3, want: DVec3, what: &str) {
    assert!(close(actual, want), "{what}: {actual:?} != {want:?}");
}

/// x, y, z axes and origin of a frame.
fn frame(m: &DMat4) -> (DVec3, DVec3, DVec3, DVec3) {
    (
        m.x_axis.truncate(),
        m.y_axis.truncate(),
        m.z_axis.truncate(),
        m.w_axis.truncate(),
    )
}

// -- board_transform: the orientation rule ---------------------------------------------------

#[test]
fn a_line_along_red_on_no_face_lies_flat() {
    let m = board_transform(v(1.0, 2.0, 3.0), v(4.0, 2.0, 3.0), None).unwrap();
    let (x, y, z, o) = frame(&m);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(o, v(1.0, 2.0, 3.0), "start corner");
}

#[test]
fn the_width_lies_to_the_left_of_the_line() {
    // Along green, the width points to red's negative side (z x x = y: here y = z cross x).
    let m = board_transform(v(0.0, 0.0, 0.0), v(0.0, 2.0, 0.0), None).unwrap();
    let (x, y, z, _) = frame(&m);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(y, v(-1.0, 0.0, 0.0), "width axis");
}

#[test]
fn a_sloping_line_keeps_the_width_horizontal() {
    let s = 0.5f64.sqrt();
    let m = board_transform(v(0.0, 0.0, 0.0), v(1.0, 0.0, 1.0), None).unwrap();
    let (x, y, z, _) = frame(&m);
    assert_vec(x, v(s, 0.0, s), "length axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis: horizontal");
    assert_vec(z, v(-s, 0.0, s), "thickness axis: as up as it can be");
}

#[test]
fn a_vertical_line_makes_a_standing_board_with_its_thickness_along_red() {
    let m = board_transform(v(0.0, 0.0, 0.0), v(0.0, 0.0, 2.0), None).unwrap();
    let (x, y, z, _) = frame(&m);
    assert_vec(x, v(0.0, 0.0, 1.0), "length axis");
    assert_vec(z, v(1.0, 0.0, 0.0), "thickness axis");
    assert_vec(y, v(0.0, -1.0, 0.0), "width axis");
    let down = board_transform(v(0.0, 0.0, 2.0), v(0.0, 0.0, 0.0), None).unwrap();
    let (x, y, z, o) = frame(&down);
    assert_vec(x, v(0.0, 0.0, -1.0), "length axis");
    assert_vec(z, v(1.0, 0.0, 0.0), "thickness axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(o, v(0.0, 0.0, 2.0), "start corner");
}

#[test]
fn a_face_decides_the_thickness_direction() {
    // On a wall facing +x, a line along green: the board's thickness stands out of the wall.
    let m = board_transform(v(0.0, 1.0, 1.0), v(0.0, 3.0, 1.0), Some(v(1.0, 0.0, 0.0))).unwrap();
    let (x, y, z, o) = frame(&m);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
    assert_vec(z, v(1.0, 0.0, 0.0), "thickness axis: the face normal");
    assert_vec(y, v(0.0, 0.0, 1.0), "width axis: z cross x");
    assert_vec(o, v(0.0, 1.0, 1.0), "start corner");
    // The other side of the wall.
    let m = board_transform(v(0.0, 1.0, 1.0), v(0.0, 3.0, 1.0), Some(v(-1.0, 0.0, 0.0))).unwrap();
    let (_, y, z, _) = frame(&m);
    assert_vec(z, v(-1.0, 0.0, 0.0), "thickness axis");
    assert_vec(y, v(0.0, 0.0, -1.0), "width axis");
}

#[test]
fn a_face_normal_that_is_not_square_to_the_line_is_squared_up() {
    let s = 0.5f64.sqrt();
    let m = board_transform(v(0.0, 0.0, 0.0), v(1.0, 0.0, 1.0), Some(v(0.0, 0.0, 1.0))).unwrap();
    let (x, _, z, _) = frame(&m);
    assert_vec(x, v(s, 0.0, s), "length axis");
    assert_vec(
        z,
        v(-s, 0.0, s),
        "thickness axis: the normal's part square to the line",
    );
}

#[test]
fn a_line_straight_out_of_the_face_uses_the_flat_rule() {
    let m = board_transform(v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0), Some(v(1.0, 0.0, 0.0))).unwrap();
    let (x, y, z, _) = frame(&m);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
}

#[test]
fn the_frame_is_a_right_handed_rotation_at_the_start_point() {
    let cases = [
        (v(0.3, -1.0, 2.0), v(2.0, 4.0, -1.0), None),
        (v(0.0, 0.0, 0.0), v(-3.0, 0.5, 0.2), Some(v(0.0, 0.6, 0.8))),
        (v(1.0, 1.0, 1.0), v(1.0, 1.0, 4.0), Some(v(0.0, 0.0, 1.0))),
        (v(0.0, 0.0, 0.0), v(0.0, 0.0, -2.0), Some(v(1.0, 0.0, 0.0))),
    ];
    for (start, end, normal) in cases {
        let m = board_transform(start, end, normal).unwrap();
        let (x, y, z, o) = frame(&m);
        for axis in [x, y, z] {
            assert!((axis.length() - 1.0).abs() < 1e-9, "{axis:?} is not a unit");
        }
        assert!(x.dot(y).abs() < 1e-9 && y.dot(z).abs() < 1e-9 && x.dot(z).abs() < 1e-9);
        assert!(close(x.cross(y), z), "right-handed");
        assert_vec(x, (end - start).normalize(), "length axis");
        assert_vec(o, start, "start corner");
        assert_eq!(m.w_axis.w, 1.0);
    }
}

#[test]
fn no_frame_for_a_line_of_no_length() {
    assert!(board_transform(v(1.0, 1.0, 1.0), v(1.0, 1.0, 1.0), None).is_none());
    assert!(board_transform(v(1.0, 1.0, 1.0), v(1.0, 1.0, 1.0 + 1e-9), None).is_none());
    assert!(board_transform(v(1.0, 1.0, 1.0), v(1.0, 1.0, 1.001), None).is_some());
}

// -- the stock list ----------------------------------------------------------------------------

fn add(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

fn two_by_four(model: &mut Model) -> StockId {
    add(model, StockItem::board("2x4", 0.038, 0.089))
}

fn one_by_six(model: &mut Model) -> StockId {
    add(model, StockItem::board("1x6", 0.019, 0.140))
}

fn plywood(model: &mut Model) -> StockId {
    add(model, StockItem::sheet("Birch ply", 0.018, 2.4, 1.2))
}

#[test]
fn the_board_stock_list_has_the_board_items_only() {
    let mut model = Model::new();
    assert!(board_stock_items(&model).is_empty());
    let a = two_by_four(&mut model);
    let _ = plywood(&mut model);
    let b = one_by_six(&mut model);
    assert_eq!(
        board_stock_items(&model),
        vec![(a, "2x4".to_string()), (b, "1x6".to_string())]
    );
}

#[test]
fn the_picked_stock_stays_while_the_model_has_it() {
    let mut model = Model::new();
    let a = two_by_four(&mut model);
    let sheet = plywood(&mut model);
    let b = one_by_six(&mut model);
    assert_eq!(
        effective_stock(None, &model),
        Some(a),
        "lowest id by default"
    );
    assert_eq!(effective_stock(Some(b), &model), Some(b));
    assert_eq!(
        effective_stock(Some(sheet), &model),
        Some(a),
        "a sheet is no board"
    );
    model.remove_stock_item(b, &mut ModelEdit::new()).unwrap();
    assert_eq!(
        effective_stock(Some(b), &model),
        Some(a),
        "gone: falls back"
    );
    model.remove_stock_item(a, &mut ModelEdit::new()).unwrap();
    assert_eq!(effective_stock(Some(a), &model), None);
    assert_eq!(effective_stock(None, &model), None);
}

// -- the options window ------------------------------------------------------------------------

struct Options {
    picked: Option<StockId>,
    model: Model,
    changes: u32,
}

fn options(model: Model, picked: Option<StockId>) -> Harness<'static, Options> {
    let mut h = Harness::new_ui_state(
        |ui, s: &mut Options| {
            if board_options_ui(ui, &mut s.picked, &s.model) {
                s.changes += 1;
            }
        },
        Options {
            picked,
            model,
            changes: 0,
        },
    );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

fn stock_box(h: &Harness<'_, Options>) -> Option<String> {
    h.query_by_role_and_label(Role::ComboBox, "Stock:")
        .and_then(|n| n.accesskit_node().value())
}

#[test]
fn without_board_stock_the_options_point_to_the_stock_window() {
    let h = options(Model::new(), None);
    h.get_by_label(NO_STOCK_TEXT);
    assert!(stock_box(&h).is_none());
    // A model with only sheets is the same.
    let mut model = Model::new();
    let _ = plywood(&mut model);
    let h = options(model, None);
    h.get_by_label(NO_STOCK_TEXT);
    assert!(stock_box(&h).is_none());
}

#[test]
fn the_dropdown_shows_the_first_board_until_another_is_picked() {
    let mut model = Model::new();
    let a = two_by_four(&mut model);
    let _ = plywood(&mut model);
    let b = one_by_six(&mut model);
    let mut h = options(model, None);
    assert_eq!(stock_box(&h).as_deref(), Some("2x4"));
    assert!(h.query_by_label(NO_STOCK_TEXT).is_none());
    h.get_by_role_and_label(Role::ComboBox, "Stock:").click();
    h.run();
    h.get_by_label("1x6");
    assert!(
        h.query_by_label("Birch ply").is_none(),
        "sheets are not offered"
    );
    h.get_by_label("1x6").click();
    h.run();
    assert_eq!(h.state().picked, Some(b));
    assert_eq!(h.state().changes, 1);
    assert_eq!(stock_box(&h).as_deref(), Some("1x6"));
    // Choosing the item already shown is not a change.
    h.get_by_role_and_label(Role::ComboBox, "Stock:").click();
    h.run();
    h.get_all_by_label("1x6").last().unwrap().click();
    h.run();
    assert_eq!(h.state().changes, 1);
    let _ = a;
}

#[test]
fn a_picked_item_that_is_gone_shows_the_fallback() {
    let mut model = Model::new();
    let a = two_by_four(&mut model);
    let b = one_by_six(&mut model);
    model.remove_stock_item(b, &mut ModelEdit::new()).unwrap();
    let h = options(model, Some(b));
    assert_eq!(stock_box(&h).as_deref(), Some("2x4"));
    let _ = a;
}

// -- the tool in the editor --------------------------------------------------------------------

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
    /// A model in meters with a 2x4 (stock id returned), looked at from above.
    fn new() -> (World, StockId) {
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
        let stock = two_by_four(&mut model);
        let mut editor = Editor::new();
        editor.set_tool(Tool::Board);
        (
            World {
                model,
                editor,
                view: view(StandardView::Top),
            },
            stock,
        )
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

    fn type_text(&mut self, text: &str) {
        assert!(self.editor.text(text), "the Board tool takes typed text");
    }

    fn key(&mut self, key: EditKey) -> bool {
        self.editor.key(key, &mut self.model)
    }

    fn undo_count(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }

    fn instances(&self) -> Vec<(InstanceId, Instance)> {
        self.model
            .root()
            .instances()
            .map(|(id, instance)| (id, instance.clone()))
            .collect()
    }

    fn board_count(&self) -> usize {
        self.model.board_definitions().count()
    }

    /// The only board placed: its instance, definition's values.
    fn only_board(&self) -> (Instance, PartParams) {
        let all = self.instances();
        assert_eq!(all.len(), 1, "one instance in the root");
        let instance = all[0].1.clone();
        let params = self
            .model
            .board_params(instance.definition)
            .expect("a board definition")
            .clone();
        (instance, params)
    }
}

/// A square-ended, full-size board of `stock` that long, to within a micron.
fn assert_board(params: &PartParams, stock: StockId, length: f64) {
    let PartParams::Board(board) = params else {
        panic!("not a board: {params:?}");
    };
    assert_eq!(board.stock, stock);
    assert!(
        (board.length - length).abs() < 1e-6,
        "length {}",
        board.length
    );
    let expected = BoardParams::new(stock, board.length);
    assert_eq!(*board, expected, "full width, full thickness, square ends");
}

fn length_of(params: &PartParams) -> f64 {
    match params {
        PartParams::Board(board) => board.length,
        PartParams::Panel(_) => panic!("a panel"),
    }
}

#[test]
fn two_clicks_make_a_board_between_the_points() {
    let (mut w, stock) = World::new();
    assert!(!w.click(v(0.5, 0.5, 0.0)));
    assert_eq!(w.undo_count(), 0, "the first click changes nothing");
    assert_vec(
        w.editor.board_start().unwrap(),
        v(0.5, 0.5, 0.0),
        "the start point",
    );
    assert!(w.click(v(2.5, 0.5, 0.0)));
    assert_eq!(w.undo_count(), 1);
    let (instance, params) = w.only_board();
    assert_board(&params, stock, 2.0);
    assert!((length_of(&params) - 2.0).abs() < 1e-6);
    let (x, y, z, o) = frame(&instance.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(o, v(0.5, 0.5, 0.0), "start corner");
    assert_eq!(
        w.model.made_from(instance.definition),
        Some(stock),
        "the board is made from its stock"
    );
    let size = w.model.board_size(&params).unwrap();
    assert_vec(size, v(2.0, 0.089, 0.038), "the box");
    assert!(w.editor.board_start().is_none(), "ready for the next board");
    assert_eq!(w.editor.tool(), Tool::Board);
    let id = w.instances()[0].0;
    assert_eq!(w.editor.selection(), [Entity::Instance(id)]);
}

#[test]
fn the_end_point_may_point_any_way() {
    let (mut w, _) = World::new();
    w.click(v(1.0, 1.0, 0.0));
    assert!(w.click(v(1.0, -2.0, 0.0)));
    let (instance, params) = w.only_board();
    assert!((length_of(&params) - 3.0).abs() < 1e-6);
    let (x, y, z, o) = frame(&instance.transform);
    assert_vec(x, v(0.0, -1.0, 0.0), "length axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(y, z.cross(x), "width axis");
    assert_vec(o, v(1.0, 1.0, 0.0), "start corner");
}

#[test]
fn a_second_click_on_the_start_point_places_nothing() {
    let (mut w, _) = World::new();
    w.click(v(1.0, 1.0, 0.0));
    assert!(!w.click(v(1.0, 1.0, 0.0)));
    assert_eq!(w.undo_count(), 0);
    assert!(w.instances().is_empty());
    assert!(
        w.editor.board_start().is_some(),
        "still waiting for an end point"
    );
}

#[test]
fn a_typed_length_goes_from_the_start_towards_the_pointer() {
    let (mut w, stock) = World::new();
    w.click(v(-1.0, 1.0, 0.0));
    w.move_to(v(3.0, 1.0, 0.0));
    w.type_text("1.5");
    assert_eq!(w.editor.typed(), "1.5");
    assert!(w.key(EditKey::Enter));
    assert_eq!(w.undo_count(), 1);
    let (instance, params) = w.only_board();
    assert_board(&params, stock, 1.5);
    let (x, _, _, o) = frame(&instance.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(o, v(-1.0, 1.0, 0.0), "start corner");
    assert_eq!(w.editor.typed(), "");
    assert!(w.editor.board_start().is_none());
}

#[test]
fn a_typed_length_is_in_the_models_unit() {
    let (mut w, stock) = World::new();
    w.model
        .set_length_format(
            LengthFormat::Decimal {
                unit: Unit::Millimeter,
                decimals: 0,
            },
            &mut ModelEdit::new(),
        )
        .unwrap();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(0.0, 3.0, 0.0));
    w.type_text("1200");
    assert!(w.key(EditKey::Enter));
    let (instance, params) = w.only_board();
    assert_board(&params, stock, 1.2);
    let (x, _, _, _) = frame(&instance.transform);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
}

#[test]
fn a_typed_length_that_is_not_a_length_changes_nothing() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(2.0, 0.0, 0.0));
    w.type_text("1.5");
    w.type_text("x");
    assert!(!w.key(EditKey::Enter));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
    assert!(w.editor.message().is_some());
    assert!(w.editor.board_start().is_some(), "the start point stays");
    // A length that isn't above zero is refused the same way.
    w.move_to(v(2.0, 0.0, 0.0));
    w.type_text("0");
    assert!(!w.key(EditKey::Enter));
    assert!(w.instances().is_empty());
    assert!(w.editor.message().is_some());
}

#[test]
fn a_typed_length_before_the_pointer_has_moved_off_the_start_changes_nothing() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.type_text("1");
    assert!(!w.key(EditKey::Enter));
    assert!(w.instances().is_empty());
    assert!(w.editor.message().is_some());
    assert!(w.editor.board_start().is_some());
}

#[test]
fn typing_needs_a_start_point_first() {
    let (mut w, _) = World::new();
    w.type_text("1");
    assert!(!w.key(EditKey::Enter));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn the_measurement_box_shows_the_length() {
    let (mut w, _) = World::new();
    let (label, value) = w.editor.measurement(&w.model).expect("a measurement box");
    assert_eq!(label, "Length");
    assert_eq!(value, "");
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(2.0, 0.0, 0.0));
    let (label, value) = w.editor.measurement(&w.model).unwrap();
    assert_eq!(label, "Length");
    assert!(value.contains('2'), "{value:?}");
}

#[test]
fn escape_drops_the_board_in_progress() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(2.0, 0.0, 0.0));
    w.type_text("1");
    w.key(EditKey::Cancel);
    assert!(w.editor.board_start().is_none());
    assert_eq!(w.editor.typed(), "");
    assert!(w.editor.preview().is_empty());
    assert_eq!(w.editor.board_hint(&w.model), Some(HINT_START));
    // The next click starts a new board; it doesn't finish the old one.
    assert!(!w.click(v(1.0, 1.0, 0.0)));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn undo_takes_the_whole_board_away_in_one_step_and_redo_puts_it_back() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.click(v(2.0, 0.0, 0.0));
    assert_eq!(
        w.undo_count(),
        1,
        "one step for the definition and the instance"
    );
    assert_eq!(w.board_count(), 1);
    assert!(w.key(EditKey::Undo));
    assert!(w.instances().is_empty());
    assert_eq!(w.board_count(), 0, "the new definition goes too");
    assert!(w.model.stock_item(stock).is_some(), "the stock item stays");
    assert!(w.key(EditKey::Redo));
    let (_, params) = w.only_board();
    assert_board(&params, stock, 2.0);
}

#[test]
fn undo_while_placing_drops_the_start_point() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.key(EditKey::Undo);
    assert!(w.editor.board_start().is_none());
}

#[test]
fn boards_with_the_same_values_share_a_definition() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.click(v(2.0, 0.0, 0.0));
    w.click(v(0.0, 1.0, 0.0));
    w.click(v(0.0, 3.0, 0.0));
    let all = w.instances();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].1.definition, all[1].1.definition);
    assert_eq!(w.board_count(), 1);
    assert_eq!(w.undo_count(), 2);
    // A different length is a different definition.
    w.click(v(0.0, -1.0, 0.0));
    w.click(v(1.0, -1.0, 0.0));
    assert_eq!(w.instances().len(), 3);
    assert_eq!(w.board_count(), 2);
    let lengths: Vec<f64> = w
        .model
        .board_definitions()
        .map(|(_, params)| length_of(params))
        .collect();
    assert!(lengths.iter().any(|l| (l - 2.0).abs() < 1e-6));
    assert!(lengths.iter().any(|l| (l - 1.0).abs() < 1e-6));
    for (_, params) in w.model.board_definitions() {
        assert_eq!(params.stock(), stock);
    }
}

#[test]
fn the_last_stock_used_stays_picked() {
    let (mut w, a) = World::new();
    let b = one_by_six(&mut w.model);
    assert_eq!(w.editor.board_stock(&w.model), Some(a));
    w.editor.set_board_stock(Some(b));
    assert_eq!(w.editor.board_stock(&w.model), Some(b));
    w.click(v(0.0, 0.0, 0.0));
    w.click(v(1.0, 0.0, 0.0));
    w.click(v(0.0, 1.0, 0.0));
    w.click(v(1.0, 1.0, 0.0));
    assert_eq!(w.editor.board_stock(&w.model), Some(b));
    for (_, params) in w.model.board_definitions() {
        assert_eq!(params.stock(), b);
    }
    assert_eq!(w.instances().len(), 2);
    // Other tools in between don't forget it.
    w.editor.set_tool(Tool::Line);
    w.editor.set_tool(Tool::Board);
    assert_eq!(w.editor.board_stock(&w.model), Some(b));
    // When the model loses the item, the first board item is used.
    w.model.remove_stock_item(b, &mut ModelEdit::new()).unwrap();
    assert_eq!(w.editor.board_stock(&w.model), Some(a));
}

#[test]
fn a_sheet_is_never_the_stock_of_a_board() {
    let (mut w, a) = World::new();
    let sheet = plywood(&mut w.model);
    w.editor.set_board_stock(Some(sheet));
    assert_eq!(w.editor.board_stock(&w.model), Some(a));
}

#[test]
fn with_no_board_stock_the_tool_points_to_the_stock_window() {
    let mut model = Model::new();
    let _ = plywood(&mut model);
    let mut editor = Editor::new();
    editor.set_tool(Tool::Board);
    let mut w = World {
        model,
        editor,
        view: view(StandardView::Top),
    };
    assert_eq!(w.editor.board_stock(&w.model), None);
    assert_eq!(w.editor.board_hint(&w.model), Some(NO_STOCK_TEXT));
    assert!(!w.click(v(0.0, 0.0, 0.0)));
    assert_eq!(w.editor.message(), Some(NO_STOCK_TEXT));
    assert!(w.editor.board_start().is_none());
    assert!(!w.click(v(2.0, 0.0, 0.0)));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn the_hint_follows_the_steps_and_only_shows_for_the_board_tool() {
    let (mut w, _) = World::new();
    assert_eq!(w.editor.board_hint(&w.model), Some(HINT_START));
    w.click(v(0.0, 0.0, 0.0));
    assert_eq!(w.editor.board_hint(&w.model), Some(HINT_END));
    w.key(EditKey::Cancel);
    assert_eq!(w.editor.board_hint(&w.model), Some(HINT_START));
    w.editor.set_tool(Tool::Line);
    assert_eq!(w.editor.board_hint(&w.model), None);
}

#[test]
fn changing_tools_drops_the_start_point() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.editor.set_tool(Tool::Rectangle);
    w.editor.set_tool(Tool::Board);
    assert!(w.editor.board_start().is_none());
}

#[test]
fn the_preview_is_the_boards_twelve_edges() {
    let (mut w, stock) = World::new();
    assert!(w.editor.preview().is_empty());
    w.click(v(0.5, 0.5, 0.0));
    w.move_to(v(0.5, 0.5, 0.0));
    assert!(w.editor.preview().is_empty(), "no length yet");
    w.move_to(v(2.5, 0.5, 0.0));
    let edges = w.editor.preview();
    assert_eq!(edges.len(), 12);
    let m = board_transform(v(0.5, 0.5, 0.0), v(2.5, 0.5, 0.0), None).unwrap();
    let size = w
        .model
        .board_size(&PartParams::Board(BoardParams::new(stock, 2.0)))
        .unwrap();
    let corners: Vec<DVec3> = (0..8)
        .map(|i| {
            let local = v(
                if i & 1 == 0 { 0.0 } else { size.x },
                if i & 2 == 0 { 0.0 } else { size.y },
                if i & 4 == 0 { 0.0 } else { size.z },
            );
            m.transform_point3(local)
        })
        .collect();
    for (a, b) in &edges {
        assert!(
            corners.iter().any(|c| close(*c, *a)),
            "{a:?} is not a corner"
        );
        assert!(
            corners.iter().any(|c| close(*c, *b)),
            "{b:?} is not a corner"
        );
        assert!(a.distance(*b) > 0.03, "an edge, not a point");
    }
    // Nothing was added to the model by looking.
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn the_preview_is_empty_without_stock() {
    let mut editor = Editor::new();
    editor.set_tool(Tool::Board);
    let mut w = World {
        model: Model::new(),
        editor,
        view: view(StandardView::Top),
    };
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(2.0, 0.0, 0.0));
    assert!(w.editor.preview().is_empty());
}

// -- a start point on a face -------------------------------------------------------------------

/// A 4 m square wall in the plane x = 0 (y and z from 0 to 4), as one face.
fn wall(model: &mut Model) {
    let corners = [
        v(0.0, 0.0, 0.0),
        v(0.0, 4.0, 0.0),
        v(0.0, 4.0, 4.0),
        v(0.0, 0.0, 4.0),
    ];
    let segments: Vec<_> = (0..4).map(|i| (corners[i], corners[(i + 1) % 4])).collect();
    let mut undo = UndoStack::new();
    let mut target = Target {
        model,
        body: BodyId::Root,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &segments, "Wall").expect("wall");
}

#[test]
fn a_board_started_on_a_face_lies_on_it_with_its_thickness_towards_the_viewer() {
    let (mut w, stock) = World::new();
    wall(&mut w.model);
    w.view = view(StandardView::Iso);
    assert_eq!(w.model.root().geometry().face_count(), 1);
    let start = v(0.0, 1.0, 1.0);
    let toward_viewer = -w.view.ray(w.px(start)).1;
    w.click(start);
    assert!(w.click(v(0.0, 3.0, 1.0)));
    let (instance, params) = w.only_board();
    assert_board(&params, stock, 2.0);
    let (x, y, z, o) = frame(&instance.transform);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
    assert_vec(o, start, "start corner");
    assert!(
        close(z, v(1.0, 0.0, 0.0)) || close(z, v(-1.0, 0.0, 0.0)),
        "thickness axis is the wall's normal: {z:?}"
    );
    assert!(
        z.dot(toward_viewer) > 0.0,
        "the thickness points at the viewer"
    );
    assert_vec(y, z.cross(x), "width axis");
    assert!(
        y.dot(v(0.0, 0.0, 1.0)).abs() > 0.99,
        "the width lies in the wall"
    );
}

#[test]
fn a_board_started_off_every_face_lies_flat_even_when_other_faces_exist() {
    let (mut w, _) = World::new();
    wall(&mut w.model);
    w.view = view(StandardView::Iso);
    w.click(v(2.0, -4.0, 0.0));
    assert!(w.click(v(4.0, -4.0, 0.0)));
    let (instance, _) = w.only_board();
    let (x, y, z, _) = frame(&instance.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
}

// -- menu, toolbar, key, icon, guide -----------------------------------------------------------

#[test]
fn board_is_a_drawing_tool_with_a_button_a_key_and_a_menu_entry() {
    let at = TOOL_BUTTONS
        .iter()
        .position(|(tool, _)| *tool == Tool::Board)
        .expect("a Board button");
    assert_eq!(TOOL_BUTTONS[at].1, "Board");
    assert_eq!(TOOL_BUTTONS[at - 1].0, Tool::Arc3);
    assert_eq!(TOOL_GROUPS[1][TOOL_GROUPS[1].len() - 2], Tool::Board);
    assert!(
        ToolbarLayout::default().toolbars()[1]
            .tools
            .contains(&Tool::Board)
    );
    assert_eq!(icons::TOOLS[at], Tool::Board);
    assert_eq!(tool_shortcut(Tool::Board), "W");
    assert_eq!(input::key("W", NONE), Some(Action::SelectTool(Tool::Board)));
    assert_eq!(tool_key(Tool::Board), "board");
    assert_eq!(tool_from_key("board"), Some(Tool::Board));
}

#[test]
fn an_old_toolbar_file_gets_the_board_button_after_the_three_point_arc() {
    let old = "modeler toolbars 1\ntoolbar 1 top 0 Drawing\ntools line rectangle circle arc arc3\n";
    let layout = ToolbarLayout::parse(old);
    assert_eq!(
        layout.toolbars()[0].tools,
        vec![
            Tool::Line,
            Tool::Rectangle,
            Tool::Circle,
            Tool::Arc,
            Tool::Arc3,
            Tool::Board,
            Tool::Panel
        ]
    );
    let none = ToolbarLayout::parse("modeler toolbars 1\ntoolbar 1 top 0 Mine\ntools line\n");
    assert_eq!(none.toolbars()[0].tools, vec![Tool::Line]);
    // A file that has the button keeps it where it is.
    let new = "modeler toolbars 1\ntoolbar 1 top 0 Mine\ntools board line\n";
    assert_eq!(
        ToolbarLayout::parse(new).toolbars()[0].tools,
        vec![Tool::Board, Tool::Panel, Tool::Line]
    );
}

#[test]
fn the_guide_describes_the_board_tool() {
    let page = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/guide/stock.md"),
    )
    .expect("docs/guide/stock.md exists");
    for needle in [
        "## The Board tool",
        "Tools > Board",
        "`W`",
        "Stock dropdown",
        "type a length",
        "Esc",
        "undo step",
        "share one definition",
    ] {
        assert!(
            page.contains(needle),
            "the Stock page doesn't mention {needle}"
        );
    }
}
