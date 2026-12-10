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

use crate::board::PartParams;
use crate::meta::{Source, source_is_good};
use crate::model::{DefinitionId, MaterialId, Model, ModelEdit, ModelError, ModelRecord};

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

/// `base` if no stock item has that name, else `base 2`, `base 3`, ... (the first free one).
/// Leading and trailing whitespace of `base` is dropped; an empty or blank `base` counts as
/// `Stock`. Used when a copy brings a stock item into a model that has a different item of
/// that name (`docs/specs/m14-copy-stock-board.md`).
pub fn unique_stock_name(model: &Model, base: &str) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "Stock" } else { base };
    if !model.stock_items().any(|(_, item)| item.name == base) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base} {n}");
        if !model.stock_items().any(|(_, item)| item.name == candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Whether the item's name and sizes are good: the name is not empty and not only
/// whitespace (`char::is_whitespace`); the thickness, a board's width and each of its lengths,
/// and a sheet's length and width are finite and > 0; a board lists at most
/// `MAX_STOCK_LENGTHS` lengths. The nominal, grain, material and source are not looked at.
pub fn stock_item_is_good(item: &StockItem) -> bool {
    if item.name.is_empty() || item.name.chars().all(char::is_whitespace) {
        return false;
    }
    let positive = |value: f64| value.is_finite() && value > 0.0;
    if !positive(item.thickness) {
        return false;
    }
    match &item.kind {
        StockKind::Board { width, lengths } => {
            positive(*width)
                && lengths.len() <= MAX_STOCK_LENGTHS
                && lengths.iter().all(|length| positive(*length))
        }
        StockKind::Sheet { length, width } => positive(*length) && positive(*width),
    }
}

/// Whether replacing `from` with `to` changes the item's kind or a size: its thickness, a
/// board's width, or a sheet's length or width. A board's listed lengths don't count.
fn stock_size_changed(from: &StockItem, to: &StockItem) -> bool {
    if from.thickness != to.thickness {
        return true;
    }
    match (&from.kind, &to.kind) {
        (
            StockKind::Board {
                width: from_width, ..
            },
            StockKind::Board {
                width: to_width, ..
            },
        ) => from_width != to_width,
        (
            StockKind::Sheet {
                length: from_length,
                width: from_width,
            },
            StockKind::Sheet {
                length: to_length,
                width: to_width,
            },
        ) => from_length != to_length || from_width != to_width,
        _ => true,
    }
}

/// The `AddStock` checks shared by adding and replacing an item.
fn item_checks(model: &Model, item: &StockItem) -> Result<(), ModelError> {
    if !stock_item_is_good(item) {
        return Err(ModelError::BadStockItem);
    }
    if let Some(source) = &item.source
        && !source_is_good(source)
    {
        return Err(ModelError::BadSource);
    }
    if let Some(material) = item.material
        && model.material(material).is_none()
    {
        return Err(ModelError::MissingMaterial(material));
    }
    Ok(())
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
    /// The board or panel values of a definition, `None` for none (`docs/specs/m14-board-kernel.md`).
    SetBoard {
        definition: DefinitionId,
        from: Option<PartParams>,
        to: Option<PartParams>,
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
            StockRecord::SetBoard {
                definition,
                from,
                to,
            } => StockRecord::SetBoard {
                definition: *definition,
                from: to.clone(),
                to: from.clone(),
            },
        }
    }
}

/// The model's stock items, which definition is made from which, and the values of board and
/// panel definitions. Equality compares the items, the assignments and the values, not the id
/// counter.
#[derive(Clone, Debug, Default)]
pub struct StockItems {
    items: BTreeMap<StockId, StockItem>,
    made_from: BTreeMap<DefinitionId, StockId>,
    /// Board and panel values by definition (`docs/specs/m14-board-kernel.md`).
    boards: BTreeMap<DefinitionId, PartParams>,
    /// The id `Model::add_stock_item` hands out next; always past every id ever added.
    next: u64,
}

impl PartialEq for StockItems {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
            && self.made_from == other.made_from
            && self.boards == other.boards
    }
}

impl StockItems {
    /// True when there are no stock items (and so no "made from" either).
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.made_from.is_empty()
    }

    /// Board and panel values by definition.
    pub(crate) fn boards(&self) -> &BTreeMap<DefinitionId, PartParams> {
        &self.boards
    }

    pub(crate) fn boards_mut(&mut self) -> &mut BTreeMap<DefinitionId, PartParams> {
        &mut self.boards
    }
}

impl Model {
    /// The stock item with this id.
    pub fn stock_item(&self, id: StockId) -> Option<&StockItem> {
        self.stock_store().items.get(&id)
    }

