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

use glam::{DVec2, DVec3};

use crate::board::{
    EndCut, PartParams, board_corners, board_size_for_item, params_match, restock_params,
};
use crate::meta::{Source, source_is_good};
use crate::model::{
    BodyId, DefinitionId, Instance, MaterialId, Model, ModelEdit, ModelError, ModelRecord,
};
use crate::topology::{TopoError, VertexId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StockId(pub u64);

/// Most standard lengths a board item may list.
pub const MAX_STOCK_LENGTHS: usize = 64;
/// Fewest points a profile may have.
pub const MIN_PROFILE_POINTS: usize = 3;
/// Most points a profile may have.
pub const MAX_PROFILE_POINTS: usize = 128;
/// The distance in meters within which profile points and edges count as touching.
pub const PROFILE_TOLERANCE: f64 = 1e-6;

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
    /// A board item's cross-section, `None` for a plain rectangle: `[x, y]` points in meters,
    /// `x` across the width, `y` through the thickness with `y = 0` the back face,
    /// counter-clockwise and implicitly closed (`profile_is_good`).
    pub profile: Option<Vec<DVec2>>,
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
            profile: None,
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
            profile: None,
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

fn point_segment_dist_sq(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq == 0.0 {
        return (p - a).length_squared();
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    (p - (a + ab * t)).length_squared()
}

fn orientation(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    let ab = b - a;
    let ac = c - a;
    ab.x * ac.y - ab.y * ac.x
}

fn segments_cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let ab_c = orientation(a, b, c);
    let ab_d = orientation(a, b, d);
    let cd_a = orientation(c, d, a);
    let cd_b = orientation(c, d, b);
    ((ab_c > 0.0 && ab_d < 0.0) || (ab_c < 0.0 && ab_d > 0.0))
        && ((cd_a > 0.0 && cd_b < 0.0) || (cd_a < 0.0 && cd_b > 0.0))
}

fn segments_touch_or_cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2, tol_sq: f64) -> bool {
    if segments_cross(a, b, c, d) {
        return true;
    }
    point_segment_dist_sq(a, c, d) <= tol_sq
        || point_segment_dist_sq(b, c, d) <= tol_sq
        || point_segment_dist_sq(c, a, b) <= tol_sq
        || point_segment_dist_sq(d, a, b) <= tol_sq
}

/// Whether `points` is a good cross-section for a board of `width` x `thickness` meters
/// (`docs/specs/m19-profile-stock.md`).
pub fn profile_is_good(points: &[DVec2], width: f64, thickness: f64) -> bool {
    let tol = PROFILE_TOLERANCE;
    let tol_sq = tol * tol;
    let n = points.len();
    if !(MIN_PROFILE_POINTS..=MAX_PROFILE_POINTS).contains(&n) {
        return false;
    }
    if !points.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return false;
    }
    if points
        .iter()
        .any(|p| p.x < -tol || p.x > width + tol || p.y < -tol || p.y > thickness + tol)
    {
        return false;
    }
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    if min_x > tol || max_x < width - tol || min_y > tol || max_y < thickness - tol {
        return false;
    }
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        if (b - a).length_squared() <= tol_sq {
            return false;
        }
    }
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        let c = points[(i + 2) % n];
        if point_segment_dist_sq(a, b, c) <= tol_sq || point_segment_dist_sq(c, a, b) <= tol_sq {
            return false;
        }
    }
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        for j in (i + 1)..n {
            let c = points[j];
            let d = points[(j + 1) % n];
            if i == j || i == (j + 1) % n || (i + 1) % n == j || (i + 1) % n == (j + 1) % n {
                continue;
            }
            if segments_touch_or_cross(a, b, c, d, tol_sq) {
                return false;
            }
        }
    }
    let mut area2 = 0.0;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        area2 += a.x * b.y - b.x * a.y;
    }
    area2 > 0.0
}

