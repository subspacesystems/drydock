// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The cut list with board end cuts (`docs/specs/m14-end-cuts.md`). The base module holds
//! the cut list without end cuts; this adds a board's `EndCut`s to its parts and rows.

#[path = "cutlist.rs"]
#[allow(dead_code)]
mod base;

pub use base::{CutRow, MaterialLine, Part, Scope, materials_list, oversize};

use std::cmp::Ordering;

use crate::board::{EndCut, PartParams, ends_match};
use crate::geom;
use crate::model::{MaterialId, Model};
use crate::stock_items::StockId;

/// The parts in `scope`, in walk order, with each board part's end cuts.
pub fn parts(model: &Model, scope: &Scope) -> Vec<Part> {
    let mut parts = base::parts(model, scope);
    for part in &mut parts {
        part.ends = match model.board_params(part.definition) {
            Some(PartParams::Board(board)) => board.ends,
            _ => [EndCut::SQUARE; 2],
        };
    }
    parts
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
