// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Parts scaled by hand show their real size in Entity Info, and Scale and Flip inside a
//! board ask first (`docs/specs/m21-stock-scale-stale.md`).

use drydock::editor::*;
use drydock::entity_info::{EntityInfoPanel, InfoAction, entity_info_panel};
use drydock::freeform::{FREEFORM_LABEL, FreeformQuestion};
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::board::{BoardParams, PanelParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::scale::ScaleStage;
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use eframe::egui::{Key, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

/// A model in millimeters with a 2x4 (38 by 89) and a ply sheet (18, 2400 by 1200).
fn model() -> (Model, StockId, StockId) {
    let mut model = Model::new();
    let mm = LengthFormat::Decimal {
        unit: Unit::Millimeter,
        decimals: 0,
    };
    model.set_length_format(mm, &mut ModelEdit::new()).unwrap();
    let oak = model
        .add_stock_item(StockItem::board("2x4", 0.038, 0.089), &mut ModelEdit::new())
        .unwrap();
    let ply = model
        .add_stock_item(
            StockItem::sheet("Birch ply", 0.018, 2.4, 1.2),
            &mut ModelEdit::new(),
        )
        .unwrap();
    (model, oak, ply)
}

fn place(model: &mut Model, params: impl Into<PartParams>, scale: DVec3) -> InstanceId {
    model
        .add_board(
            BodyId::Root,
            &params.into(),
            DMat4::from_scale(scale),
            &mut ModelEdit::new(),
        )
        .unwrap()
}

struct Info {
    panel: EntityInfoPanel,
    model: Model,
    selection: Vec<Entity>,
    actions: Vec<InfoAction>,
}

fn info(model: Model, selection: Vec<Entity>) -> Harness<'static, Info> {
    let mut h = Harness::new_ui_state(
        |ui, s: &mut Info| {
            if let Some(action) =
                entity_info_panel(ui, &mut s.panel, &s.model, BodyId::Root, &s.selection)
            {
                s.actions.push(action);
            }
        },
        Info {
            panel: EntityInfoPanel::default(),
            model,
            selection,
            actions: vec![],
        },
    );
    h.run();
    h
}

fn field_value(h: &Harness<'_, Info>, label: &str) -> Option<String> {
    h.query_by_role_and_label(Role::TextInput, label)
        .and_then(|n| n.accesskit_node().value())
}

/// Click the field and press Enter, so it commits.
fn commit(h: &mut Harness<'_, Info>, label: &str) {
    h.get_by_role_and_label(Role::TextInput, label).click();
    h.run();
    h.key_press(Key::Enter);
    h.run();
}

/// Replace the field's text and press Enter.
fn type_into(h: &mut Harness<'_, Info>, label: &str, text: &str) {
    let form = &mut h.state_mut().panel.board;
    let field = match label {
        "Length" => &mut form.length,
        "Rip width" => &mut form.rip,
        "Start miter" => &mut form.miter[0],
        other => panic!("{other}"),
    };
    *field = text.to_string();
    h.run();
    commit(h, label);
}

/// Do what the app does with the panel's only action.
fn apply(h: &mut Harness<'_, Info>, editor: &mut Editor) -> bool {
    let action = h.state_mut().actions.pop().expect("an action");
    assert!(h.state().actions.is_empty(), "one action");
    let model = &mut h.state_mut().model;
    let changed = match action {
        InfoAction::SetBoard(instance, params) => editor.set_board_params(model, instance, &params),
        InfoAction::SetBoardReal(instance, params, real) => {
            editor.set_real_board_params(model, instance, &params, real)
        }
        other => panic!("{other:?}"),
    };
    h.run();
    changed
}

/// A 1000 mm 2x4 scaled by `scale`, shown in Entity Info.
fn board(scale: DVec3) -> (Harness<'static, Info>, InstanceId) {
    let (mut model, oak, _) = model();
    let part = place(&mut model, BoardParams::new(oak, 1.0), scale);
    (info(model, vec![Entity::Instance(part)]), part)
}

#[track_caller]
fn size(h: &Harness<'_, Info>, part: InstanceId, want: [f64; 3]) {
    let got = h.state().model.part_size(part).unwrap();
    assert!(got.distance(DVec3::from_array(want)) < 1e-9, "got {got}");
}

#[track_caller]
fn shows(h: &Harness<'_, Info>, label: &str, want: &str) {
    assert_eq!(field_value(h, label).as_deref(), Some(want), "{label}");
}

#[test]
fn a_scaled_board_shows_its_real_sizes() {
    let (h, _) = board(DVec3::new(2.0, 2.0, 0.5));
    shows(&h, "Length", "2000mm");
    shows(&h, "Rip width", "178mm");
    shows(&h, "Planed thickness", "19mm");
}

#[test]
fn an_unscaled_cross_section_stays_blank() {
    let (h, _) = board(DVec3::new(2.0, 1.0, 1.0));
    shows(&h, "Length", "2000mm");
    shows(&h, "Rip width", "");
    shows(&h, "Planed thickness", "");
}

#[test]
fn a_scaled_panel_shows_its_real_length_and_width() {
    let (mut model, _, ply) = model();
    let scale = DVec3::new(2.0, 0.5, 1.0);
    let part = place(&mut model, PanelParams::new(ply, 1.0, 0.8), scale);
    let h = info(model, vec![Entity::Instance(part)]);
    shows(&h, "Length", "2000mm");
    shows(&h, "Width", "400mm");
}

#[test]
fn a_typed_length_is_the_size_the_part_gets() {
    let (mut h, part) = board(DVec3::new(2.0, 2.0, 1.0));
    type_into(&mut h, "Length", "1500");
    let mut editor = Editor::new();
    assert!(apply(&mut h, &mut editor));
    size(&h, part, [1.5, 0.178, 0.038]);
    shows(&h, "Length", "1500mm");
    // The width was not edited: still stretched, and no refusal for being over the stock's.
    shows(&h, "Rip width", "178mm");
    assert_eq!(h.state().panel.board.error, None);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Edit Board"));
}

#[test]
fn typing_the_stored_length_takes_the_stretch_off() {
    let (mut h, part) = board(DVec3::new(2.0, 1.0, 1.0));
    type_into(&mut h, "Length", "1000");
    assert!(apply(&mut h, &mut Editor::new()));
    size(&h, part, [1.0, 0.089, 0.038]);
    shows(&h, "Length", "1000mm");
}

#[test]
fn a_typed_rip_width_takes_the_width_stretch_off_only() {
    let (mut h, part) = board(DVec3::new(2.0, 2.0, 1.0));
    type_into(&mut h, "Rip width", "50");
    assert!(apply(&mut h, &mut Editor::new()));
    size(&h, part, [2.0, 0.050, 0.038]);
}

#[test]
fn a_typed_width_past_the_stock_is_refused() {
    let (mut h, part) = board(DVec3::new(1.0, 2.0, 1.0));
    type_into(&mut h, "Rip width", "100");
    assert!(h.state().actions.is_empty());
    assert_eq!(
        h.state().panel.board.error.as_deref(),
        Some("Rip width is more than the stock's width.")
    );
    size(&h, part, [1.0, 0.178, 0.038]);
}

#[test]
fn leaving_a_scaled_field_alone_asks_for_nothing() {
    let (mut h, _) = board(DVec3::new(2.0, 2.0, 0.5));
    for label in ["Length", "Rip width", "Planed thickness"] {
        commit(&mut h, label);
    }
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
}

#[test]
fn an_end_cut_edit_keeps_the_scaled_size() {
    let (mut h, part) = board(DVec3::new(2.0, 1.0, 1.0));
    type_into(&mut h, "Start miter", "45");
    assert!(apply(&mut h, &mut Editor::new()));
    size(&h, part, [2.0, 0.089, 0.038]);
    shows(&h, "Length", "2000mm");
}

#[test]
fn the_fields_follow_a_change_of_scale_alone() {
    let (mut h, part) = board(DVec3::ONE);
    shows(&h, "Length", "1000mm");
    let mut editor = Editor::new();
    editor.select(vec![Entity::Instance(part)]);
    assert!(editor.flip(0, &mut h.state_mut().model));
    drydock_kernel::transform::transform(
        &mut h.state_mut().model,
        BodyId::Root,
        &[Entity::Instance(part)],
        DMat4::from_scale(DVec3::new(2.0, 1.0, 1.0)),
        &mut UndoStack::new(),
        "Scale",
    )
    .unwrap();
    h.run();
    shows(&h, "Length", "2000mm");
}

// -- inside the board ---------------------------------------------------------------------

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
    definition: DefinitionId,
}

