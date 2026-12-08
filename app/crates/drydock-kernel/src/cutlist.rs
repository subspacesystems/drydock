// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Cut list: the parts of a model (component and group instances with faces of their own),
//! their sizes, names and materials, grouped into rows with quantities
//! (`docs/specs/m14-cutlist.md`); the stock each part is made from and whether it is bigger
//! than that stock (`docs/specs/m14-stock-items.md`); a board's end cuts
//! (`docs/specs/m14-end-cuts.md`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat4, DVec2, DVec3};

use crate::board::{EndCut, PartParams, ends_match};
use crate::geom;
use crate::model::{Body, DefinitionId, Instance, InstanceId, MaterialId, Model, Stock};
use crate::stock_items::{StockId, StockItem, StockKind};
use crate::topology::{Face, Loop};

/// What a cut list covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Every instance in the root body.
    Model,
    /// These root-level instances (and everything inside them). Ids that are not instances
    /// of the root body are ignored; repeats count once; the order doesn't matter.
    Instances(Vec<InstanceId>),
}

/// One part: an instance whose definition has faces of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The instance's name, or its definition's name when the instance's is empty.
    pub name: String,
    pub definition: DefinitionId,
    /// The instances from a root-level instance down to this part's own instance (last).
    pub path: Vec<InstanceId>,
    /// The material covering the most of the part's own face area on the front side; when
    /// that is none, the material of the stock item the part is made from (if any).
    pub material: Option<MaterialId>,
    /// Length, width and thickness in meters (`x >= y >= z`).
    pub size: DVec3,
    /// The stock item the part's definition is made from.
    pub stock: Option<StockId>,
    /// True when the part is made from a stock item and is bigger than it (`oversize`).
    pub oversize: bool,
    /// The end cuts of the part's board values (`Model::board_params`); square for a panel,
    /// a freeform part or any other part.
    pub ends: [EndCut; 2],
}

/// Parts with the same name, material, stock, size and end cuts, counted.
#[derive(Clone, Debug, PartialEq)]
pub struct CutRow {
    pub name: String,
    pub material: Option<MaterialId>,
    /// Length, width and thickness in meters (`x >= y >= z`).
    pub size: DVec3,
    pub quantity: usize,
    /// The stock item the row's parts are made from.
    pub stock: Option<StockId>,
    /// The `oversize` flag of the row's first part.
    pub oversize: bool,
    /// The end cuts of the row's first part (`board::end_cut_text` makes the text).
    pub ends: [EndCut; 2],
}

/// Whether a part of `size` (length, width, thickness, `x >= y >= z`, meters) is bigger than
/// `item`: the item's three extents (thickness, then a board's width and longest listed
/// length, or infinity when it lists none; a sheet's length and width), sorted longest
/// first, are compared one by one with the part's, and any part extent more than
/// `geom::LINEAR_TOL` over the matching item extent makes it oversize. Grain is not looked
/// at.
pub fn oversize(size: DVec3, item: &StockItem) -> bool {
    let mut extents = match &item.kind {
        StockKind::Board { width, lengths } => {
            let longest = if lengths.is_empty() {
                f64::INFINITY
            } else {
                lengths.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            };
            [item.thickness, *width, longest]
        }
        StockKind::Sheet { length, width } => [item.thickness, *length, *width],
    };
    extents.sort_by(|a, b| b.total_cmp(a));
    let part = [size.x, size.y, size.z];
    part.iter()
        .zip(extents.iter())
        .any(|(part, item)| *part > *item + geom::LINEAR_TOL)
}

