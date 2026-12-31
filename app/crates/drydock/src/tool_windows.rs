// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What the Cut List, Stock, Board, Panel, Print Setup and Library windows do with the
//! editor and the model (`docs/specs/m17-split-app-windows.md`).

use std::path::PathBuf;

use drydock_kernel::cutlist::Scope;
use drydock_kernel::model::Model;
use drydock_kernel::select::Entity;
use eframe::egui;

use crate::clearance_offset::selected_instances;
use crate::cutlist_ui::{self, CutListDialog, CutListEvent, CutListTable};
use crate::cutplan_ui::CutLayoutDialog;
use crate::editor::Editor;
use crate::library_panel::{
    BatchResult, Fetched, LibraryPanel, apply_batch, apply_fetched, batch_summary,
};
use crate::print_setup::{
    self, FitReport, PrintSettings, PrintSetupEvent, PrintSetupTexts, PrintSetupView,
};
use crate::stock_ui::{self, StockDialog, StockEvent};
use crate::viewstate::{Effect, ViewState};

/// The Cut List's scope (the selected root-level instances when `selection_only` and there
/// are some, else the whole model) and whether there is anything to select.
pub fn cut_list_scope(editor: Option<&Editor>, selection_only: bool) -> (Scope, bool) {
    let selected = editor
        .map(|editor| selected_instances(editor.selection()))
        .unwrap_or_default();
    let can_select = !selected.is_empty();
    if can_select && selection_only {
        (Scope::Instances(selected), can_select)
    } else {
        (Scope::Model, can_select)
    }
}

/// The cut list tables as the window shows them.
pub fn cut_list_table(
    model: &Model,
    editor: Option<&Editor>,
    selection_only: bool,
) -> CutListTable {
    let (scope, _) = cut_list_scope(editor, selection_only);
    cutlist_ui::cut_list_table(model, &scope, Model::length_format(model))
}

/// The Cut List window, when open. It closes when there is no model.
pub fn cut_list_window(
    ctx: &egui::Context,
    dialog: &mut CutListDialog,
    editor: Option<&Editor>,
    model: Option<&Model>,
) -> CutListEvent {
    if !dialog.open {
        return CutListEvent::None;
    }
    let Some(model) = model else {
        dialog.open = false;
        return CutListEvent::None;
    };
    let (scope, can_select) = cut_list_scope(editor, dialog.selection_only);
    let table = dialog.cache.get(model, &scope, Model::length_format(model));
    cutlist_ui::cut_list_window(ctx, dialog, can_select, &table)
}

/// What pressing `Cut layout...` does: opens the Cut Layout window, or raises it when it is
/// already open.
pub fn open_cut_layout(ctx: &egui::Context, dialog: &mut CutLayoutDialog) {
    let was_open = dialog.open;
    dialog.open = true;
    if was_open {
        if ctx.embed_viewports() {
            ctx.move_to_top(egui::LayerId::new(
                egui::Order::Middle,
                egui::Id::new("Cut Layout"),
            ));
        } else {
            ctx.send_viewport_cmd_to(
                crate::dialog::dialog_viewport_id("Cut Layout"),
                egui::ViewportCommand::Focus,
            );
        }
    }
}

/// Closes the Cut Layout window when the Cut List that owns it is closed.
pub fn cut_layout_follows_cut_list(cut_list: &CutListDialog, cut_layout: &mut CutLayoutDialog) {
    if !cut_list.open {
        cut_layout.open = false;
    }
}

/// The Cut layout window, when open, for the Cut List's scope (`selection_only`). It closes
/// when there is no model.
pub fn cut_layout_window(
    ctx: &egui::Context,
    dialog: &mut CutLayoutDialog,
    selection_only: bool,
    editor: Option<&Editor>,
    model: Option<&Model>,
) {
    if !dialog.open {
        return;
    }
    let Some(model) = model else {
        dialog.open = false;
        return;
    };
    let (scope, _) = cut_list_scope(editor, selection_only);
    let format = model.length_format();
    let view = dialog.cache.get(model, &scope, format, dialog.settings);
    crate::cutplan_ui::cut_layout_window(ctx, dialog, format, &view);
}

/// What a frame of the Stock window asks of the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StockWindowResult {
    /// The model changed.
    pub changed: bool,
    /// "Browse the Library..." was clicked.
    pub browse_library: bool,
}