impl World {
    /// A 2 m 2x4 opened for editing with everything in it selected and `tool` picked.
    fn open(tool: Tool) -> World {
        let (mut model, oak, _) = model();
        let part = place(&mut model, BoardParams::new(oak, 2.0), DVec3::ONE);
        let definition = model.root().instance(part).unwrap().definition;
        let mut editor = Editor::new();
        assert!(editor.open_instance(&model, part));
        let geometry = model
            .body(BodyId::Definition(definition))
            .unwrap()
            .geometry();
        let everything: Vec<Entity> = geometry
            .faces()
            .map(|(id, _)| Entity::Face(id))
            .chain(geometry.edges().map(|(id, _)| Entity::Edge(id)))
            .collect();
        editor.select(everything);
        editor.set_tool(tool);
        let mut camera = Camera::default();
        camera.set_standard_view(StandardView::Iso);
        camera.projection = Projection::Parallel;
        camera.zoom_extents(
            &Bounds {
                min: DVec3::splat(-0.5),
                max: DVec3::splat(2.5),
            },
            800.0 / 600.0,
        );
        World {
            model,
            editor,
            view: Viewport {
                camera,
                size_px: (800.0, 600.0),
            },
            definition,
        }
    }

    fn click(&mut self, p: DVec3) -> bool {
        let c: DVec2 = self.view.project(p).expect("visible");
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1)
    }

    fn longest(&self) -> f64 {
        let body = self
            .model
            .body(BodyId::Definition(self.definition))
            .unwrap();
        let xs: Vec<f64> = body
            .geometry()
            .vertices()
            .map(|(_, v)| v.position.x)
            .collect();
        xs.iter().fold(f64::MIN, |a, &b| a.max(b)) - xs.iter().fold(f64::MAX, |a, &b| a.min(b))
    }

    fn parametric(&self) -> bool {
        self.model.is_parametric(self.definition)
    }

    fn question(&self) -> Option<FreeformQuestion> {
        Some(FreeformQuestion {
            definition: self.definition,
            panel: false,
            several: None,
        })
    }

    fn steps(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }
}

