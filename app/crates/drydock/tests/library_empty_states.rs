// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m15-library-empty-states: empty Components and Materials lists point to the Library.
//! See docs/specs/m15-library-empty-states.md.
//! (The Browse action is compared by its Debug text so this file builds before the variant lands.)

use drydock::components_panel::{ComponentAction, ComponentsPanel, components_panel};
use drydock::materials_panel::{MaterialAction, MaterialsPanel, materials_panel};
use drydock_kernel::model::{DefinitionInfo, Material, Model, ModelEdit};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const COMPONENT_BUTTON: &str = "Get components from the Library";
const MATERIAL_BUTTON: &str = "Get materials from the Library";

fn with_component() -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    model.add_definition(
        DefinitionInfo {
            name: "door".to_string(),
            group: false,
        },
        &mut log,
    );
    model
}

fn with_material() -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    model.add_material(Material::new("Brick", [0.7, 0.3, 0.2, 1.0]), &mut log);
    model
}

struct CState {
    panel: ComponentsPanel,
    model: Model,
    actions: Vec<ComponentAction>,
}

fn components(model: Model, search: &str, tiles: bool) -> Harness<'static, CState> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(600.0, 800.0))
        .build_ui_state(
            |ui, state: &mut CState| {
                ui.allocate_ui(egui::vec2(200.0, 600.0), |ui| {
                    ui.set_max_width(200.0);
                    if let Some(a) = components_panel(ui, &mut state.panel, &state.model) {
                        state.actions.push(a);
                    }
                });
            },
            CState {
                panel: ComponentsPanel {
                    tiles,
                    search: search.to_string(),
                    ..ComponentsPanel::default()
                },
                model,
                actions: Vec::new(),
            },
        );
    h.run();
    h
}

struct MState {
    panel: MaterialsPanel,
    model: Model,
    actions: Vec<MaterialAction>,
}

fn materials(model: Model, search: &str) -> Harness<'static, MState> {
    let mut h = Harness::new_ui_state(
        |ui, state: &mut MState| {
            if let Some(a) = materials_panel(ui, &mut state.panel, &state.model, None) {
                state.actions.push(a);
            }
        },
        MState {
            panel: {
                let mut panel = MaterialsPanel::default();
                panel.search = search.to_string();
                panel
            },
            model,
            actions: Vec::new(),
        },
    );
    h.run();
    h
}

#[test]
fn empty_components_list_offers_the_library() {
    for tiles in [false, true] {
        let mut h = components(Model::new(), "", tiles);
        assert!(h.query_by_label("No components").is_some(), "tiles {tiles}");
        assert!(
            h.query_by_label("Find ready-made ones in the Library.")
                .is_some()
        );
        assert!(h.state().actions.is_empty());
        h.get_by_label(COMPONENT_BUTTON).click();
        h.run();
        assert_eq!(format!("{:?}", h.state().actions), "[BrowseLibrary]");
    }
}

#[test]
fn components_present_show_no_empty_state() {
    let h = components(with_component(), "", false);
    assert!(h.query_by_label("No components").is_none());
    assert!(h.query_by_label(COMPONENT_BUTTON).is_none());
}

#[test]
fn components_search_without_matches_has_no_button() {
    let h = components(with_component(), "zzz", false);
    assert!(h.query_by_label("No matches").is_some());
    assert!(h.query_by_label("No components").is_none());
    assert!(h.query_by_label(COMPONENT_BUTTON).is_none());
}

#[test]
fn empty_materials_list_offers_the_library() {
    let mut h = materials(Model::new(), "");
    assert!(h.query_by_label("No materials").is_some());
    assert!(
        h.query_by_label("Find ready-made ones in the Library.")
            .is_some()
    );
    assert!(h.state().actions.is_empty());
    h.get_by_label(MATERIAL_BUTTON).click();
    h.run();
    assert_eq!(format!("{:?}", h.state().actions), "[BrowseLibrary]");
}

#[test]
fn materials_present_show_no_empty_state() {
    let h = materials(with_material(), "");
    assert!(h.query_by_label("No materials").is_none());
    assert!(h.query_by_label(MATERIAL_BUTTON).is_none());
}

#[test]
fn materials_search_without_matches_has_no_button() {
    let h = materials(with_material(), "zzz");
    assert!(h.query_by_label("No matches").is_some());
    assert!(h.query_by_label("No materials").is_none());
    assert!(h.query_by_label(MATERIAL_BUTTON).is_none());
}
