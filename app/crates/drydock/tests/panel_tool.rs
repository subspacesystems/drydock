// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Panel tool (`docs/specs/m14-panel-tool.md`): the placement rule, the options window, the
//! tool in the editor (clicks and typed sizes, a rectangle bigger than the sheet is refused),
//! and its menu, toolbar, key and guide entries.

use drydock::chrome::{TOOL_BUTTONS, TOOL_GROUPS, tool_shortcut};
use drydock::editor::*;
use drydock::icons;
use drydock::input::{self, Action, EditKey, Modifiers, Tool};
use drydock::look;
use drydock::panel_tool::{
    HINT_END, HINT_START, NO_STOCK_TEXT, TOO_BIG_TEXT, effective_stock, panel_options_ui,
    panel_placement, panel_stock_items,
};
use drydock::toolbars::{ToolbarLayout, tool_from_key, tool_key};
use drydock_kernel::board::{PanelParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::plane::DrawPlane;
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

const SHIFT: Modifiers = Modifiers {
    shift: true,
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

/// The ground plane: `u` = red, `v` = green, normal = blue.
const GROUND: DrawPlane = DrawPlane {
    u: DVec3::X,
    v: DVec3::Y,
};

// -- panel_placement: the rule -----------------------------------------------------------------

#[test]
fn a_wide_rectangle_on_the_ground_lies_along_red_and_grows_up() {
    let p = panel_placement(v(0.5, 0.25, 0.0), v(2.5, 1.25, 0.0), GROUND).unwrap();
    let (x, y, z, o) = frame(&p.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis: the plane's normal");
    assert_vec(
        o,
        v(0.5, 0.25, 0.0),
        "origin: the corner with the smallest x and y",
    );
    assert!((p.length - 2.0).abs() < 1e-9 && (p.width - 1.0).abs() < 1e-9);
    assert_eq!(p.transform.w_axis.w, 1.0);
}

#[test]
fn the_corners_may_be_given_in_either_order() {
    let p = panel_placement(v(2.5, 1.25, 0.0), v(0.5, 0.25, 0.0), GROUND).unwrap();
    let (x, y, z, o) = frame(&p.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(o, v(0.5, 0.25, 0.0), "origin");
    // The other diagonal.
    let p = panel_placement(v(0.5, 1.25, 0.0), v(2.5, 0.25, 0.0), GROUND).unwrap();
    assert_vec(frame(&p.transform).3, v(0.5, 0.25, 0.0), "origin");
}

#[test]
fn the_longer_side_is_the_length_even_when_it_runs_along_green() {
    // 1 along red, 2 along green: the length axis is green, the width axis points to -red.
    let p = panel_placement(v(0.0, 0.0, 0.0), v(1.0, 2.0, 0.0), GROUND).unwrap();
    let (x, y, z, o) = frame(&p.transform);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
    assert_vec(y, v(-1.0, 0.0, 0.0), "width axis: z cross x");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(
        o,
        v(1.0, 0.0, 0.0),
        "origin: the corner smallest along x and y",
    );
    assert!((p.length - 2.0).abs() < 1e-9 && (p.width - 1.0).abs() < 1e-9);
}

#[test]
fn a_square_keeps_the_first_drawing_direction_as_its_length() {
    let p = panel_placement(v(0.0, 0.0, 0.0), v(1.0, -1.0, 0.0), GROUND).unwrap();
    let (x, _, _, o) = frame(&p.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(o, v(0.0, -1.0, 0.0), "origin");
}

#[test]
fn a_rectangle_on_a_wall_grows_along_the_planes_normal() {
    // The plane x = 5 with u = green, v = blue: its normal u cross v is red.
    let plane = DrawPlane {
        u: DVec3::Y,
        v: DVec3::Z,
    };
    let p = panel_placement(v(5.0, 0.0, 0.0), v(5.0, 3.0, 1.0), plane).unwrap();
    let (x, y, z, o) = frame(&p.transform);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
    assert_vec(y, v(0.0, 0.0, 1.0), "width axis");
    assert_vec(z, v(1.0, 0.0, 0.0), "thickness axis");
    assert_vec(o, v(5.0, 0.0, 0.0), "origin");
    assert!((p.length - 3.0).abs() < 1e-9 && (p.width - 1.0).abs() < 1e-9);
    // The same rectangle on the plane seen from the other side (u and v swapped sign).
    let flipped = DrawPlane {
        u: DVec3::Z,
        v: DVec3::Y,
    };
    let p = panel_placement(v(5.0, 0.0, 0.0), v(5.0, 3.0, 1.0), flipped).unwrap();
    let (x, y, z, o) = frame(&p.transform);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
    assert_vec(z, v(-1.0, 0.0, 0.0), "thickness axis: the flipped normal");
    assert_vec(y, z.cross(x), "width axis: -blue here");
    assert_vec(
        o,
        v(5.0, 0.0, 1.0),
        "origin: the width runs down from here to the rectangle's low edge",
    );
}

#[test]
fn a_point_off_the_plane_is_moved_into_it() {
    let on = panel_placement(v(0.0, 0.0, 0.0), v(2.0, 1.0, 0.0), GROUND).unwrap();
    let off = panel_placement(v(0.0, 0.0, 0.0), v(2.0, 1.0, 7.0), GROUND).unwrap();
    assert_eq!(on, off);
}

#[test]
fn the_frame_is_a_right_handed_rotation_and_covers_the_rectangle() {
    let planes = [
        GROUND,
        DrawPlane {
            u: DVec3::Y,
            v: DVec3::Z,
        },
        DrawPlane {
            u: DVec3::Z,
            v: DVec3::X,
        },
    ];
    let spans = [(0.3, -1.2), (-2.0, 0.7), (1.5, 1.5), (-0.4, -0.9)];
    for plane in planes {
        for (du, dv) in spans {
            let a = v(1.0, 2.0, 3.0);
            let b = a + plane.u * du + plane.v * dv;
            let p = panel_placement(a, b, plane).unwrap();
            let (x, y, z, _) = frame(&p.transform);
            for axis in [x, y, z] {
                assert!((axis.length() - 1.0).abs() < 1e-9);
            }
            assert!(x.dot(y).abs() < 1e-9 && y.dot(z).abs() < 1e-9 && x.dot(z).abs() < 1e-9);
            assert!(close(x.cross(y), z), "right-handed");
            assert_vec(z, plane.u.cross(plane.v), "thickness axis");
            assert!((p.length - du.abs().max(dv.abs())).abs() < 1e-9);
            assert!((p.width - du.abs().min(dv.abs())).abs() < 1e-9);
            // The z = 0 face of the box is exactly the rectangle: its corners are the
            // rectangle's four corners.
            let box_corners = [
                p.transform.transform_point3(v(0.0, 0.0, 0.0)),
                p.transform.transform_point3(v(p.length, 0.0, 0.0)),
                p.transform.transform_point3(v(p.length, p.width, 0.0)),
                p.transform.transform_point3(v(0.0, p.width, 0.0)),
            ];
            let rect = [
                a,
                a + plane.u * du,
                a + plane.u * du + plane.v * dv,
                a + plane.v * dv,
            ];
            for corner in rect {
                assert!(
                    box_corners.iter().any(|c| close(*c, corner)),
                    "{corner:?} is not a corner of the panel"
                );
            }
        }
    }
}

#[test]
fn no_placement_for_a_rectangle_with_no_area() {
    assert!(panel_placement(v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0), GROUND).is_none());
    assert!(panel_placement(v(0.0, 0.0, 0.0), v(0.0, 2.0, 0.0), GROUND).is_none());
    assert!(panel_placement(v(1.0, 1.0, 0.0), v(1.0, 1.0, 0.0), GROUND).is_none());
    assert!(panel_placement(v(0.0, 0.0, 0.0), v(2.0, 1e-9, 0.0), GROUND).is_none());
    assert!(panel_placement(v(0.0, 0.0, 0.0), v(2.0, 0.001, 0.0), GROUND).is_some());
}

// -- the stock list ----------------------------------------------------------------------------

fn add(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

fn two_by_four(model: &mut Model) -> StockId {
    add(model, StockItem::board("2x4", 0.038, 0.089))
}

/// 2.4 m by 1.2 m, 18 mm thick.
fn plywood(model: &mut Model) -> StockId {
    add(model, StockItem::sheet("Birch ply", 0.018, 2.4, 1.2))
}

fn mdf(model: &mut Model) -> StockId {
    add(model, StockItem::sheet("MDF", 0.012, 2.4, 1.2))
}

#[test]
fn the_sheet_stock_list_has_the_sheet_items_only() {
    let mut model = Model::new();
    assert!(panel_stock_items(&model).is_empty());
    let _ = two_by_four(&mut model);
    let a = plywood(&mut model);
    let b = mdf(&mut model);
    assert_eq!(
        panel_stock_items(&model),
        vec![(a, "Birch ply".to_string()), (b, "MDF".to_string())]
    );
}

#[test]
fn the_picked_sheet_stays_while_the_model_has_it() {
    let mut model = Model::new();
    let board = two_by_four(&mut model);
    let a = plywood(&mut model);
    let b = mdf(&mut model);
    assert_eq!(effective_stock(None, &model), Some(a), "lowest id");
    assert_eq!(effective_stock(Some(b), &model), Some(b));
    assert_eq!(
        effective_stock(Some(board), &model),
        Some(a),
        "a board is no sheet"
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
            if panel_options_ui(ui, &mut s.picked, &s.model) {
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

fn sheet_box(h: &Harness<'_, Options>) -> Option<String> {
    h.query_by_role_and_label(Role::ComboBox, "Sheet:")
        .and_then(|n| n.accesskit_node().value())
}

#[test]
fn without_sheet_stock_the_options_point_to_the_stock_window() {
    let h = options(Model::new(), None);
    h.get_by_label(NO_STOCK_TEXT);
    assert!(sheet_box(&h).is_none());
    // Only boards is the same.
    let mut model = Model::new();
    let _ = two_by_four(&mut model);
    let h = options(model, None);
    h.get_by_label(NO_STOCK_TEXT);
    assert!(sheet_box(&h).is_none());
}

#[test]
fn the_dropdown_shows_the_first_sheet_until_another_is_picked() {
    let mut model = Model::new();
    let _ = two_by_four(&mut model);
    let _ = plywood(&mut model);
    let b = mdf(&mut model);
    let mut h = options(model, None);
    assert_eq!(sheet_box(&h).as_deref(), Some("Birch ply"));
    assert!(h.query_by_label(NO_STOCK_TEXT).is_none());
    h.get_by_role_and_label(Role::ComboBox, "Sheet:").click();
    h.run();
    h.get_by_label("MDF");
    assert!(h.query_by_label("2x4").is_none(), "boards are not offered");
    h.get_by_label("MDF").click();
    h.run();
    assert_eq!(h.state().picked, Some(b));
    assert_eq!(h.state().changes, 1);
    assert_eq!(sheet_box(&h).as_deref(), Some("MDF"));
    // Choosing the item already shown is not a change.
    h.get_by_role_and_label(Role::ComboBox, "Sheet:").click();
    h.run();
    h.get_all_by_label("MDF").last().unwrap().click();
    h.run();
    assert_eq!(h.state().changes, 1);
}

#[test]
fn a_picked_item_that_is_gone_shows_the_fallback() {
    let mut model = Model::new();
    let _ = plywood(&mut model);
    let b = mdf(&mut model);
    model.remove_stock_item(b, &mut ModelEdit::new()).unwrap();
    let h = options(model, Some(b));
    assert_eq!(sheet_box(&h).as_deref(), Some("Birch ply"));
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
    /// A model in meters with a 2x4 (id 1) and a 2.4 x 1.2 m sheet of 18 mm plywood (returned),
    /// looked at from above.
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
        let _ = two_by_four(&mut model);
        let stock = plywood(&mut model);
        let mut editor = Editor::new();
        editor.set_tool(Tool::Panel);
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
        assert!(self.editor.text(text), "the Panel tool takes typed text");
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

    fn panel_count(&self) -> usize {
        self.model.board_definitions().count()
    }

    /// The only panel placed: its instance and its definition's values.
    fn only_panel(&self) -> (Instance, PanelParams) {
        let all = self.instances();
        assert_eq!(all.len(), 1, "one instance in the root");
        let instance = all[0].1.clone();
        let params = self
            .model
            .board_params(instance.definition)
            .expect("a panel definition")
            .clone();
        let PartParams::Panel(panel) = params else {
            panic!("not a panel: {params:?}");
        };
        (instance, panel)
    }
}

fn assert_panel(panel: &PanelParams, stock: StockId, length: f64, width: f64) {
    assert_eq!(panel.stock, stock);
    assert!(
        (panel.length - length).abs() < 1e-6,
        "length {}",
        panel.length
    );
    assert!((panel.width - width).abs() < 1e-6, "width {}", panel.width);
}

#[test]
fn two_clicks_make_a_panel_on_the_rectangle() {
    let (mut w, stock) = World::new();
    assert!(!w.click(v(0.5, 0.5, 0.0)));
    assert_eq!(w.undo_count(), 0, "the first click changes nothing");
    assert_vec(
        w.editor.panel_start().unwrap(),
        v(0.5, 0.5, 0.0),
        "the first corner",
    );
    assert!(w.click(v(1.5, 1.0, 0.0)));
    assert_eq!(w.undo_count(), 1);
    let (instance, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.0, 0.5);
    let (x, y, z, o) = frame(&instance.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(y, v(0.0, 1.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis: up from the ground");
    assert_vec(o, v(0.5, 0.5, 0.0), "origin");
    assert_eq!(w.model.made_from(instance.definition), Some(stock));
    let size = w
        .model
        .board_size(&PartParams::Panel(panel.clone()))
        .unwrap();
    assert_vec(size, v(1.0, 0.5, 0.018), "the box: the sheet's thickness");
    assert!(w.editor.panel_start().is_none(), "ready for the next panel");
    assert_eq!(w.editor.tool(), Tool::Panel);
    let id = w.instances()[0].0;
    assert_eq!(w.editor.selection(), [Entity::Instance(id)]);
    assert_eq!(
        w.model.root().geometry().face_count(),
        0,
        "the rectangle itself is not drawn into the model"
    );
}

#[test]
fn the_second_corner_may_be_on_any_side_of_the_first() {
    let (mut w, stock) = World::new();
    w.click(v(1.5, 1.0, 0.0));
    assert!(w.click(v(0.5, 0.5, 0.0)));
    let (instance, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.0, 0.5);
    let (x, _, z, o) = frame(&instance.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(o, v(0.5, 0.5, 0.0), "origin: the smallest corner");
}

#[test]
fn a_tall_rectangle_makes_its_length_along_green() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    assert!(w.click(v(0.5, 1.5, 0.0)));
    let (instance, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.5, 0.5);
    let (x, y, z, o) = frame(&instance.transform);
    assert_vec(x, v(0.0, 1.0, 0.0), "length axis");
    assert_vec(y, v(-1.0, 0.0, 0.0), "width axis");
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis");
    assert_vec(o, v(0.5, 0.0, 0.0), "origin");
}

#[test]
fn a_second_click_that_makes_no_area_places_nothing() {
    let (mut w, _) = World::new();
    w.click(v(1.0, 1.0, 0.0));
    assert!(!w.click(v(1.0, 1.0, 0.0)));
    assert!(!w.click(v(3.0, 1.0, 0.0)), "a line is no rectangle");
    assert_eq!(w.undo_count(), 0);
    assert!(w.instances().is_empty());
    assert!(
        w.editor.panel_start().is_some(),
        "still waiting for a corner"
    );
}

// -- bigger than the sheet is refused ----------------------------------------------------------

#[test]
fn a_rectangle_the_size_of_the_sheet_is_accepted_either_way_round() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    assert!(w.click(v(2.4, 1.2, 0.0)));
    let (_, panel) = w.only_panel();
    assert_panel(&panel, stock, 2.4, 1.2);
    w.click(v(-3.0, 0.0, 0.0));
    assert!(w.click(v(-1.8, 2.4, 0.0)), "standing on its short side");
    assert_eq!(w.instances().len(), 2);
    assert_eq!(w.panel_count(), 1, "the same panel: one definition");
}

#[test]
fn a_rectangle_over_the_sheets_length_is_refused() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    assert!(!w.click(v(2.6, 0.5, 0.0)));
    assert_eq!(w.editor.message(), Some(TOO_BIG_TEXT));
    assert!(w.instances().is_empty());
    assert_eq!(w.panel_count(), 0);
    assert_eq!(w.undo_count(), 0);
    assert!(
        w.editor.panel_start().is_some(),
        "the first corner stays so another corner can be tried"
    );
    assert_eq!(w.editor.panel_hint(&w.model), Some(HINT_END));
    // A rectangle that fits is placed from the same corner, and the message goes.
    assert!(w.click(v(2.0, 1.0, 0.0)));
    assert_eq!(w.instances().len(), 1);
    assert_eq!(w.undo_count(), 1);
    assert_ne!(w.editor.message(), Some(TOO_BIG_TEXT));
}

#[test]
fn a_rectangle_over_the_sheets_width_is_refused() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    // 2.0 by 1.3: the long side fits the sheet's length, the short side is over its width.
    assert!(!w.click(v(2.0, 1.3, 0.0)));
    assert_eq!(w.editor.message(), Some(TOO_BIG_TEXT));
    assert!(w.instances().is_empty());
    // Both sides over the width, though each is under the length.
    assert!(!w.click(v(1.3, 1.3, 0.0)));
    assert_eq!(w.editor.message(), Some(TOO_BIG_TEXT));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

// -- typed sizes -------------------------------------------------------------------------------

#[test]
fn two_typed_sizes_make_a_panel_towards_the_pointer() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 3.0, 0.0));
    w.type_text("1.5,0.5");
    assert_eq!(w.editor.typed(), "1.5,0.5");
    assert!(w.key(EditKey::Enter));
    assert_eq!(w.undo_count(), 1);
    let (instance, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.5, 0.5);
    let (x, _, _, o) = frame(&instance.transform);
    assert_vec(x, v(1.0, 0.0, 0.0), "length axis");
    assert_vec(o, v(0.0, 0.0, 0.0), "origin: the pointer is up and right");
    assert_eq!(w.editor.typed(), "");
    assert!(w.editor.panel_start().is_none());
}

#[test]
fn typed_sizes_run_the_way_the_pointer_is() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(-3.0, -3.0, 0.0));
    w.type_text("1.5,0.5");
    assert!(w.key(EditKey::Enter));
    let (instance, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.5, 0.5);
    assert_vec(
        frame(&instance.transform).3,
        v(-1.5, -0.5, 0.0),
        "origin: the rectangle is down and left of the first corner",
    );
}

#[test]
fn the_first_typed_size_goes_along_the_first_drawing_direction() {
    // 0.5 along red, 1.5 along green: the longer side, along green, is the length.
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 3.0, 0.0));
    w.type_text("0.5,1.5");
    assert!(w.key(EditKey::Enter));
    let (instance, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.5, 0.5);
    assert_vec(
        frame(&instance.transform).0,
        v(0.0, 1.0, 0.0),
        "length axis",
    );
}

#[test]
fn two_typed_sizes_need_no_pointer_movement() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.type_text("1,0.5");
    assert!(w.key(EditKey::Enter));
    let (_, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.0, 0.5);
}

#[test]
fn one_typed_size_takes_the_other_from_the_pointer() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 0.5, 0.0));
    w.type_text("1");
    assert!(w.key(EditKey::Enter));
    let (_, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.0, 0.5);
    // With the pointer level with the first corner there is no other side.
    w.click(v(0.0, 2.0, 0.0));
    w.move_to(v(3.0, 2.0, 0.0));
    w.type_text("1");
    assert!(!w.key(EditKey::Enter));
    assert_eq!(w.instances().len(), 1);
    assert!(w.editor.message().is_some());
    assert!(w.editor.panel_start().is_some(), "the first corner stays");
}

