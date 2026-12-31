// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The logic behind the tool windows (`docs/specs/m17-split-app-windows.md`), driven with
//! egui_kittest.

mod cutlist_ui_common;

use cutlist_ui_common::{board, place_root};
use drydock::cutlist_ui::{CutListDialog, CutListEvent};
use drydock::editor::Editor;
use drydock::input::Tool;
use drydock::library_panel::{BatchResult, Fetched, LibraryPanel};
use drydock::library_source::DefaultMaterial;
use drydock::look;
use drydock::print_setup::{Bed, PrintSettings, PrintSetupEvent, PrintSetupTexts};
use drydock::stock_ui::{StockDialog, StockForm};
use drydock::tool_windows::*;
use drydock::viewstate::ViewState;
use drydock_kernel::cutlist::Scope;
use drydock_kernel::meta::Source;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::units::Unit;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use glam::{DMat4, DVec3};

/// Two boxes placed in the root, named `Side` and `Top`.
fn two_parts() -> (Model, InstanceId, InstanceId) {
    let mut model = Model::new();
    let (side, _) = board(&mut model, "Side", DVec3::new(0.3, 0.1, 0.02));
    let (top, _) = board(&mut model, "Top", DVec3::new(0.5, 0.2, 0.02));
    let a = place_root(&mut model, side, DMat4::IDENTITY);
    let b = place_root(
        &mut model,
        top,
        DMat4::from_translation(DVec3::new(0.0, 1.0, 0.5)),
    );
    (model, a, b)
}

fn selecting(entities: Vec<Entity>) -> Editor {
    let mut editor = Editor::new();
    editor.select(entities);
    editor
}

fn harness<S: 'static>(
    state: S,
    ui: impl FnMut(&egui::Context, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut ui = ui;
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(move |root, s: &mut S| ui(&root.ctx().clone(), s), state);
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

// -- cut list -------------------------------------------------------------------------------

#[test]
fn the_scope_is_the_selection_only_when_asked_and_there_is_one() {
    let (_, a, _) = two_parts();
    assert_eq!(cut_list_scope(None, true), (Scope::Model, false));
    let none = selecting(vec![]);
    assert_eq!(cut_list_scope(Some(&none), true), (Scope::Model, false));
    let one = selecting(vec![Entity::Instance(a)]);
    assert_eq!(cut_list_scope(Some(&one), false), (Scope::Model, true));
    assert_eq!(
        cut_list_scope(Some(&one), true),
        (Scope::Instances(vec![a]), true)
    );
}

#[test]
fn the_table_follows_the_scope() {
    let (model, a, _) = two_parts();
    let editor = selecting(vec![Entity::Instance(a)]);
    assert_eq!(cut_list_table(&model, Some(&editor), false).parts.len(), 2);
    assert_eq!(cut_list_table(&model, Some(&editor), true).parts.len(), 1);
}

struct CutState {
    dialog: CutListDialog,
    model: Option<Model>,
    events: Vec<CutListEvent>,
}

fn cut_harness(model: Option<Model>, open: bool) -> Harness<'static, CutState> {
    let state = CutState {
        dialog: CutListDialog {
            open,
            selection_only: false,
            ..CutListDialog::default()
        },
        model,
        events: vec![],
    };
    harness(state, |ctx, s| {
        let event = cut_list_window(ctx, &mut s.dialog, None, s.model.as_ref());
        if event != CutListEvent::None {
            s.events.push(event);
        }
    })
}

#[test]
fn the_cut_list_window_asks_for_a_csv_file() {
    let mut h = cut_harness(Some(two_parts().0), true);
    h.get_by_label("Save as CSV...").click();
    h.run();
    assert_eq!(h.state().events, vec![CutListEvent::SaveCsv]);
}

#[test]
fn the_cut_list_window_stays_shut_and_closes_without_a_model() {
    let h = cut_harness(Some(two_parts().0), false);
    assert!(h.query_by_label("Save as CSV...").is_none());
    let h = cut_harness(None, true);
    assert!(!h.state().dialog.open);
}

// -- stock ----------------------------------------------------------------------------------

struct StockState {
    dialog: StockDialog,
    editor: Editor,
    model: Option<Model>,
    changes: u32,
    browses: u32,
}

fn stock_harness(model: Option<Model>) -> Harness<'static, StockState> {
    let state = StockState {
        dialog: StockDialog {
            open: true,
            ..StockDialog::default()
        },
        editor: Editor::new(),
        model,
        changes: 0,
        browses: 0,
    };
    harness(state, |ctx, s| {
        let result = stock_window(ctx, &mut s.dialog, Some(&mut s.editor), s.model.as_mut());
        s.changes += u32::from(result.changed);
        s.browses += u32::from(result.browse_library);
    })
}

#[test]
fn adding_in_the_stock_window_changes_the_model_and_selects_the_item() {
    let mut h = stock_harness(Some(Model::new()));
    let mut form = StockForm::new_board(Unit::Millimeter);
    form.name = "Oak".to_owned();
    h.state_mut().dialog.form = Some(form);
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(h.state().changes, 1);
    assert_eq!(
        h.state().editor.undo_stack().undo_label(),
        Some("Add Stock")
    );
    let model = h.state().model.as_ref().unwrap();
    let id = h.state().dialog.selected.expect("selected");
    assert_eq!(model.stock_item(id).unwrap().name, "Oak");
}

