// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Stock field of the material form (`docs/specs/m14-stock-field-ui.md`).

use drydock::materials_panel::{MaterialAction, MaterialForm, MaterialsPanel, materials_panel};
use drydock_kernel::model::{DEFAULT_SHEET_SIZE, Material, MaterialId, Model, ModelEdit, Stock};
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::DVec2;

struct State {
    panel: MaterialsPanel,
    model: Model,
    actions: Vec<MaterialAction>,
}

fn harness(model: Model, form: Option<MaterialForm>) -> Harness<'static, State> {
    let mut panel = MaterialsPanel::default();
    panel.form = form;
    let mut h = Harness::new_ui_state(
        |ui, s: &mut State| {
            if let Some(action) = materials_panel(ui, &mut s.panel, &s.model, None) {
                s.actions.push(action);
            }
        },
        State {
            panel,
            model,
            actions: vec![],
        },
    );
    h.run();
    h
}

fn named(name: &str) -> MaterialForm {
    let mut form = MaterialForm::new_material();
    form.name = name.to_string();
    form
}

// -- the form's data ---------------------------------------------------------------------

#[test]
fn a_new_form_is_board_stock_with_the_default_sheet_size() {
    let form = MaterialForm::new_material();
    assert!(!form.sheet);
    assert_eq!(
        form.sheet_size,
        [DEFAULT_SHEET_SIZE.x, DEFAULT_SHEET_SIZE.y]
    );
    assert_eq!(form.material().unwrap().stock, Stock::Board);
}

#[test]
fn a_sheet_form_gives_sheet_stock() {
    let mut form = named("Ply");
    form.sheet = true;
    form.sheet_size = [1.0, 2.0];
    assert_eq!(
        form.material().unwrap().stock,
        Stock::Sheet {
            size: DVec2::new(1.0, 2.0)
        }
    );
    form.sheet_size = [0.0, 2.0];
    assert_eq!(form.material(), None);
    form.sheet = false;
    assert!(
        form.material().is_some(),
        "board stock ignores the sheet size"
    );
}

#[test]
fn editing_a_sheet_material_fills_the_form() {
    let mut model = Model::new();
    let mut m = Material::new("Ply", [0.5, 0.5, 0.5, 1.0]);
    m.stock = Stock::Sheet {
        size: DVec2::new(1.5, 3.0),
    };
    let id: MaterialId = model.add_material(m, &mut ModelEdit::new());
    let form = MaterialForm::edit(id, model.material(id).unwrap());
    assert!(form.sheet);
    assert_eq!(form.sheet_size, [1.5, 3.0]);
}

// -- the window --------------------------------------------------------------------------

#[test]
fn the_form_has_a_stock_choice_of_board_or_sheet() {
    let h = harness(Model::new(), Some(named("Pine")));
    h.get_by_label("Stock:");
    let board = h.get_by_label("Board");
    let sheet = h.get_by_label("Sheet");
    assert_eq!(board.accesskit_node().role(), Role::RadioButton);
    assert_eq!(board.accesskit_node().toggled(), Some(Toggled::True));
    assert_eq!(sheet.accesskit_node().toggled(), Some(Toggled::False));
    assert!(h.query_by_label("Sheet width (in):").is_none());
}

#[test]
fn choosing_sheet_shows_the_size_in_display_units_with_the_default() {
    let mut h = harness(Model::new(), Some(named("Ply")));
    h.get_by_label("Sheet").click();
    h.run();
    assert!(h.state().panel.form.as_ref().unwrap().sheet);
    h.get_by_label("Sheet width (in):");
    h.get_by_label("Sheet length (in):");
    // 4 ft x 8 ft in inches.
    h.get_by_label_contains("48");
    h.get_by_label_contains("96");
    assert_eq!(
        h.state().panel.form.as_ref().unwrap().sheet_size,
        [DEFAULT_SHEET_SIZE.x, DEFAULT_SHEET_SIZE.y]
    );
}

#[test]
fn ok_creates_a_sheet_material() {
    let mut h = harness(Model::new(), Some(named("Ply")));
    h.get_by_label("Sheet").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let [MaterialAction::Create(material)] = h.state().actions.as_slice() else {
        panic!("{:?}", h.state().actions);
    };
    assert_eq!(material.name, "Ply");
    assert_eq!(
        material.stock,
        Stock::Sheet {
            size: DEFAULT_SHEET_SIZE
        }
    );
}

#[test]
fn the_stock_round_trips_through_edit() {
    let mut model = Model::new();
    let mut m = Material::new("Ply", [0.5, 0.5, 0.5, 1.0]);
    m.stock = Stock::Sheet {
        size: DVec2::new(1.5, 3.0),
    };
    let id = model.add_material(m.clone(), &mut ModelEdit::new());
    let form = MaterialForm::edit(id, model.material(id).unwrap());
    let mut h = harness(model, Some(form));
    assert_eq!(
        h.get_by_label("Sheet").accesskit_node().toggled(),
        Some(Toggled::True)
    );
    h.get_by_label("Sheet width (in):");
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(h.state().actions, vec![MaterialAction::Edit(id, m)]);
}

#[test]
fn switching_back_to_board_makes_board_stock() {
    let mut h = harness(Model::new(), Some(named("Oak")));
    h.get_by_label("Sheet").click();
    h.run();
    h.get_by_label("Board").click();
    h.run();
    assert!(h.query_by_label("Sheet width (in):").is_none());
    h.get_by_label("OK").click();
    h.run();
    let [MaterialAction::Create(material)] = h.state().actions.as_slice() else {
        panic!("{:?}", h.state().actions);
    };
    assert_eq!(material.stock, Stock::Board);
}