/// The Stock window, when open, with its event applied through the editor. It closes when
/// there is no model. What the frame asks of the app.
pub fn stock_window(
    ctx: &egui::Context,
    dialog: &mut StockDialog,
    editor: Option<&mut Editor>,
    model: Option<&mut Model>,
) -> StockWindowResult {
    if !dialog.open {
        return StockWindowResult::default();
    }
    let Some(model) = model else {
        dialog.open = false;
        return StockWindowResult::default();
    };
    let event = stock_ui::stock_window(ctx, dialog, model);
    if event == StockEvent::None {
        return StockWindowResult::default();
    }
    if event == StockEvent::BrowseLibrary {
        // It adds no undo step and leaves the model alone, with or without an editor.
        return StockWindowResult {
            changed: false,
            browse_library: true,
        };
    }
    let mut changed = false;
    if let Some(editor) = editor {
        match event {
            StockEvent::Add(item) => {
                if let Some(id) = editor.add_stock_item(model, item) {
                    dialog.selected = Some(id);
                    changed = true;
                }
            }
            StockEvent::Set(id, item) => {
                changed = editor.set_stock_item(model, id, item);
            }
            StockEvent::Remove(id) => {
                changed = editor.remove_stock_item(model, id);
            }
            StockEvent::BrowseLibrary | StockEvent::None => {}
        }
    }
    StockWindowResult {
        changed,
        browse_library: false,
    }
}

/// The Board tool's options window; nothing unless that tool is active.
pub fn board_options_window(
    ctx: &egui::Context,
    editor: Option<&mut Editor>,
    model: Option<&Model>,
) {
    let Some(editor) = editor else {
        return;
    };
    if editor.tool() != crate::input::Tool::Board {
        return;
    }
    let Some(model) = model else {
        return;
    };
    let mut picked = editor.board_stock(model);
    let mut orientation = editor.board_orientation();
    let mut changed = false;
    let mut orientation_changed = false;
    egui::Window::new("Board")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
        .show(ctx, |ui| {
            changed = crate::board_tool::board_options_ui(ui, &mut picked, model);
            orientation_changed = crate::board_tool::board_orientation_ui(ui, &mut orientation);
        });
    if changed {
        editor.set_board_stock(picked);
    }
    if orientation_changed {
        editor.set_board_orientation(orientation);
    }
}

/// The Panel tool's options window; nothing unless that tool is active.
pub fn panel_options_window(
    ctx: &egui::Context,
    editor: Option<&mut Editor>,
    model: Option<&Model>,
) {
    let Some(editor) = editor else {
        return;
    };
    if editor.tool() != crate::input::Tool::Panel {
        return;
    }
    let Some(model) = model else {
        return;
    };
    let mut picked = editor.panel_stock(model);
    let mut changed = false;
    egui::Window::new("Panel")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
        .show(ctx, |ui| {
            changed = crate::panel_tool::panel_options_ui(ui, &mut picked, model);
        });
    if changed {
        editor.set_panel_stock(picked);
    }
}

/// Put the Library's fetched items and finished batch into the model, leaving the status
/// line and error in `library`. True when the model changed.
pub fn apply_library_replies(
    library: &mut LibraryPanel,
    editor: &mut Editor,
    model: &mut Model,
    fetched: Vec<Fetched>,
    batch: Option<BatchResult>,
) -> bool {
    let mut changed = false;
    if !fetched.is_empty() {
        for item in fetched {
            match apply_fetched(editor, model, item) {
                Ok(message) => {
                    library.status = Some(message);
                    changed = true;
                }
                Err(message) => library.set_error(&message),
            }
        }
    }
    if let Some(result) = batch {
        let before = editor.undo_stack().undo_count();
        let report = apply_batch(editor, model, result);
        library.status = Some(batch_summary(&report));
        if !report.failed.is_empty() {
            let message = report
                .failed
                .iter()
                .map(|(title, reason)| format!("{title}: {reason}"))
                .collect::<Vec<_>>()
                .join("\n");
            library.set_error(&message);
        }
        if report.added > 0 || editor.undo_stack().undo_count() > before {
            changed = true;
        }
    }
    changed
}

/// What the app has to do after a Print Setup event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrintEffects {
    /// Redraw the viewport.
    pub dirty: bool,
    /// Upload the scene again.
    pub reupload: bool,
    /// The model changed.
    pub refresh: bool,
}

/// The Print Setup window's state: whether it shows, the kept settings and the last
/// fits-the-bed result.
pub struct PrintSetup {
    pub open: bool,
    pub settings: PrintSettings,
    /// Where `settings` is kept.
    pub file: Option<PathBuf>,
    pub texts: PrintSetupTexts,
    /// The result, with the selection and undo state it was made for.
    report: Option<(FitReport, Vec<Entity>, u64)>,
}