#[test]
fn removing_in_the_stock_window_changes_the_model() {
    let mut model = Model::new();
    let id = model
        .add_stock_item(StockItem::board("Oak", 0.019, 0.089), &mut ModelEdit::new())
        .unwrap();
    let mut h = stock_harness(Some(model));
    h.state_mut().dialog.selected = Some(id);
    h.run();
    h.get_by_label("Remove").click();
    h.run();
    assert_eq!(h.state().changes, 1);
    assert!(h.state().model.as_ref().unwrap().stock_item(id).is_none());
}

#[test]
fn the_stock_window_closes_without_a_model() {
    let h = stock_harness(None);
    assert!(!h.state().dialog.open);
    assert_eq!(h.state().changes, 0);
}

#[test]
fn browsing_the_library_from_the_stock_window_changes_nothing() {
    let mut h = stock_harness(Some(Model::new()));
    h.run();
    assert_eq!(h.state().browses, 0);
    h.get_by_label("Browse the Library...").click();
    h.run();
    assert_eq!(h.state().browses, 1);
    assert_eq!(h.state().changes, 0);
    assert!(h.state().editor.undo_stack().undo_label().is_none());
    assert!(h.state().dialog.open, "the Stock window stays open");
}

// -- board and panel options ----------------------------------------------------------------

struct ToolState {
    editor: Editor,
    model: Model,
}

fn tool_harness(tool: Tool, model: Model) -> Harness<'static, ToolState> {
    let mut editor = Editor::new();
    editor.set_tool(tool);
    harness(ToolState { editor, model }, |ctx, s| {
        board_options_window(ctx, Some(&mut s.editor), Some(&s.model));
        panel_options_window(ctx, Some(&mut s.editor), Some(&s.model));
    })
}

#[test]
fn only_the_active_tool_has_an_options_window() {
    let h = tool_harness(Tool::Select, Model::new());
    assert!(h.query_by_label("Board").is_none());
    assert!(h.query_by_label("Panel").is_none());
    let h = tool_harness(Tool::Board, Model::new());
    assert!(h.query_by_label("Board").is_some());
    assert!(h.query_by_label("Panel").is_none());
    let h = tool_harness(Tool::Panel, Model::new());
    assert!(h.query_by_label("Panel").is_some());
    assert!(h.query_by_label("Board").is_none());
}

#[test]
fn a_pick_in_the_board_window_reaches_the_editor() {
    let mut model = Model::new();
    let mut add = |name: &str| {
        model
            .add_stock_item(StockItem::board(name, 0.019, 0.089), &mut ModelEdit::new())
            .unwrap()
    };
    let _ = add("2x4");
    let other = add("1x6");
    let mut h = tool_harness(Tool::Board, model);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Stock:")
        .click();
    h.run();
    h.get_by_label("1x6").click();
    h.run();
    let state = h.state();
    assert_eq!(state.editor.board_stock(&state.model), Some(other));
}

// -- library replies ------------------------------------------------------------------------

fn stock_reply(name: &str) -> Fetched {
    let mut item = StockItem::board(name, 0.019, 0.089);
    item.source = Some(Source {
        library: "test".to_owned(),
        item: name.to_owned(),
        version: "1".to_owned(),
    });
    Fetched::Stock {
        item,
        material: DefaultMaterial::None,
    }
}

#[test]
fn no_replies_change_nothing() {
    let mut library = LibraryPanel::new(None);
    let (mut editor, mut model) = (Editor::new(), Model::new());
    assert!(!apply_library_replies(
        &mut library,
        &mut editor,
        &mut model,
        vec![],
        None
    ));
    assert_eq!(library.status, None);
}

#[test]
fn a_fetched_item_goes_in_and_says_so() {
    let mut library = LibraryPanel::new(None);
    let (mut editor, mut model) = (Editor::new(), Model::new());
    assert!(apply_library_replies(
        &mut library,
        &mut editor,
        &mut model,
        vec![stock_reply("Oak")],
        None
    ));
    assert_eq!(
        library.status.as_deref(),
        Some("Added Oak to the model's stock")
    );
    assert_eq!(model.stock_items().count(), 1);
}

#[test]
fn a_refused_item_is_shown_as_an_error() {
    let mut library = LibraryPanel::new(None);
    let (mut editor, mut model) = (Editor::new(), Model::new());
    assert!(!apply_library_replies(
        &mut library,
        &mut editor,
        &mut model,
        vec![stock_reply("")],
        None
    ));
    assert!(library.error().is_some());
}