#[test]
fn typed_sizes_over_the_sheet_are_refused() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 3.0, 0.0));
    w.type_text("3,0.5");
    assert!(!w.key(EditKey::Enter));
    assert_eq!(w.editor.message(), Some(TOO_BIG_TEXT));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
    assert_eq!(w.editor.typed(), "", "the typed text is cleared");
    assert!(w.editor.panel_start().is_some(), "the first corner stays");
    // Each side over the sheet's width.
    w.type_text("1.3,1.3");
    assert!(!w.key(EditKey::Enter));
    assert_eq!(w.editor.message(), Some(TOO_BIG_TEXT));
    assert!(w.instances().is_empty());
    // And the sheet's own size is fine.
    w.type_text("2.4,1.2");
    assert!(w.key(EditKey::Enter));
    assert_eq!(w.instances().len(), 1);
}

#[test]
fn typed_sizes_in_the_models_unit() {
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
    w.move_to(v(1.0, 1.0, 0.0));
    w.type_text("600,400");
    assert!(w.key(EditKey::Enter));
    let (_, panel) = w.only_panel();
    assert_panel(&panel, stock, 0.6, 0.4);
}

#[test]
fn typed_text_that_is_not_two_lengths_changes_nothing() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(3.0, 3.0, 0.0));
    for text in ["1x", "1,2,3", "0,1", "-1,1"] {
        w.type_text(text);
        assert!(!w.key(EditKey::Enter), "{text:?}");
        assert!(w.instances().is_empty(), "{text:?}");
        assert!(w.editor.message().is_some(), "{text:?}");
        assert_eq!(w.editor.typed(), "", "{text:?}: cleared");
        assert!(
            w.editor.panel_start().is_some(),
            "{text:?}: the corner stays"
        );
    }
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn typing_needs_a_first_corner_first() {
    let (mut w, _) = World::new();
    w.type_text("1,1");
    assert!(!w.key(EditKey::Enter));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

// -- measurement, preview, hint, undo ---------------------------------------------------------

#[test]
fn the_measurement_box_shows_the_dimensions() {
    let (mut w, _) = World::new();
    let (label, value) = w.editor.measurement(&w.model).expect("a measurement box");
    assert_eq!(label, "Dimensions");
    assert_eq!(value, "");
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(1.0, 0.5, 0.0));
    let (label, value) = w.editor.measurement(&w.model).unwrap();
    assert_eq!(label, "Dimensions");
    assert!(value.contains("1m") && value.contains("0.5m"), "{value:?}");
}

