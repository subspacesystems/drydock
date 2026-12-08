// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Stock items: the boards and sheets a model's parts are cut from, and which definition is
//! "made from" which item.
//!
//! Behaviour: `docs/specs/m14-stock-items.md`; in the native file, the `stockitem`,
//! `source stock` and `madefrom` records (`docs/format.md`, version 10). Every change is a
//! `StockRecord` inside `ModelRecord::Stock`, applied by `Model::apply` and undone by its
//! inverse.

use std::collections::BTreeMap;

use crate::meta::Source;
use crate::model::{DefinitionId, MaterialId, Model, ModelEdit, ModelError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StockId(pub u64);

/// Most standard lengths a board item may list.
pub const MAX_STOCK_LENGTHS: usize = 64;

/// Which way the grain runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grain {
    /// Along the board's or sheet's length.
    Length,
    /// Across it, along the width.
    Width,
    /// No grain (MDF, most plastics).
    None,
}

/// What kind of stock an item is, with the sizes that depend on the kind.
#[derive(Clone, Debug, PartialEq)]
pub enum StockKind {
    /// Lumber sold by length.
    Board {
        /// The actual width in meters.
        width: f64,
        /// The lengths it is sold in, in meters, in the order given. Empty: any length.
        lengths: Vec<f64>,
    },
    /// Sheet goods sold in panels of one size.
    Sheet {
        /// One sheet's length in meters.
        length: f64,
        /// One sheet's width in meters.
        width: f64,
    },
}

/// A board or sheet the model's parts are cut from.
#[derive(Clone, Debug, PartialEq)]
pub struct StockItem {
    /// What the model calls it (for example `2x4 SPF`); not empty or only whitespace.
    pub name: String,
    /// The trade name of the size (for example `2x4` or `3/4 plywood`); any text, empty
    /// included.
    pub nominal: String,
    /// The actual thickness in meters.
    pub thickness: f64,
    pub kind: StockKind,
    pub grain: Grain,
    /// The material parts made from it get when they have none of their own.
    pub material: Option<MaterialId>,
    /// The library item it was added from.
    pub source: Option<Source>,
}

impl StockItem {
    /// A board item: `nominal` equal to `name`, no lengths, grain along the length, no
    /// material, no source.
    pub fn board(name: &str, thickness: f64, width: f64) -> StockItem {
        StockItem {
            name: name.to_string(),
            nominal: name.to_string(),
            thickness,
            kind: StockKind::Board {
                width,
                lengths: Vec::new(),
            },
            grain: Grain::Length,
            material: None,
            source: None,
        }
    }

    /// A sheet item: `nominal` equal to `name`, grain along the length, no material, no
    /// source.
    pub fn sheet(name: &str, thickness: f64, length: f64, width: f64) -> StockItem {
        StockItem {
            name: name.to_string(),
            nominal: name.to_string(),
            thickness,
            kind: StockKind::Sheet { length, width },
            grain: Grain::Length,
            material: None,
            source: None,
        }
    }
}

/// Whether the item's name and sizes are good: the name is not empty and not only
/// whitespace (`char::is_whitespace`); the thickness, a board's width and each of its lengths,
/// and a sheet's length and width are finite and > 0; a board lists at most
/// `MAX_STOCK_LENGTHS` lengths. The nominal, grain, material and source are not looked at.
pub fn stock_item_is_good(item: &StockItem) -> bool {
    let _ = item;
    unimplemented!()
}

/// One primitive change to the stock items. `Remove*` and `Set*` records carry the old data.
#[derive(Clone, Debug, PartialEq)]
pub enum StockRecord {
    AddStock(StockId, StockItem),
    RemoveStock(StockId, StockItem),
    /// Any edit of an item: the whole item before and after.
    SetStock {
        id: StockId,
        from: StockItem,
        to: StockItem,
    },
    /// The stock item a definition is made from, `None` for none.
    SetMadeFrom {
        definition: DefinitionId,
        from: Option<StockId>,
        to: Option<StockId>,
    },
}