#[test]
fn a_batch_reports_what_was_added_and_what_failed() {
    let mut library = LibraryPanel::new(None);
    let (mut editor, mut model) = (Editor::new(), Model::new());
    let batch = BatchResult {
        items: vec![stock_reply("Oak")],
        failed: vec![("Hollow".to_owned(), "not found".to_owned())],
        cancelled: false,
    };
    assert!(apply_library_replies(
        &mut library,
        &mut editor,
        &mut model,
        vec![],
        Some(batch)
    ));
    assert_eq!(
        library.status.as_deref(),
        Some("Added 1 item, 1 failed (Hollow)")
    );
    assert_eq!(library.error(), Some("Hollow: not found"));
}

#[test]
fn a_batch_that_adds_nothing_changes_nothing() {
    let mut library = LibraryPanel::new(None);
    let (mut editor, mut model) = (Editor::new(), Model::new());
    assert!(!apply_library_replies(
        &mut library,
        &mut editor,
        &mut model,
        vec![],
        Some(BatchResult::default())
    ));
    assert_eq!(library.status.as_deref(), Some("Added nothing"));
}

// -- print setup ----------------------------------------------------------------------------

fn bed(x: f64) -> Bed {
    Bed {
        x_mm: x,
        y_mm: 200.0,
        z_mm: None,
    }
}

#[test]
fn a_new_print_setup_is_shut_with_its_boxes_filled() {
    let settings = PrintSettings {
        bed: bed(150.0),
        ..PrintSettings::default()
    };
    let setup = PrintSetup::new(settings, None);
    assert!(!setup.open);
    assert_eq!(
        setup.texts,
        PrintSetupTexts::for_view(&settings.bed, settings.overhang_degrees)
    );
    assert!(setup.report(None).is_none());
}

#[test]
fn bed_changes_are_applied_and_kept() {
    let dir = std::env::temp_dir().join(format!("drydock-tool-windows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("print-setup");
    let mut setup = PrintSetup::new(PrintSettings::default(), Some(file.clone()));
    let mut view = ViewState::new();

    let effects = setup.apply(PrintSetupEvent::SetBed(bed(150.0)), &mut view, None, None);
    assert_eq!(
        effects,
        PrintEffects {
            dirty: true,
            ..PrintEffects::default()
        }
    );
    assert_eq!(view.bed, bed(150.0));
    assert_eq!(setup.texts.x, "150");
    assert_eq!(PrintSettings::load(&file).bed, bed(150.0));

    let effects = setup.apply(PrintSetupEvent::ShowBed(true), &mut view, None, None);
    assert!(effects.dirty && view.bed_visible);
    assert!(PrintSettings::load(&file).show_bed);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_overhang_angle_uploads_again_only_while_overhangs_show() {
    let mut setup = PrintSetup::new(PrintSettings::default(), None);
    let mut view = ViewState::new();
    view.overhangs = false;
    let effects = setup.apply(PrintSetupEvent::SetOverhang(30.0), &mut view, None, None);
    assert_eq!(effects, PrintEffects::default());
    assert_eq!(setup.settings.overhang_degrees, 30.0);
    view.overhangs = true;
    let effects = setup.apply(PrintSetupEvent::SetOverhang(50.0), &mut view, None, None);
    assert!(effects.reupload && effects.dirty && !effects.refresh);
}

#[test]
fn a_fit_result_lasts_until_the_selection_changes() {
    let (mut model, a, _) = two_parts();
    let mut editor = selecting(vec![Entity::Instance(a)]);
    let mut setup = PrintSetup::new(PrintSettings::default(), None);
    let mut view = ViewState::new();
    setup.apply(
        PrintSetupEvent::CheckFit,
        &mut view,
        Some(&mut editor),
        Some(&mut model),
    );
    assert!(setup.report(Some(&editor)).is_some());
    editor.select(vec![]);
    assert!(setup.report(Some(&editor)).is_none());
    setup.sync_report(Some(&editor));
    editor.select(vec![Entity::Instance(a)]);
    assert!(setup.report(Some(&editor)).is_none(), "sync dropped it");
}

#[test]
fn drop_to_bed_changes_the_model_and_drops_the_result() {
    let (mut model, _, b) = two_parts();
    let mut editor = selecting(vec![Entity::Instance(b)]);
    let mut setup = PrintSetup::new(PrintSettings::default(), None);
    let mut view = ViewState::new();
    setup.apply(
        PrintSetupEvent::CheckFit,
        &mut view,
        Some(&mut editor),
        Some(&mut model),
    );
    let effects = setup.apply(
        PrintSetupEvent::DropToBed,
        &mut view,
        Some(&mut editor),
        Some(&mut model),
    );
    assert_eq!(
        effects,
        PrintEffects {
            refresh: true,
            ..PrintEffects::default()
        }
    );
    assert!(setup.report(Some(&editor)).is_none());
}

#[test]
fn the_print_setup_window_shows_only_when_open() {
    let setup = PrintSetup::new(PrintSettings::default(), None);
    let mut h = harness((setup, ViewState::new()), |ctx, (setup, view)| {
        let _ = setup.window(ctx, view, None);
    });
    assert!(h.query_by_label("Check fit").is_none());
    h.state_mut().0.open = true;
    h.run();
    assert!(h.query_by_label("Check fit").is_some());
}