#[test]
fn the_preview_is_the_rectangles_four_edges() {
    let (mut w, _) = World::new();
    assert!(w.editor.preview().is_empty());
    w.click(v(0.5, 0.5, 0.0));
    w.move_to(v(2.0, 1.5, 0.0));
    let edges = w.editor.preview();
    assert_eq!(edges.len(), 4);
    let corners = [
        v(0.5, 0.5, 0.0),
        v(2.0, 0.5, 0.0),
        v(2.0, 1.5, 0.0),
        v(0.5, 1.5, 0.0),
    ];
    for (a, b) in &edges {
        assert!(corners.iter().any(|c| close(*c, *a)), "{a:?}");
        assert!(corners.iter().any(|c| close(*c, *b)), "{b:?}");
        assert!(a.distance(*b) > 0.4, "an edge, not a point");
    }
    // Looking changes nothing in the model.
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn escape_drops_the_rectangle_in_progress() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.move_to(v(2.0, 1.0, 0.0));
    w.type_text("1");
    w.key(EditKey::Cancel);
    assert!(w.editor.panel_start().is_none());
    assert_eq!(w.editor.typed(), "");
    assert!(w.editor.preview().is_empty());
    assert_eq!(w.editor.panel_hint(&w.model), Some(HINT_START));
    assert!(!w.click(v(1.0, 1.0, 0.0)), "the next click starts again");
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn undo_takes_the_whole_panel_away_in_one_step_and_redo_puts_it_back() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.click(v(1.0, 0.5, 0.0));
    assert_eq!(
        w.undo_count(),
        1,
        "one step for the definition and the instance"
    );
    assert_eq!(w.panel_count(), 1);
    assert!(w.key(EditKey::Undo));
    assert!(w.instances().is_empty());
    assert_eq!(w.panel_count(), 0, "the new definition goes too");
    assert!(w.model.stock_item(stock).is_some(), "the stock item stays");
    assert!(w.key(EditKey::Redo));
    let (_, panel) = w.only_panel();
    assert_panel(&panel, stock, 1.0, 0.5);
}