impl StockRecord {
    /// The record that undoes this one.
    pub fn inverse(&self) -> StockRecord {
        match self {
            StockRecord::AddStock(id, item) => StockRecord::RemoveStock(*id, item.clone()),
            StockRecord::RemoveStock(id, item) => StockRecord::AddStock(*id, item.clone()),
            StockRecord::SetStock { id, from, to } => StockRecord::SetStock {
                id: *id,
                from: to.clone(),
                to: from.clone(),
            },
            StockRecord::SetMadeFrom {
                definition,
                from,
                to,
            } => StockRecord::SetMadeFrom {
                definition: *definition,
                from: *to,
                to: *from,
            },
        }
    }
}

/// The model's stock items and which definition is made from which. Equality compares the
/// items and the assignments, not the id counter.
#[derive(Clone, Debug, Default)]
pub struct StockItems {
    items: BTreeMap<StockId, StockItem>,
    made_from: BTreeMap<DefinitionId, StockId>,
    /// The id `Model::add_stock_item` hands out next; always past every id ever added.
    #[allow(dead_code)]
    next: u64,
}

impl PartialEq for StockItems {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items && self.made_from == other.made_from
    }
}

impl StockItems {
    /// True when there are no stock items (and so no "made from" either).
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.made_from.is_empty()
    }
}

impl Model {
    /// The stock item with this id.
    pub fn stock_item(&self, id: StockId) -> Option<&StockItem> {
        let _ = id;
        unimplemented!()
    }

    /// Every stock item, ascending id.
    #[allow(unreachable_code)]
    pub fn stock_items(&self) -> impl Iterator<Item = (StockId, &StockItem)> + '_ {
        unimplemented!();
        std::iter::empty()
    }

    /// The stock item the definition is made from; `None` when none or the definition doesn't
    /// exist.
    pub fn made_from(&self, definition: DefinitionId) -> Option<StockId> {
        let _ = definition;
        unimplemented!()
    }

    /// Every (definition, stock item) "made from" pair, ascending definition id.
    #[allow(unreachable_code)]
    pub fn made_from_entries(&self) -> impl Iterator<Item = (DefinitionId, StockId)> + '_ {
        unimplemented!();
        std::iter::empty()
    }

    /// The definitions made from `stock`, ascending.
    pub fn made_from_stock(&self, stock: StockId) -> Vec<DefinitionId> {
        let _ = stock;
        unimplemented!()
    }

    /// Add a stock item as one record; returns its id (never one used before in this model).
    /// Errors (nothing changes): `BadStockItem`, `BadSource`, `MissingMaterial`.
    pub fn add_stock_item(
        &mut self,
        item: StockItem,
        log: &mut ModelEdit,
    ) -> Result<StockId, ModelError> {
        let _ = (item, log);
        unimplemented!()
    }

    /// Replace the item as one record; nothing when it is unchanged. Errors (nothing
    /// changes): `MissingStock`, `BadStockItem`, `BadSource`, `MissingMaterial`.
    pub fn set_stock_item(
        &mut self,
        id: StockId,
        item: StockItem,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let _ = (id, item, log);
        unimplemented!()
    }

    /// Remove the item: first clear "made from" on every definition made from it (ascending
    /// definition id), then remove it. Returns the removed item. Errors: `MissingStock`.
    pub fn remove_stock_item(
        &mut self,
        id: StockId,
        log: &mut ModelEdit,
    ) -> Result<StockItem, ModelError> {
        let _ = (id, log);
        unimplemented!()
    }

    /// Make the definition made from `stock`, or from nothing with `None`, as one record;
    /// nothing when unchanged. Errors: `MissingDefinition`, `MissingStock`.
    pub fn set_made_from(
        &mut self,
        definition: DefinitionId,
        stock: Option<StockId>,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let _ = (definition, stock, log);
        unimplemented!()
    }

    /// Apply one stock record (called by `Model::apply`). On error, nothing changes.
    pub(crate) fn apply_stock_record(&mut self, record: &StockRecord) -> Result<(), ModelError> {
        let _ = record;
        unimplemented!()
    }
}