    /// Every stock item, ascending id.
    pub fn stock_items(&self) -> impl Iterator<Item = (StockId, &StockItem)> + '_ {
        self.stock_store()
            .items
            .iter()
            .map(|(id, item)| (*id, item))
    }

    /// The stock item the definition is made from; `None` when none or the definition doesn't
    /// exist.
    pub fn made_from(&self, definition: DefinitionId) -> Option<StockId> {
        self.stock_store().made_from.get(&definition).copied()
    }

    /// Every (definition, stock item) "made from" pair, ascending definition id.
    pub fn made_from_entries(&self) -> impl Iterator<Item = (DefinitionId, StockId)> + '_ {
        self.stock_store()
            .made_from
            .iter()
            .map(|(definition, stock)| (*definition, *stock))
    }

    /// The definitions made from `stock`, ascending.
    pub fn made_from_stock(&self, stock: StockId) -> Vec<DefinitionId> {
        self.stock_store()
            .made_from
            .iter()
            .filter(|(_, id)| **id == stock)
            .map(|(definition, _)| *definition)
            .collect()
    }

    /// Add a stock item as one record; returns its id (never one used before in this model).
    /// Errors (nothing changes): `BadStockItem`, `BadSource`, `MissingMaterial`.
    pub fn add_stock_item(
        &mut self,
        item: StockItem,
        log: &mut ModelEdit,
    ) -> Result<StockId, ModelError> {
        let id = StockId(self.stock_store().next);
        let record = StockRecord::AddStock(id, item);
        self.apply(&ModelRecord::Stock(record.clone()))?;
        log.records.push(ModelRecord::Stock(record));
        Ok(id)
    }

    /// Replace the item as one record; nothing when it is unchanged. Errors (nothing
    /// changes): `MissingStock`, `BadStockItem`, `BadSource`, `MissingMaterial`.
    pub fn set_stock_item(
        &mut self,
        id: StockId,
        item: StockItem,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let from = self
            .stock_item(id)
            .cloned()
            .ok_or(ModelError::MissingStock(id))?;
        item_checks(self, &item)?;
        if from == item {
            return Ok(());
        }
        let record = StockRecord::SetStock { id, from, to: item };
        self.apply(&ModelRecord::Stock(record.clone()))?;
        log.records.push(ModelRecord::Stock(record));
        Ok(())
    }

    /// Remove the item: first clear "made from" on every definition made from it (ascending
    /// definition id), then remove it. Returns the removed item. Errors: `MissingStock`.
    pub fn remove_stock_item(
        &mut self,
        id: StockId,
        log: &mut ModelEdit,
    ) -> Result<StockItem, ModelError> {
        let item = self
            .stock_item(id)
            .cloned()
            .ok_or(ModelError::MissingStock(id))?;
        for definition in self.made_from_stock(id) {
            if self.is_parametric(definition) {
                self.turn_freeform(definition, log)?;
            }
            self.set_made_from(definition, None, log)?;
        }
        let record = StockRecord::RemoveStock(id, item.clone());
        self.apply(&ModelRecord::Stock(record.clone()))?;
        log.records.push(ModelRecord::Stock(record));
        Ok(item)
    }

    /// Make the definition made from `stock`, or from nothing with `None`, as one record;
    /// nothing when unchanged. Errors: `MissingDefinition`, `MissingStock`.
    pub fn set_made_from(
        &mut self,
        definition: DefinitionId,
        stock: Option<StockId>,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        if self.definition(definition).is_none() {
            return Err(ModelError::MissingDefinition(definition));
        }
        if let Some(id) = stock
            && self.stock_item(id).is_none()
        {
            return Err(ModelError::MissingStock(id));
        }
        let from = self.made_from(definition);
        if from == stock {
            return Ok(());
        }
        let record = StockRecord::SetMadeFrom {
            definition,
            from,
            to: stock,
        };
        self.apply(&ModelRecord::Stock(record.clone()))?;
        log.records.push(ModelRecord::Stock(record));
        Ok(())
    }

    /// Apply one stock record (called by `Model::apply`). On error, nothing changes.
    pub(crate) fn apply_stock_record(&mut self, record: &StockRecord) -> Result<(), ModelError> {
        match record {
            StockRecord::AddStock(id, item) => {
                item_checks(self, item)?;
                if self.stock_store().items.contains_key(id) {
                    return Err(ModelError::IdInUse);
                }
                let store = self.stock_store_mut();
                store.items.insert(*id, item.clone());
                store.next = store.next.max(id.0.saturating_add(1));
                Ok(())
            }
            StockRecord::RemoveStock(id, item) => {
                let stored = self
                    .stock_store()
                    .items
                    .get(id)
                    .ok_or(ModelError::MissingStock(*id))?;
                if stored != item {
                    return Err(ModelError::Mismatch);
                }
                if self
                    .stock_store()
                    .made_from
                    .values()
                    .any(|stock| stock == id)
                {
                    return Err(ModelError::StockInUse(*id));
                }
                self.stock_store_mut().items.remove(id);
                Ok(())
            }
            StockRecord::SetStock { id, from, to } => {
                if !self.stock_store().items.contains_key(id) {
                    return Err(ModelError::MissingStock(*id));
                }
                item_checks(self, to)?;
                let stored = self.stock_store().items.get(id).expect("checked");
                if stored != from {
                    return Err(ModelError::Mismatch);
                }
                if stock_size_changed(from, to)
                    && self
                        .stock_store()
                        .boards()
                        .keys()
                        .any(|definition| self.stock_store().made_from.get(definition) == Some(id))
                {
                    return Err(ModelError::StockInUse(*id));
                }
                self.stock_store_mut().items.insert(*id, to.clone());
                Ok(())
            }
            StockRecord::SetMadeFrom {
                definition,
                from,
                to,
            } => {
                if self.definition(*definition).is_none() {
                    return Err(ModelError::MissingDefinition(*definition));
                }
                if let Some(stock) = to
                    && !self.stock_store().items.contains_key(stock)
                {
                    return Err(ModelError::MissingStock(*stock));
                }
                let stored = self.stock_store().made_from.get(definition).copied();
                if stored != *from {
                    return Err(ModelError::Mismatch);
                }
                if let Some(values) = self.stock_store().boards().get(definition)
                    && *to != Some(values.stock())
                {
                    return Err(ModelError::DefinitionIsBoard(*definition));
                }
                match to {
                    Some(stock) => {
                        self.stock_store_mut().made_from.insert(*definition, *stock);
                    }
                    None => {
                        self.stock_store_mut().made_from.remove(definition);
                    }
                }
                Ok(())
            }
            StockRecord::SetBoard {
                definition,
                from,
                to,
            } => self.apply_board_record(*definition, from.as_ref(), to.as_ref()),
        }
    }
}