#[test]
fn undo_while_placing_drops_the_first_corner() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.key(EditKey::Undo);
    assert!(w.editor.panel_start().is_none());
}

#[test]
fn changing_tools_drops_the_first_corner() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.editor.set_tool(Tool::Rectangle);
    w.editor.set_tool(Tool::Panel);
    assert!(w.editor.panel_start().is_none());
}

#[test]
fn the_hint_follows_the_steps_and_only_shows_for_the_panel_tool() {
    let (mut w, _) = World::new();
    assert_eq!(w.editor.panel_hint(&w.model), Some(HINT_START));
    w.click(v(0.0, 0.0, 0.0));
    assert_eq!(w.editor.panel_hint(&w.model), Some(HINT_END));
    w.key(EditKey::Cancel);
    assert_eq!(w.editor.panel_hint(&w.model), Some(HINT_START));
    w.editor.set_tool(Tool::Board);
    assert_eq!(w.editor.panel_hint(&w.model), None);
}

// -- stock and definitions ---------------------------------------------------------------------

#[test]
fn identical_panels_share_a_definition() {
    let (mut w, stock) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.click(v(1.0, 0.5, 0.0));
    w.click(v(-3.0, 0.0, 0.0));
    w.click(v(-2.0, 0.5, 0.0));
    assert_eq!(w.instances().len(), 2);
    assert_eq!(w.panel_count(), 1);
    let all = w.instances();
    assert_eq!(all[0].1.definition, all[1].1.definition);
    // A panel the other way round (the same length and width) is the same definition.
    w.click(v(0.0, 2.0, 0.0));
    w.click(v(0.5, 3.0, 0.0));
    assert_eq!(w.instances().len(), 3);
    assert_eq!(w.panel_count(), 1);
    // A different size is another definition.
    w.click(v(0.0, -2.0, 0.0));
    w.click(v(0.8, -1.5, 0.0));
    assert_eq!(w.panel_count(), 2);
    for (_, params) in w.model.board_definitions() {
        assert_eq!(params.stock(), stock);
    }
}