/// Whether the item's name and sizes are good: the name is not empty and not only
/// whitespace (`char::is_whitespace`); the thickness, a board's width and each of its lengths,
/// and a sheet's length and width are finite and > 0; a board lists at most
/// `MAX_STOCK_LENGTHS` lengths; a profile, if any, is only on a board and
/// `profile_is_good` for its width and thickness. The nominal, grain, material and source are
/// not looked at.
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
                && item
                    .profile
                    .as_deref()
                    .is_none_or(|points| profile_is_good(points, *width, item.thickness))
        }
        StockKind::Sheet { length, width } => {
            positive(*length) && positive(*width) && item.profile.is_none()
        }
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
// One record per user edit: the size of `SetStock` (two whole items) doesn't matter.
#[allow(clippy::large_enum_variant)]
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

    /// The material of the stock item the definition is made from: `None` when it is made
    /// from nothing, or the item has no material.
    pub fn stock_material(&self, definition: DefinitionId) -> Option<MaterialId> {
        let stock = self.made_from(definition)?;
        self.stock_item(stock)?.material
    }

    /// The material an instance gives its own faces and what it contains: its own material,
    /// else its definition's stock material, else `inherited` (what the instance it sits in
    /// passes down). Faces with a material of their own keep it; callers apply that.
    pub fn effective_material(
        &self,
        instance: &Instance,
        inherited: Option<MaterialId>,
    ) -> Option<MaterialId> {
        instance
            .material
            .or_else(|| self.stock_material(instance.definition))
            .or(inherited)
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

    /// Replace the item; nothing when it is unchanged. Board and panel definitions made from
    /// it follow a new size in the same edit (`docs/specs/m14-board-restock.md`): values that
    /// no longer fit are cut down (`board::restock_params`), definitions whose values come to
    /// match are merged into the lowest id, and each shape is regenerated in place: corners
    /// move when the shape keeps its kind (a box, or a profile with as many points), else the
    /// definition's geometry is replaced (`docs/specs/m19-profile-board.md`). Errors
    /// (nothing changes): `MissingStock`, `BadStockItem`, `BadSource`, `MissingMaterial`;
    /// then `StockInUse` when the kind changes while a board or panel is made from it;
    /// `BadBoard` when some board's values would not fit (end cuts that meet).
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
        let definitions: Vec<DefinitionId> = self
            .stock_store()
            .boards()
            .keys()
            .filter(|definition| self.stock_store().made_from.get(definition) == Some(&id))
            .copied()
            .collect();
        if definitions.is_empty() {
            let record = StockRecord::SetStock { id, from, to: item };
            self.apply(&ModelRecord::Stock(record.clone()))?;
            log.records.push(ModelRecord::Stock(record));
            return Ok(());
        }
        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<(), ModelError> {
            let mut cut_down: Vec<(DefinitionId, PartParams)> = Vec::new();
            let mut left: Vec<DefinitionId> = Vec::new();
            for definition in &definitions {
                let values = self
                    .board_params(*definition)
                    .expect("definition has values")
                    .clone();
                let is_box = self
                    .body(BodyId::Definition(*definition))
                    .is_some_and(|body| {
                        let geometry = body.geometry();
                        geometry.vertex_count() == 8
                            && geometry.edge_count() == 12
                            && geometry.face_count() == 6
                    });
                if !is_box {
                    self.turn_freeform(*definition, &mut local)?;
                } else if restock_params(&values, &item) != values {
                    let record = ModelRecord::Stock(StockRecord::SetBoard {
                        definition: *definition,
                        from: Some(values.clone()),
                        to: None,
                    });
                    self.apply(&record)?;
                    local.records.push(record);
                    cut_down.push((*definition, values));
                    left.push(*definition);
                } else {
                    left.push(*definition);
                }
            }
            let record = ModelRecord::Stock(StockRecord::SetStock {
                id,
                from: from.clone(),
                to: item.clone(),
            });
            self.apply(&record)?;
            local.records.push(record);
            for (definition, old_values) in &cut_down {
                let new_values = restock_params(old_values, &item);
                let record = ModelRecord::Stock(StockRecord::SetBoard {
                    definition: *definition,
                    from: None,
                    to: Some(new_values),
                });
                self.apply(&record)?;
                local.records.push(record);
            }
            let mut survivors: Vec<(DefinitionId, PartParams)> = Vec::new();
            let mut merged: Vec<(DefinitionId, DefinitionId)> = Vec::new();
            for definition in &left {
                let values = self
                    .board_params(*definition)
                    .expect("definition has values")
                    .clone();
                match survivors
                    .iter()
                    .find(|(_, other)| params_match(other, &values))
                {
                    Some((target, _)) => merged.push((*definition, *target)),
                    None => survivors.push((*definition, values)),
                }
            }
            for (definition, target) in &merged {
                for (body, instance_id) in self.instances_of(*definition) {
                    let mut instance = self
                        .body(body)
                        .and_then(|body| body.instance(instance_id))
                        .cloned()
                        .expect("instance listed");
                    instance.definition = *target;
                    self.set_instance(body, instance_id, instance, &mut local)?;
                }
                if !self.remove_board_definition(*definition, &mut local)? {
                    self.turn_freeform(*definition, &mut local)?;
                }
            }
            for (definition, _) in &survivors {
                let values = self
                    .board_params(*definition)
                    .expect("definition has values")
                    .clone();
                let size = self.board_size(&values)?;
                let ends = match &values {
                    PartParams::Board(board) => board.ends,
                    PartParams::Panel(_) => [EndCut::SQUARE; 2],
                };
                let corners = board_corners(size, &ends);
                let body = BodyId::Definition(*definition);
                let current: Vec<(VertexId, DVec3)> = self
                    .body(body)
                    .expect("definition body")
                    .geometry()
                    .vertices()
                    .map(|(id, vertex)| (id, vertex.position))
                    .collect();
                let moves: Vec<(VertexId, DVec3)> = current
                    .into_iter()
                    .zip(corners)
                    .filter(|((_, position), corner)| position != corner)
                    .map(|((id, _), corner)| (id, corner))
                    .collect();
                if moves.is_empty() {
                    continue;
                }
                self.edit_geometry(body, &mut local, |ctx, edit| -> Result<(), TopoError> {
                    for (id, position) in moves {
                        ctx.set_vertex_position(id, position, edit)?;
                    }
                    Ok(())
                })?
                .map_err(ModelError::Topo)?;
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {
                log.records.extend(local.records);
                Ok(())
            }
            Err(error) => {
                let _ = self.apply_edit(&local.inverse());
                Err(error)
            }
        }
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
                let definitions: Vec<DefinitionId> = self
                    .stock_store()
                    .boards()
                    .keys()
                    .filter(|definition| self.stock_store().made_from.get(definition) == Some(id))
                    .copied()
                    .collect();
                if !definitions.is_empty() {
                    if matches!(&from.kind, StockKind::Board { .. })
                        != matches!(&to.kind, StockKind::Board { .. })
                    {
                        return Err(ModelError::StockInUse(*id));
                    }
                    for definition in definitions {
                        let values = self
                            .stock_store()
                            .boards()
                            .get(&definition)
                            .expect("listed with values");
                        board_size_for_item(values, to)?;
                    }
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
