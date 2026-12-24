// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What the Cut List, Stock, Board, Panel, Print Setup and Library windows do with the
//! editor and the model (`docs/specs/m17-split-app-windows.md`).

#![allow(unused_variables, dead_code)]

use std::path::PathBuf;

use drydock_kernel::cutlist::Scope;
use drydock_kernel::model::Model;
use drydock_kernel::select::Entity;
use eframe::egui;

use crate::cutlist_ui::{CutListDialog, CutListEvent, CutListTable};
use crate::editor::Editor;
use crate::library_panel::{BatchResult, Fetched, LibraryPanel};
use crate::print_setup::{FitReport, PrintSettings, PrintSetupEvent, PrintSetupTexts};
use crate::stock_ui::StockDialog;
use crate::viewstate::ViewState;

/// The Cut List's scope (the selected root-level instances when `selection_only` and there
/// are some, else the whole model) and whether there is anything to select.
pub fn cut_list_scope(editor: Option<&Editor>, selection_only: bool) -> (Scope, bool) {
    unimplemented!()
}

/// The cut list tables as the window shows them.
pub fn cut_list_table(
    model: &Model,
    editor: Option<&Editor>,
    selection_only: bool,
) -> CutListTable {
    unimplemented!()
}

/// The Cut List window, when open. It closes when there is no model.
pub fn cut_list_window(
    ctx: &egui::Context,
    dialog: &mut CutListDialog,
    editor: Option<&Editor>,
    model: Option<&Model>,
) -> CutListEvent {
    unimplemented!()
}

/// The Stock window, when open, with its event applied through the editor. It closes when
/// there is no model. True when the model changed.
pub fn stock_window(
    ctx: &egui::Context,
    dialog: &mut StockDialog,
    editor: Option<&mut Editor>,
    model: Option<&mut Model>,
) -> bool {
    unimplemented!()
}

/// The Board tool's options window; nothing unless that tool is active.
pub fn board_options_window(
    ctx: &egui::Context,
    editor: Option<&mut Editor>,
    model: Option<&Model>,
) {
    unimplemented!()
}

/// The Panel tool's options window; nothing unless that tool is active.
pub fn panel_options_window(
    ctx: &egui::Context,
    editor: Option<&mut Editor>,
    model: Option<&Model>,
) {
    unimplemented!()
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
    unimplemented!()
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
        unimplemented!()
    }

    /// The last result, while the selection and undo state are those it was made for.
    pub fn report(&self, editor: Option<&Editor>) -> Option<&FitReport> {
        unimplemented!()
    }

    /// Drop a result that no longer applies.
    pub fn sync_report(&mut self, editor: Option<&Editor>) {
        unimplemented!()
    }

    pub fn clear_report(&mut self) {
        unimplemented!()
    }

    /// The window, when open.
    pub fn window(
        &mut self,
        ctx: &egui::Context,
        view: &ViewState,
        editor: Option<&Editor>,
    ) -> PrintSetupEvent {
        unimplemented!()
    }

    /// Carry out what the user did in the window.
    pub fn apply(
        &mut self,
        event: PrintSetupEvent,
        view: &mut ViewState,
        editor: Option<&mut Editor>,
        model: Option<&mut Model>,
    ) -> PrintEffects {
        unimplemented!()
    }
}
