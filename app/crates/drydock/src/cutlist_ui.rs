// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut List window: the parts table and the materials list in the model's units, the
//! "Selection only" box and "Save as CSV..." (`docs/specs/m14-cutlist-ui.md`).

use drydock_kernel::cutlist::Scope;
use drydock_kernel::model::Model;
use drydock_kernel::units::LengthFormat;
use eframe::egui;

/// What the window keeps between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutListDialog {
    /// The window is showing.
    pub open: bool,
    /// The "Selection only" box is ticked.
    pub selection_only: bool,
}

/// One line of the materials list as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialsRow {
    /// Material, Thickness, Amount, Unit.
    pub cells: [String; 4],
    /// An oversize-parts warning row (drawn as a warning).
    pub warning: bool,
}

/// The window's two tables as text, ready to show or write.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CutListTable {
    /// Qty, Name, Length, Width, Thickness, Material; the three sizes carry the unit, such
    /// as `Length (in)`.
    pub parts_header: Vec<String>,
    /// One `Vec` of six cells per cut list row.
    pub parts: Vec<Vec<String>>,
    /// Material, Thickness, Amount, Unit; Thickness carries the unit like the parts header.
    pub materials_header: Vec<String>,
    pub materials: Vec<MaterialsRow>,
}

/// What the user did in the window this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CutListEvent {
    None,
    /// "Save as CSV..." was pressed.
    SaveCsv,
}

/// The two tables for `scope`, with lengths in `format` (see the spec for the layout).
pub fn cut_list_table(model: &Model, scope: &Scope, format: LengthFormat) -> CutListTable {
    let _ = (model, scope, format);
    unimplemented!()
}

/// The tables as CSV text (RFC 4180; see the spec).
pub fn to_csv(table: &CutListTable) -> String {
    let _ = table;
    unimplemented!()
}

/// The window's contents: the "Selection only" box (disabled unless `can_select`), "Save as
/// CSV...", the parts table and the materials list.
pub fn cut_list_ui(
    ui: &mut egui::Ui,
    selection_only: &mut bool,
    can_select: bool,
    table: &CutListTable,
) -> CutListEvent {
    let _ = (ui, selection_only, can_select, table);
    unimplemented!()
}

/// [`cut_list_ui`] in a dialog window titled "Cut List" while `dialog.open`.
pub fn cut_list_window(
    ctx: &egui::Context,
    dialog: &mut CutListDialog,
    can_select: bool,
    table: &CutListTable,
) -> CutListEvent {
    let _ = (ctx, dialog, can_select, table);
    unimplemented!()
}