impl PrintSetup {
    /// A closed window over `settings`, its boxes filled from them.
    pub fn new(settings: PrintSettings, file: Option<PathBuf>) -> PrintSetup {
        PrintSetup {
            open: false,
            texts: PrintSetupTexts::for_view(&settings.bed, settings.overhang_degrees),
            settings,
            file,
            report: None,
        }
    }

    /// The last result, while the selection and undo state are those it was made for.
    pub fn report(&self, editor: Option<&Editor>) -> Option<&FitReport> {
        let (report, selection, undo_state) = self.report.as_ref()?;
        let current = editor.map_or(&[][..], |editor| editor.selection());
        let state = editor.map_or(0, |editor| editor.undo_stack().state());
        (current == selection.as_slice() && state == *undo_state).then_some(report)
    }

    /// Drop a result that no longer applies.
    pub fn sync_report(&mut self, editor: Option<&Editor>) {
        if self.report(editor).is_none() {
            self.report = None;
        }
    }

    pub fn clear_report(&mut self) {
        self.report = None;
    }

    /// The window, when open.
    pub fn window(
        &mut self,
        ctx: &egui::Context,
        view: &ViewState,
        editor: Option<&Editor>,
    ) -> PrintSetupEvent {
        if !self.open {
            return PrintSetupEvent::None;
        }
        self.sync_report(editor);
        let mut texts = std::mem::take(&mut self.texts);
        let mut open = self.open;
        let event;
        {
            let setup_view = PrintSetupView {
                bed: view.bed,
                show_bed: view.bed_visible,
                overhang_degrees: view.overhang_degrees,
                can_drop: editor.is_some_and(|editor| {
                    editor
                        .selection()
                        .iter()
                        .any(|entity| matches!(entity, Entity::Instance(_)))
                }),
                report: self.report(editor),
            };
            event = print_setup::print_setup_window(ctx, &mut open, &mut texts, &setup_view);
        }
        self.texts = texts;
        self.open = open;
        event
    }

    /// Carry out what the user did in the window.
    pub fn apply(
        &mut self,
        event: PrintSetupEvent,
        view: &mut ViewState,
        editor: Option<&mut Editor>,
        model: Option<&mut Model>,
    ) -> PrintEffects {
        let mut effects = PrintEffects::default();
        match event {
            PrintSetupEvent::None => {}
            PrintSetupEvent::SetBed(bed) => {
                view.bed = bed;
                self.settings.bed = bed;
                self.texts = PrintSetupTexts::for_view(&view.bed, view.overhang_degrees);
                self.save_print_settings();
                self.report = None;
                effects.dirty = true;
            }
            PrintSetupEvent::ShowBed(on) => {
                view.bed_visible = on;
                self.settings.show_bed = on;
                self.save_print_settings();
                effects.dirty = true;
            }
            PrintSetupEvent::SetOverhang(degrees) => {
                let effect = view.set_overhang_degrees(degrees);
                self.settings.overhang_degrees = view.overhang_degrees;
                self.save_print_settings();
                if effect == Effect::ReuploadScene {
                    effects.reupload = true;
                    effects.dirty = true;
                }
            }
            PrintSetupEvent::CheckFit => {
                if let Some(report) = self.run_print_fit(view, editor.as_deref(), model.as_deref())
                {
                    let selection = editor
                        .as_ref()
                        .map(|editor| editor.selection().to_vec())
                        .unwrap_or_default();
                    let undo_state = editor
                        .as_ref()
                        .map_or(0, |editor| editor.undo_stack().state());
                    self.report = Some((report, selection, undo_state));
                }
            }
            PrintSetupEvent::DropToBed => {
                let changed = match (editor, model) {
                    (Some(editor), Some(model)) => editor.drop_to_bed(model),
                    _ => false,
                };
                if changed {
                    effects.refresh = true;
                }
                self.report = None;
            }
        }
        effects
    }

    fn save_print_settings(&self) {
        if let Some(file) = &self.file {
            let _ = self.settings.save(file);
        }
    }

    fn run_print_fit(
        &self,
        view: &ViewState,
        editor: Option<&Editor>,
        model: Option<&Model>,
    ) -> Option<FitReport> {
        let editor = editor?;
        let model = model?;
        let instances: Option<Vec<_>> = if editor.path().is_root() {
            let ids: Vec<_> = editor
                .selection()
                .iter()
                .filter_map(|entity| match *entity {
                    Entity::Instance(id) => Some(id),
                    _ => None,
                })
                .collect();
            (!ids.is_empty()).then_some(ids)
        } else {
            None
        };
        Some(print_setup::fit_report(
            model,
            instances.as_deref(),
            &view.bed,
        ))
    }
}
