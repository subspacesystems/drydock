// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m15-library-panel-buttons: the "Browse the Library..." button at the top of the Materials and
//! Components windows. See docs/specs/m15-library-panel-buttons.md.

use drydock::components_panel::{ComponentAction, ComponentsPanel, components_panel};
use drydock::materials_panel::{MaterialAction, MaterialsPanel, materials_panel};
use drydock_kernel::model::{DefinitionInfo, Material, Model, ModelEdit};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const LABEL: &str = "Browse the Library...";
const WIDTH: f32 = 240.0;

struct Mat {
    panel: MaterialsPanel,
    model: Model,
    actions: Vec<MaterialAction>,
}

fn materials(model: Model) -> Harness<'static, Mat> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(600.0, 800.0))
        .build_ui_state(
            |ui, s: &mut Mat| {
                ui.allocate_ui(egui::vec2(WIDTH, 600.0), |ui| {
                    ui.set_max_width(WIDTH);
                    if let Some(a) = materials_panel(ui, &mut s.panel, &s.model, None) {
                        s.actions.push(a);
                    }
                });
            },
            Mat {
                panel: MaterialsPanel::default(),
                model,
                actions: Vec::new(),
            },
        );
    h.run();
    h
}

struct Comp {
    panel: ComponentsPanel,
    model: Model,
    actions: Vec<ComponentAction>,
}

fn components(model: Model) -> Harness<'static, Comp> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(600.0, 800.0))
        .build_ui_state(
            |ui, s: &mut Comp| {
                ui.allocate_ui(egui::vec2(WIDTH, 600.0), |ui| {
                    ui.set_max_width(WIDTH);
                    if let Some(a) = components_panel(ui, &mut s.panel, &s.model) {
                        s.actions.push(a);
                    }
                });
            },
            Comp {
                panel: ComponentsPanel::default(),
                model,
                actions: Vec::new(),
            },
        );
    h.run();
    h
}

fn with_material() -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    model.add_material(Material::new("Brick", [0.7, 0.3, 0.2, 1.0]), &mut log);
    model
}

fn with_component() -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    model.add_definition(
        DefinitionInfo {
            name: "Part".to_string(),
            group: false,
        },
        &mut log,
    );
    model
}

#[test]
fn the_materials_button_sends_browse_library() {
    for model in [Model::new(), with_material()] {
        let mut h = materials(model);
        h.get_by_label(LABEL).click();
        h.run();
        assert_eq!(h.state().actions, vec![MaterialAction::BrowseLibrary]);
    }
}

#[test]
fn the_components_button_sends_browse_library() {
    for model in [Model::new(), with_component()] {
        let mut h = components(model);
        h.get_by_label(LABEL).click();
        h.run();
        assert_eq!(h.state().actions, vec![ComponentAction::BrowseLibrary]);
    }
}

#[test]
fn nothing_is_sent_until_it_is_clicked() {
    let h = materials(with_material());
    assert!(h.state().actions.is_empty());
    let h = components(with_component());
    assert!(h.state().actions.is_empty());
}

#[test]
fn the_materials_button_is_first_and_wide() {
    let h = materials(with_material());
    let button = h.get_by_label(LABEL).rect();
    assert!(button.width() >= WIDTH * 0.85, "narrow: {button:?}");
    for other in [
        "New...",
        "Edit...",
        "Purge Unused",
        "List",
        "Tiles",
        "Default",
    ] {
        let r = h.get_by_label(other).rect();
        assert!(
            button.bottom() <= r.top() + 0.5,
            "the button must sit above {other}: {button:?} vs {r:?}"
        );
    }
}

#[test]
fn the_components_button_is_first_and_wide() {
    let h = components(with_component());
    let button = h.get_by_label(LABEL).rect();
    assert!(button.width() >= WIDTH * 0.85, "narrow: {button:?}");
    for other in ["Import", "List", "Tiles", "Part"] {
        let r = h.get_by_label(other).rect();
        assert!(
            button.bottom() <= r.top() + 0.5,
            "the button must sit above {other}: {button:?} vs {r:?}"
        );
    }
}

#[test]
fn the_button_is_there_when_the_list_is_empty() {
    let h = components(Model::new());
    h.get_by_label("No components");
    h.get_by_label(LABEL);
}

#[test]
fn the_existing_controls_still_work() {
    let mut h = components(with_component());
    h.get_by_label("Import").click();
    h.run();
    assert_eq!(h.state().actions, vec![ComponentAction::Import]);
    let mut h = materials(with_material());
    h.get_by_label("Purge Unused").click();
    h.run();
    assert!(h.state().actions.is_empty(), "it still asks first");
}
