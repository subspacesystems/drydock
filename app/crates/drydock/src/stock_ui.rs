// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Stock window: the model's stock items in a table, with add, edit and remove
//! (`docs/specs/m14-stock-ui.md`). Kept apart from `App` so tests can drive it with
//! `egui_kittest`; the window returns what the user asked for and the app applies it
//! through the editor.

use drydock_kernel::meta::Source;
use drydock_kernel::model::{MaterialId, Model};
use drydock_kernel::stock_items::{Grain, StockId, StockItem};
use eframe::egui;

/// What the window keeps between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StockDialog {
    /// The window is showing.
    pub open: bool,
    /// The row selected in the table.
    pub selected: Option<StockId>,
    /// The Add / Edit form, while it is open.
    pub form: Option<StockForm>,
}

/// The data of the Add / Edit form. Sizes are in meters; the form shows them in the model's
/// input unit.
#[derive(Clone, Debug, PartialEq)]
pub struct StockForm {
    /// The item being edited; `None` when adding.
    pub editing: Option<StockId>,
    pub name: String,
    pub nominal: String,
    /// A sheet item (false: a board item). Fixed once the form is open.
    pub sheet: bool,
    pub thickness: f64,
    /// A board's width.
    pub width: f64,
    /// A sheet's length (its width is `width`).
    pub length: f64,
    /// A board's standard lengths, in the order given; empty means any length.
    pub lengths: Vec<f64>,
    pub grain: Grain,
    pub material: Option<MaterialId>,
    /// Kept from the item being edited, so an edit doesn't drop where it came from.
    pub source: Option<Source>,
}

impl StockForm {
    /// A new board item: no name, thickness 0.019 m, width 0.089 m, no lengths, grain along
    /// the length, no material.
    pub fn new_board() -> StockForm {
        StockForm {
            editing: None,
            name: String::new(),
            nominal: String::new(),
            sheet: false,
            thickness: 0.019,
            width: 0.089,
            length: drydock_kernel::model::DEFAULT_SHEET_SIZE.y,
            lengths: Vec::new(),
            grain: Grain::Length,
            material: None,
            source: None,
        }
    }

    /// A new sheet item: no name, thickness 0.019 m, the default sheet size
    /// (`DEFAULT_SHEET_SIZE`, width x and length y), grain along the length, no material.
    pub fn new_sheet() -> StockForm {
        StockForm {
            sheet: true,
            width: drydock_kernel::model::DEFAULT_SHEET_SIZE.x,
            ..StockForm::new_board()
        }
    }

    /// The form for editing `item`: every field from it (a sheet's `width` and `length`, a
    /// board's `width` and `lengths`; the unused ones stay at the `new_board` defaults).
    pub fn edit(id: StockId, item: &StockItem) -> StockForm {
        let _ = (id, item);
        unimplemented!("m14-stock-ui")
    }

    /// Why the form can't be saved, in words for the user, or `None`: "Enter a name.",
    /// "Thickness must be more than zero.", "Width must be more than zero.", "Length must be
    /// more than zero." (a sheet's length), "Each length must be more than zero.", "A board
    /// can list at most 64 lengths." (`MAX_STOCK_LENGTHS`). Checked in that order; the
    /// sizes also fail when not finite. Exactly when this is `None`, `item` is `Some`.
    pub fn problem(&self) -> Option<&'static str> {
        unimplemented!("m14-stock-ui")
    }

    /// The item the form describes, or `None` when `problem` says why not. The name is
    /// trimmed; the nominal is kept as typed; a sheet gets `StockKind::Sheet { length, width }`
    /// and a board `StockKind::Board { width, lengths }`.
    pub fn item(&self) -> Option<StockItem> {
        unimplemented!("m14-stock-ui")
    }
}

/// One row of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockRow {
    pub id: StockId,
    /// Name, Type, Thickness, Width, Length, Grain, Material, Parts.
    pub cells: Vec<String>,
}

/// The table as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StockTable {
    /// Name, Type, Thickness (u), Width (u), Length (u), Grain, Material, Parts; the three
    /// sizes carry the unit like the cut list's (`Thickness (in)`; `Thickness` for
    /// architectural lengths).
    pub header: Vec<String>,
    pub rows: Vec<StockRow>,
}

/// What the user asked for in the window this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum StockEvent {
    None,
    /// OK on a new item.
    Add(StockItem),
    /// OK on an edited item.
    Set(StockId, StockItem),
    /// Remove on the selected item.
    Remove(StockId),
}

/// The table for the model's stock items, ascending id, lengths in the model's length format
/// (units stripped from the cells like `cutlist_ui::cut_list_table`; make its `size_cell` and
/// `header_suffix` `pub(crate)` to share them). Cells: the name; `Board` or `Sheet`; the
/// thickness; the width; the length (a sheet's length; a board's listed lengths in the order
/// given, joined with `, `, or `Any` when it lists none); the grain (`Length`, `Width`,
/// `None`); the material's name (empty for none or an id the model doesn't have); the number
/// of definitions made from the item (`Model::made_from_stock`).
pub fn stock_table(model: &Model) -> StockTable {
    let _ = model;
    unimplemented!("m14-stock-ui")
}

/// The line under the table for an item added from a library:
/// `Source: <library> / <item> (<version>)`; `None` for an item without a source.
pub fn source_line(item: &StockItem) -> Option<String> {
    let _ = item;
    unimplemented!("m14-stock-ui")
}

/// Draw the window's content into `ui`. See the spec for the layout. `Some` event on the
/// frame the user presses OK in the form or Remove.
pub fn stock_ui(ui: &mut egui::Ui, dialog: &mut StockDialog, model: &Model) -> StockEvent {
    let _ = (ui, dialog, model);
    unimplemented!("m14-stock-ui")
}

/// The window around `stock_ui`: `dialog::dialog_window`, title `Stock`, about 640 x 480,
/// bound to `dialog.open`.
pub fn stock_window(ctx: &egui::Context, dialog: &mut StockDialog, model: &Model) -> StockEvent {
    let _ = (ctx, dialog, model);
    unimplemented!("m14-stock-ui")
}