#[test]
fn the_last_sheet_used_stays_picked() {
    let (mut w, a) = World::new();
    let b = mdf(&mut w.model);
    assert_eq!(w.editor.panel_stock(&w.model), Some(a));
    w.editor.set_panel_stock(Some(b));
    assert_eq!(w.editor.panel_stock(&w.model), Some(b));
    w.click(v(0.0, 0.0, 0.0));
    w.click(v(1.0, 0.5, 0.0));
    w.click(v(0.0, 1.0, 0.0));
    w.click(v(1.0, 1.5, 0.0));
    for (_, params) in w.model.board_definitions() {
        assert_eq!(params.stock(), b);
    }
    let (_, params) = w.model.board_definitions().next().unwrap();
    let size = w.model.board_size(params).unwrap();
    assert!(
        (size.z - 0.012).abs() < 1e-9,
        "the picked sheet's thickness"
    );
    w.editor.set_tool(Tool::Line);
    w.editor.set_tool(Tool::Panel);
    assert_eq!(w.editor.panel_stock(&w.model), Some(b));
    w.model.remove_stock_item(b, &mut ModelEdit::new()).unwrap();
    assert_eq!(w.editor.panel_stock(&w.model), Some(a));
}

#[test]
fn a_board_is_never_the_stock_of_a_panel() {
    let (mut w, a) = World::new();
    let board = w
        .model
        .stock_items()
        .find(|(_, item)| matches!(item.kind, StockKind::Board { .. }))
        .map(|(id, _)| id)
        .unwrap();
    w.editor.set_panel_stock(Some(board));
    assert_eq!(w.editor.panel_stock(&w.model), Some(a));
}