/// The handle in the middle of the box's far end face.
const END: DVec3 = DVec3::new(2.0, 0.0445, 0.019);

#[test]
fn grabbing_a_scale_handle_inside_a_board_asks_first() {
    let mut w = World::open(Tool::Scale);
    assert!(!w.click(END));
    assert_eq!(w.editor.freeform_question(), w.question());
    assert!(w.parametric());
    assert_eq!(w.steps(), 0);
    assert!(!w.editor.scale_dragging());
}

#[test]
fn after_yes_the_grab_goes_on_and_scales() {
    let mut w = World::open(Tool::Scale);
    w.click(END);
    assert!(w.editor.answer_freeform(&mut w.model, true));
    assert!(!w.parametric());
    assert_eq!(w.editor.undo_stack().undo_label(), Some(FREEFORM_LABEL));
    assert_eq!(w.editor.scale_tool().unwrap().stage(), ScaleStage::Drag);
    assert!(w.editor.text("2"));
    assert!(w.editor.key(EditKey::Enter, &mut w.model));
    assert!((w.longest() - 4.0).abs() < 1e-9, "{}", w.longest());
    assert_eq!(w.steps(), 2);
}

#[test]
fn after_no_nothing_is_scaled() {
    let mut w = World::open(Tool::Scale);
    w.click(END);
    assert!(!w.editor.answer_freeform(&mut w.model, false));
    assert!(w.parametric());
    assert_eq!(w.steps(), 0);
    assert!(!w.editor.scale_dragging());
    w.click(END);
    assert!(w.editor.freeform_question().is_some());
}

#[test]
fn flip_inside_a_board_asks_first_and_flips_after_yes() {
    let mut w = World::open(Tool::Select);
    assert!(!w.editor.flip(0, &mut w.model));
    assert_eq!(w.editor.freeform_question(), w.question());
    assert!(w.parametric());
    assert_eq!(w.steps(), 0);
    assert!(w.editor.answer_freeform(&mut w.model, true));
    assert!(!w.parametric());
    assert_eq!(w.steps(), 2);
    assert_eq!(w.editor.undo_stack().undo_label(), Some("Flip"));
}

#[test]
fn flip_with_nothing_selected_inside_a_board_does_not_ask() {
    let mut w = World::open(Tool::Select);
    w.editor.select(vec![]);
    assert!(!w.editor.flip(0, &mut w.model));
    assert_eq!(w.editor.freeform_question(), None);
}

#[test]
fn flip_of_the_board_from_outside_does_not_ask() {
    let (mut model, oak, _) = model();
    let part = place(&mut model, BoardParams::new(oak, 2.0), DVec3::ONE);
    let mut editor = Editor::new();
    editor.select(vec![Entity::Instance(part)]);
    assert!(editor.flip(0, &mut model));
    assert_eq!(editor.freeform_question(), None);
}
