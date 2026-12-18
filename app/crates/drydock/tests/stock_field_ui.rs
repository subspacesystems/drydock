// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The material form has no Stock field (`docs/specs/m14-material-no-stock-type.md`, which
//! removed the one of `docs/specs/m14-stock-field-ui.md`): a material is only a look; boards and
//! sheets are stock items.

use drydock::materials_panel::{MaterialAction, MaterialForm, MaterialsPanel, materials_panel};
use drydock_kernel::model::{Material, Model, ModelEdit, Texture};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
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

fn assert_no_stock_field(h: &Harness<'static, State>) {
    for label in ["Stock", "Stock:", "Board", "Sheet"] {
        assert!(
            h.query_by_label(label).is_none(),
            "the material form still shows {label:?}"
        );
    }
    for part in ["Sheet width", "Sheet length"] {
        assert!(
            h.query_by_label_contains(part).is_none(),
            "the material form still shows {part:?}"
        );
    }
}

#[test]
fn a_new_material_form_has_no_stock_field() {
    let h = harness(Model::new(), Some(named("Pine")));
    // The form is open: its name field and buttons are there.
    h.get_by_label("OK");
    assert_no_stock_field(&h);
}

#[test]
fn an_edit_form_has_no_stock_field() {
    let mut model = Model::new();
    let id = model.add_material(
        Material::new("Ply", [0.5, 0.5, 0.5, 1.0]),
        &mut ModelEdit::new(),
    );
    let form = MaterialForm::edit(id, model.material(id).unwrap());
    let h = harness(model, Some(form));
    h.get_by_label("OK");
    assert_no_stock_field(&h);
}

#[test]
fn ok_creates_a_material_of_name_color_and_texture_only() {
    let mut form = named("Ply");
    form.texture = "ply.png".to_string();
    form.size = [0.5, 2.0];
    let mut h = harness(Model::new(), Some(form));
    h.get_by_label("OK").click();
    h.run();
    let [MaterialAction::Create(material)] = h.state().actions.as_slice() else {
        panic!("{:?}", h.state().actions);
    };
    assert_eq!(
        material,
        &Material {
            name: "Ply".into(),
            texture: Some(Texture::new("ply.png", DVec2::new(0.5, 2.0))),
            ..Material::new("", [0.8, 0.8, 0.8, 1.0])
        }
    );
}

#[test]
fn editing_a_material_round_trips_unchanged() {
    let mut model = Model::new();
    let m = Material {
        name: "Ply".into(),
        texture: Some(Texture::new("ply.png", DVec2::new(1.5, 3.0))),
        ..Material::new("", [0.5, 0.5, 0.5, 1.0])
    };
    let id = model.add_material(m.clone(), &mut ModelEdit::new());
    let form = MaterialForm::edit(id, model.material(id).unwrap());
    let mut h = harness(model, Some(form));
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(h.state().actions, vec![MaterialAction::Edit(id, m)]);
}