/// The parts in `scope`, in walk order (depth first, ascending instance id at each level).
pub fn parts(model: &Model, scope: &Scope) -> Vec<Part> {
    let filter = match scope {
        Scope::Model => None,
        Scope::Instances(ids) => Some(ids.iter().copied().collect::<BTreeSet<_>>()),
    };
    let mut out = Vec::new();
    let mut path = Vec::new();
    let mut defined = Vec::new();
    for (id, instance) in model.visible_instances(crate::model::BodyId::Root) {
        if let Some(filter) = &filter
            && !filter.contains(&id)
        {
            continue;
        }
        visit(
            model,
            id,
            instance,
            DMat4::IDENTITY,
            None,
            &mut path,
            &mut defined,
            &mut out,
        );
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn visit(
    model: &Model,
    id: InstanceId,
    instance: &Instance,
    parent: DMat4,
    inherited: Option<MaterialId>,
    path: &mut Vec<InstanceId>,
    defined: &mut Vec<DefinitionId>,
    out: &mut Vec<Part>,
) {
    if defined.contains(&instance.definition) {
        return;
    }
    let transform = parent * instance.transform;
    if !transform.is_finite() {
        return;
    }
    let material = instance.material.or(inherited);
    let body_id = crate::model::BodyId::Definition(instance.definition);
    path.push(id);
    defined.push(instance.definition);
    if let Some(body) = model.body(body_id) {
        if body.geometry().faces().next().is_some() {
            out.push(part(model, instance, body, transform, material, path));
        }
        for (child_id, child) in model.visible_instances(body_id) {
            visit(
                model, child_id, child, transform, material, path, defined, out,
            );
        }
    }
    defined.pop();
    path.pop();
}

fn part(
    model: &Model,
    instance: &Instance,
    body: &Body,
    transform: DMat4,
    inherited: Option<MaterialId>,
    path: &[InstanceId],
) -> Part {
    let name = if instance.name.is_empty() {
        model
            .definition(instance.definition)
            .map(|info| info.name.clone())
            .unwrap_or_default()
    } else {
        instance.name.clone()
    };
    let geometry = body.geometry();
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    let mut any = false;
    for (_, face) in geometry.faces() {
        for l in loops(face) {
            for p in geometry.loop_points(l) {
                min = min.min(p);
                max = max.max(p);
                any = true;
            }
        }
    }
    let extents = if any { max - min } else { DVec3::ZERO };
    let scale = DVec3::new(
        transform.x_axis.truncate().length(),
        transform.y_axis.truncate().length(),
        transform.z_axis.truncate().length(),
    );
    let scaled = extents * scale;
    let mut axes = [scaled.x, scaled.y, scaled.z];
    axes.sort_by(|a, b| b.total_cmp(a));
    let size = DVec3::new(axes[0], axes[1], axes[2]);
    let stock = model.made_from(instance.definition);
    let item = stock.and_then(|id| model.stock_item(id));
    let oversize = item.is_some_and(|item| oversize(size, item));
    let material =
        most_material(body, transform, inherited).or_else(|| item.and_then(|item| item.material));
    let ends = match model.board_params(instance.definition) {
        Some(PartParams::Board(board)) => board.ends,
        _ => [EndCut::SQUARE; 2],
    };
    Part {
        name,
        definition: instance.definition,
        path: path.to_vec(),
        material,
        size,
        stock,
        oversize,
        ends,
    }
}

fn loops(face: &Face) -> impl Iterator<Item = &Loop> {
    std::iter::once(&face.outer).chain(face.inner.iter())
}

fn transformed_area(geometry: &crate::topology::Context, face: &Face, transform: DMat4) -> f64 {
    let mut sum = DVec3::ZERO;
    for l in loops(face) {
        let points: Vec<DVec3> = geometry
            .loop_points(l)
            .into_iter()
            .map(|p| transform.transform_point3(p))
            .collect();
        sum += geom::area_vector(&points);
    }
    sum.length()
}

fn most_material(
    body: &Body,
    transform: DMat4,
    inherited: Option<MaterialId>,
) -> Option<MaterialId> {
    let geometry = body.geometry();
    let mut areas: BTreeMap<Option<MaterialId>, f64> = BTreeMap::new();
    for (id, face) in geometry.faces() {
        let material = body.face_materials(id).front.or(inherited);
        let area = transformed_area(geometry, face, transform);
        *areas.entry(material).or_insert(0.0) += area;
    }
    let mut best: Option<(Option<MaterialId>, f64)> = None;
    for (material, area) in areas {
        let replace = match best {
            None => true,
            Some((best_material, best_area)) => {
                let diff = area - best_area;
                if diff > 1e-9 {
                    true
                } else if diff < -1e-9 {
                    false
                } else {
                    tie_wins(material, best_material)
                }
            }
        };
        if replace {
            best = Some((material, area));
        }
    }
    best.and_then(|(material, _)| material)
}

fn tie_wins(candidate: Option<MaterialId>, current: Option<MaterialId>) -> bool {
    match (candidate, current) {
        (Some(a), Some(b)) => a < b,
        (Some(_), None) => true,
        _ => false,
    }
}

/// The parts in `scope` grouped into rows, in cut list order.
pub fn cut_list(model: &Model, scope: &Scope) -> Vec<CutRow> {
    let mut rows: Vec<CutRow> = Vec::new();
    for part in parts(model, scope) {
        let existing = rows.iter_mut().find(|row| {
            row.name == part.name
                && row.material == part.material
                && row.stock == part.stock
                && (row.size - part.size).abs().max_element() <= geom::LINEAR_TOL
                && ends_match(&row.ends, &part.ends)
        });
        match existing {
            Some(row) => row.quantity += 1,
            None => rows.push(CutRow {
                name: part.name,
                material: part.material,
                size: part.size,
                quantity: 1,
                stock: part.stock,
                oversize: part.oversize,
                ends: part.ends,
            }),
        }
    }
    rows.sort_by(|a, b| compare_rows(model, a, b));
    rows
}

fn compare_rows(model: &Model, a: &CutRow, b: &CutRow) -> Ordering {
    compare_materials(model, a.material, b.material)
        .then_with(|| compare_stocks(model, a.stock, b.stock))
        .then_with(|| compare_desc(a.size.z, b.size.z))
        .then_with(|| compare_desc(a.size.y, b.size.y))
        .then_with(|| compare_desc(a.size.x, b.size.x))
        .then_with(|| a.name.cmp(&b.name))
}

/// Descending order, treating values that differ only by floating-point noise as equal.
fn compare_desc(a: f64, b: f64) -> Ordering {
    let scale = a.abs().max(b.abs());
    if (a - b).abs() <= 1024.0 * f64::EPSILON * scale {
        Ordering::Equal
    } else {
        b.total_cmp(&a)
    }
}

fn compare_stocks(model: &Model, a: Option<StockId>, b: Option<StockId>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            let name = |id| {
                model
                    .stock_item(id)
                    .map(|item| item.name.as_str())
                    .unwrap_or("")
            };
            name(a).cmp(name(b)).then_with(|| a.cmp(&b))
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn compare_materials(model: &Model, a: Option<MaterialId>, b: Option<MaterialId>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            let name = |id| model.material(id).map(|m| m.name.as_str()).unwrap_or("");
            name(a).cmp(name(b)).then_with(|| a.cmp(&b))
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// One line of the materials list. Every number is raw, in meters, square meters or board feet;
/// unit formatting belongs to the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialLine {
    /// Board stock (also rows with no material, as `material: None`).
    Boards {
        material: Option<MaterialId>,
        /// Sum of quantity x length x width x thickness in inches / 144.
        board_feet: f64,
        /// `(thickness, total length)` in meters: the sum of quantity x length of the rows of
        /// that thickness, thicknesses within `LINEAR_TOL` merged (listed as the smallest of
        /// the group), ascending.
        length_by_thickness: Vec<(f64, f64)>,
    },
    /// Sheet stock of one sheet size and one thickness: rows made from a sheet stock item, and
    /// rows without a stock item whose material's stock type is a sheet.
    Sheets {
        /// The rows' material; `None` only for rows made from a sheet stock item that have no
        /// material.
        material: Option<MaterialId>,
        /// One sheet's size in meters, the longer side first (`x >= y`).
        sheet_size: DVec2,
        /// The group's thickness in meters (the smallest of the group).
        thickness: f64,
        /// `ceil(area / sheet area)`; 0 when no part fits.
        sheets: usize,
        /// Total face area (length x width x quantity) in square meters of the parts that fit.
        area: f64,
        /// Names of rows whose part is larger than the sheet in both orientations; they are
        /// left out of `area` and `sheets`. Ascending, no repeats.
        oversize_parts: Vec<String>,
    },
}

type SheetKey = (Option<MaterialId>, (u64, u64));
type SheetGroup<'a> = (DVec2, Vec<&'a CutRow>);

/// The materials list for cut list `rows` (see `docs/specs/m14-materials-list.md`).
pub fn materials_list(model: &Model, rows: &[CutRow]) -> Vec<MaterialLine> {
    if rows.is_empty() {
        return Vec::new();
    }

    let mut board_rows: BTreeMap<Option<MaterialId>, Vec<&CutRow>> = BTreeMap::new();
    let mut sheet_groups: BTreeMap<SheetKey, SheetGroup> = BTreeMap::new();

    for row in rows {
        let stock_item = row.stock.and_then(|id| model.stock_item(id));
        let sheet = match stock_item {
            Some(item) => match &item.kind {
                StockKind::Board { .. } => None,
                StockKind::Sheet { length, width } => Some(DVec2::new(*length, *width)),
            },
            None => match row.material {
                Some(id) => match model.material(id).map(|material| material.stock) {
                    Some(Stock::Sheet { size }) => Some(size),
                    _ => None,
                },
                None => None,
            },
        };
        match sheet {
            Some(size) => {
                let long = size.x.max(size.y);
                let short = size.x.min(size.y);
                let key = (row.material, (long.to_bits(), short.to_bits()));
                sheet_groups
                    .entry(key)
                    .or_insert_with(|| (DVec2::new(long, short), Vec::new()))
                    .1
                    .push(row);
            }
            None => board_rows.entry(row.material).or_default().push(row),
        }
    }

    let mut out = Vec::new();

    for (material, group) in &board_rows {
        let (board_feet, by_thickness) = board_summary(group);
        out.push(MaterialLine::Boards {
            material: *material,
            board_feet,
            length_by_thickness: by_thickness,
        });
    }

    for (key, (ordered, group)) in &sheet_groups {
        let size = *ordered;
        let long = size.x;
        let short = size.y;
        let sheet_area = size.x * size.y;

        let mut sorted: Vec<&CutRow> = group.to_vec();
        sorted.sort_by(|a, b| a.size.z.total_cmp(&b.size.z));

        let mut i = 0;
        while i < sorted.len() {
            let first_t = sorted[i].size.z;
            let mut j = i;
            while j + 1 < sorted.len() && (sorted[j + 1].size.z - first_t) <= geom::LINEAR_TOL {
                j += 1;
            }

            let mut area = 0.0;
            let mut oversize: BTreeSet<String> = BTreeSet::new();

            for r in &sorted[i..=j] {
                if r.size.x <= long + geom::LINEAR_TOL && r.size.y <= short + geom::LINEAR_TOL {
                    area += r.size.x * r.size.y * r.quantity as f64;
                } else {
                    oversize.insert(r.name.clone());
                }
            }

            let ratio = area / sheet_area - 1e-9;
            let sheets = if ratio <= 0.0 {
                0
            } else {
                ratio.ceil() as usize
            };

            out.push(MaterialLine::Sheets {
                material: key.0,
                sheet_size: DVec2::new(long, short),
                thickness: first_t,
                sheets,
                area,
                oversize_parts: oversize.into_iter().collect(),
            });

            i = j + 1;
        }
    }

    out
}

fn board_summary(rows: &[&CutRow]) -> (f64, Vec<(f64, f64)>) {
    let mut sorted: Vec<&CutRow> = rows.to_vec();
    sorted.sort_by(|a, b| a.size.z.total_cmp(&b.size.z));

    let mut board_feet = 0.0;
    let mut by_thickness = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let first_t = sorted[i].size.z;
        let mut total_length = 0.0;
        let mut j = i;
        while j < sorted.len() && (sorted[j].size.z - first_t) <= geom::LINEAR_TOL {
            let row = sorted[j];
            total_length += row.size.x * row.quantity as f64;
            board_feet += row.quantity as f64
                * (row.size.x / 0.0254)
                * (row.size.y / 0.0254)
                * (first_t / 0.0254);
            j += 1;
        }
        by_thickness.push((first_t, total_length));
        i = j;
    }
    (board_feet / 144.0, by_thickness)
}
