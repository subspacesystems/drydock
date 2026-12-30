// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut layout window: the kernel's cut plan as diagrams of each board and sheet, what to
//! buy, waste and the parts with no place; the saw kerf and edge trim, kept in the app's
//! settings (`docs/specs/m20-cutplan-ui.md`). Skeleton: the types are part of the spec.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use drydock_kernel::cutlist::Scope;
use drydock_kernel::cutplan::Settings;
use drydock_kernel::model::Model;
use drydock_kernel::units::LengthFormat;
use eframe::egui;
use glam::DVec2;

/// The widest a diagram is drawn, in points.
pub const DIAGRAM_WIDTH: f32 = 560.0;
/// The tallest a diagram is drawn, in points.
pub const DIAGRAM_HEIGHT: f32 = 400.0;

/// The allowances before the user sets any: a 1/8 in kerf, no trim.
pub fn default_settings() -> Settings {
    Settings {
        kerf: 0.003175,
        trim: 0.0,
    }
}

/// The settings in the file's text: `kerf METERS` and `trim METERS` lines.
pub fn parse_settings(text: &str) -> Settings {
    let _ = text;
    Settings::default()
}

/// The file's text for `settings`.
pub fn settings_text(settings: Settings) -> String {
    let _ = settings;
    String::new()
}

/// The settings in `file`; the defaults when it can't be read.
pub fn load_settings(file: &Path) -> Settings {
    let _ = file;
    Settings::default()
}

/// Write `settings` to `file`, creating its folder.
pub fn save_settings(file: &Path, settings: Settings) -> std::io::Result<()> {
    let _ = (file, settings);
    Ok(())
}

/// The file the allowances are kept in: `cut-layout` in `recent::config_dir`.
pub fn settings_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let _ = var;
    None
}

/// The text of the "Saw kerf" and "Edge trim" boxes for a length.
pub fn field_text(meters: f64, format: LengthFormat) -> String {
    let _ = (meters, format);
    String::new()
}

/// What the window shows, as text and rectangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutView {
    /// One per stock item with parts on it, in the plan's order.
    pub groups: Vec<GroupView>,
    /// One line per cut list row with no place.
    pub unplaced: Vec<String>,
}

/// One stock item's part of the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupView {
    /// The stock item's name.
    pub name: String,
    /// The lines of what to buy.
    pub buy: Vec<String>,
    /// `Waste: N%`.
    pub waste: String,
    /// The boards or sheets, in the plan's order.
    pub pieces: Vec<PieceView>,
}

/// One board or sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceView {
    pub title: String,
    /// The whole piece in meters (`cutplan::Piece::size`).
    pub size: DVec2,
    pub parts: Vec<PartView>,
}

/// One part on a piece.
#[derive(Clone, Debug, PartialEq)]
pub struct PartView {
    pub label: String,
    /// `cutplan::Placed::at`, meters.
    pub at: DVec2,
    /// `cutplan::Placed::size`, meters.
    pub size: DVec2,
}

/// The layout of the cut list of `scope` with lengths written in `format`.
pub fn layout_view(
    model: &Model,
    scope: &Scope,
    format: LengthFormat,
    settings: Settings,
) -> LayoutView {
    let _ = (model, scope, format, settings);
    LayoutView::default()
}

/// The last view built and what it was built from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutLayoutCache {
    view: Arc<LayoutView>,
    computed: u64,
}

impl CutLayoutCache {
    /// What `layout_view` returns for these arguments, built only when the model (its
    /// `cache_key`), `scope`, `format` or `settings` differ from the last call.
    pub fn get(
        &mut self,
        model: &Model,
        scope: &Scope,
        format: LengthFormat,
        settings: Settings,
    ) -> Arc<LayoutView> {
        let _ = (model, scope, format, settings);
        Arc::clone(&self.view)
    }

    /// How many times the view has been built.
    pub fn computed(&self) -> u64 {
        self.computed
    }
}

/// What the Cut layout window keeps between frames.
#[derive(Debug, Default)]
pub struct CutLayoutDialog {
    /// "Save as HTML..." was clicked; the app takes it and asks for the file.
    pub save_clicked: bool,
    /// The window is showing.
    pub open: bool,
    /// The allowances in use.
    pub settings: Settings,
    /// Where `settings` is kept.
    pub file: Option<PathBuf>,
    pub cache: CutLayoutCache,
}

impl CutLayoutDialog {
    /// A closed window with the allowances saved in `file`, else the defaults.
    pub fn new(file: Option<PathBuf>) -> CutLayoutDialog {
        CutLayoutDialog {
            file,
            ..CutLayoutDialog::default()
        }
    }
}

/// The window titled "Cut layout" while `dialog.open`: the two boxes and `view`. A box that
/// changes `dialog.settings` also saves them to `dialog.file`.
pub fn cut_layout_window(
    ctx: &egui::Context,
    dialog: &mut CutLayoutDialog,
    format: LengthFormat,
    view: &LayoutView,
) {
    let _ = (ctx, dialog, format, view);
}