#[test]
fn with_no_sheet_stock_the_tool_points_to_the_stock_window() {
    let mut model = Model::new();
    let _ = two_by_four(&mut model);
    let mut editor = Editor::new();
    editor.set_tool(Tool::Panel);
    let mut w = World {
        model,
        editor,
        view: view(StandardView::Top),
    };
    assert_eq!(w.editor.panel_stock(&w.model), None);
    assert_eq!(w.editor.panel_hint(&w.model), Some(NO_STOCK_TEXT));
    assert!(!w.click(v(0.0, 0.0, 0.0)));
    assert_eq!(w.editor.message(), Some(NO_STOCK_TEXT));
    assert!(w.editor.panel_start().is_none());
    assert!(!w.click(v(2.0, 1.0, 0.0)));
    assert!(w.instances().is_empty());
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn board_and_panel_tools_do_not_share_a_start_point() {
    let (mut w, _) = World::new();
    w.click(v(0.0, 0.0, 0.0));
    w.editor.set_tool(Tool::Board);
    assert!(w.editor.board_start().is_none());
    assert!(w.editor.panel_start().is_none());
}

// -- a plane that is a face --------------------------------------------------------------------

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
fn a_rectangle_on_a_face_makes_a_panel_standing_out_of_it_towards_the_viewer() {
    let (mut w, stock) = World::new();
    wall(&mut w.model);
    w.view = view(StandardView::Iso);
    assert_eq!(w.model.root().geometry().face_count(), 1);
    let first = v(0.0, 1.0, 1.0);
    let toward_viewer = -w.view.ray(w.px(first)).1;
    w.click(first);
    assert!(w.click(v(0.0, 3.0, 2.0)));
    let (instance, panel) = w.only_panel();
    assert_panel(&panel, stock, 2.0, 1.0);
    let (x, y, z, _) = frame(&instance.transform);
    assert!(
        close(z, v(1.0, 0.0, 0.0)) || close(z, v(-1.0, 0.0, 0.0)),
        "thickness axis is the wall's normal: {z:?}"
    );
    assert!(
        z.dot(toward_viewer) > 0.0,
        "the thickness points at the viewer"
    );
    assert_vec(y, z.cross(x), "width axis");
    // The panel's z = 0 face is the rectangle: y from 1 to 3, z from 1 to 2, in the wall.
    let m = instance.transform;
    let corners = [
        m.transform_point3(v(0.0, 0.0, 0.0)),
        m.transform_point3(v(2.0, 0.0, 0.0)),
        m.transform_point3(v(2.0, 1.0, 0.0)),
        m.transform_point3(v(0.0, 1.0, 0.0)),
    ];
    for c in &corners {
        assert!(c.x.abs() < 1e-6, "in the wall's plane: {c:?}");
    }
    let min_y = corners.iter().map(|c| c.y).fold(f64::MAX, f64::min);
    let max_y = corners.iter().map(|c| c.y).fold(f64::MIN, f64::max);
    let min_z = corners.iter().map(|c| c.z).fold(f64::MAX, f64::min);
    let max_z = corners.iter().map(|c| c.z).fold(f64::MIN, f64::max);
    assert!(
        (min_y - 1.0).abs() < 1e-6 && (max_y - 3.0).abs() < 1e-6,
        "{min_y} {max_y}"
    );
    assert!(
        (min_z - 1.0).abs() < 1e-6 && (max_z - 2.0).abs() < 1e-6,
        "{min_z} {max_z}"
    );
}

#[test]
fn a_first_click_off_every_face_uses_the_ground() {
    let (mut w, _) = World::new();
    wall(&mut w.model);
    w.view = view(StandardView::Iso);
    w.click(v(2.0, -4.0, 0.0));
    assert!(w.click(v(3.0, -3.5, 0.0)));
    let (instance, _) = w.only_panel();
    let (_, _, z, _) = frame(&instance.transform);
    assert_vec(z, v(0.0, 0.0, 1.0), "thickness axis: up");
}

// -- menu, toolbar, key, icon, guide -----------------------------------------------------------

#[test]
fn panel_is_a_drawing_tool_with_a_button_a_key_and_a_menu_entry() {
    let at = TOOL_BUTTONS
        .iter()
        .position(|(tool, _)| *tool == Tool::Panel)
        .expect("a Panel button");
    assert_eq!(TOOL_BUTTONS[at].1, "Panel");
    assert_eq!(TOOL_BUTTONS[at - 1].0, Tool::Board);
    assert_eq!(*TOOL_GROUPS[1].last().unwrap(), Tool::Panel);
    assert!(
        ToolbarLayout::default().toolbars()[1]
            .tools
            .contains(&Tool::Panel)
    );
    assert_eq!(icons::TOOLS[at], Tool::Panel);
    assert_eq!(tool_shortcut(Tool::Panel), "Shift+W");
    assert_eq!(
        input::key("W", SHIFT),
        Some(Action::SelectTool(Tool::Panel))
    );
    assert_eq!(input::key("W", NONE), Some(Action::SelectTool(Tool::Board)));
    assert_eq!(tool_key(Tool::Panel), "panel");
    assert_eq!(tool_from_key("panel"), Some(Tool::Panel));
}

#[test]
fn an_old_toolbar_file_gets_the_panel_button_after_the_board_button() {
    // Written when Board existed but Panel did not.
    let old = "modeler toolbars 1\ntoolbar 1 top 0 Drawing\ntools line rectangle board arc3\n";
    assert_eq!(
        ToolbarLayout::parse(old).toolbars()[0].tools,
        vec![
            Tool::Line,
            Tool::Rectangle,
            Tool::Board,
            Tool::Panel,
            Tool::Arc3
        ]
    );
    // Written before Board: both come after the 3-Point Arc, Panel after Board.
    let older = "modeler toolbars 1\ntoolbar 1 top 0 Drawing\ntools line arc3 move\n";
    assert_eq!(
        ToolbarLayout::parse(older).toolbars()[0].tools,
        vec![Tool::Line, Tool::Arc3, Tool::Board, Tool::Panel, Tool::Move]
    );
    // A toolbar without either neighbour stays as it is.
    let none = ToolbarLayout::parse("modeler toolbars 1\ntoolbar 1 top 0 Mine\ntools line\n");
    assert_eq!(none.toolbars()[0].tools, vec![Tool::Line]);
    // A file that has the button keeps it where it is.
    let new = "modeler toolbars 1\ntoolbar 1 top 0 Mine\ntools panel line\n";
    assert_eq!(
        ToolbarLayout::parse(new).toolbars()[0].tools,
        vec![Tool::Panel, Tool::Line]
    );
}

#[test]
fn the_guide_describes_the_panel_tool() {
    let guide = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/guide");
    let page = std::fs::read_to_string(guide.join("stock.md")).expect("docs/guide/stock.md");
    for needle in [
        "## The Panel tool",
        "Tools > Panel",
        "`Shift+W`",
        "Sheet dropdown",
        "Rectangle tool",
        "grows along the plane's normal",
        "bigger than the sheet",
        "undo step",
        "share one definition",
    ] {
        assert!(
            page.contains(needle),
            "the Stock page doesn't mention {needle}"
        );
    }
    let keys = std::fs::read_to_string(guide.join("shortcuts.md")).expect("shortcuts.md");
    assert!(keys.contains("| Panel | `Shift+W` |"));
}
