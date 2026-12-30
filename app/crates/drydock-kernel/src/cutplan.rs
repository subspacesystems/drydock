// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Cut layout: the parts of cut list rows laid out on the boards and sheets of their stock
//! items, with saw kerf, edge trim and grain (`docs/specs/m20-cutplan-kernel.md`). Pure and
//! deterministic: the same input always gives the same plan.

use glam::DVec2;

use crate::cutlist::CutRow;
use crate::stock_items::{StockId, StockItem};

/// The allowances of a cut layout, in meters. A value that is negative or not finite counts
/// as 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Settings {
    /// What one saw cut removes: the least gap between two parts of a board or sheet.
    pub kerf: f64,
    /// What is cut off every edge of a sheet and both ends of a board before any part is cut,
    /// the saw cut included. The long edges of a board are not trimmed.
    pub trim: f64,
}

/// Where the parts of a cut list go.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutPlan {
    /// One entry per stock item that has at least one part placed, in the order the rows
    /// first use them.
    pub stock: Vec<StockPlan>,
    /// The rows with no place, in row order.
    pub unplaced: Vec<Unplaced>,
}

/// The boards or sheets of one stock item.
#[derive(Clone, Debug, PartialEq)]
pub struct StockPlan {
    pub stock: StockId,
    /// The boards or sheets to buy, each with at least one part. Boards come longest first.
    pub pieces: Vec<Piece>,
    /// How much stock the pieces are, trim included: total length in meters for a board
    /// item, total area in square meters for a sheet item.
    pub bought: f64,
    /// How much of that is parts, in the same unit: their lengths along the board, or their
    /// areas on the sheet.
    pub used: f64,
}

/// One board or sheet with the parts cut from it.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// The whole piece before trimming, in meters: `x` along the stock's length, `y` along
    /// its width.
    pub size: DVec2,
    /// The parts, by ascending `at.x`, then ascending `at.y`.
    pub parts: Vec<Placed>,
}

/// One part on a board or sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The index of the part's row in the `rows` given to `cut_plan`. The parts of a row are
    /// interchangeable.
    pub row: usize,
    /// The part's corner nearest the piece's origin, in the piece's axes, measured from the
    /// corner of the untrimmed piece.
    pub at: DVec2,
    /// The part's extents along the piece's axes.
    pub size: DVec2,
    /// True when the part's length runs across the piece (along `y`).
    pub turned: bool,
}

/// A row whose parts have no place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unplaced {
    /// The index of the row in the `rows` given to `cut_plan`.
    pub row: usize,
    /// How many parts: the row's quantity, since the parts of a row share one fate.
    pub quantity: usize,
    pub reason: Reason,
}

/// Why a part has no place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The row has no stock item, or one that isn't in the list given to `cut_plan`.
    NoStock,
    /// Thicker than the stock.
    TooThick,
    /// Fits the trimmed sheet only when turned against the grain.
    AgainstGrain,
    /// Would fit if nothing were trimmed off the edges.
    NoRoomAfterTrim,
    /// Longer or wider than the largest board or sheet.
    TooBig,
}

/// Lays out the parts of `rows` on the boards and sheets of the stock items they are made
/// from. `stock` is what `Model::stock_items` lists; the first entry with an id counts.
pub fn cut_plan(rows: &[CutRow], stock: &[(StockId, &StockItem)], settings: Settings) -> CutPlan {
    let _ = (rows, stock, settings);
    // Skeleton: docs/specs/m20-cutplan-kernel.md.
    CutPlan::default()
}

impl StockPlan {
    /// The part of the bought stock that isn't parts (offcuts, trim and kerf), from 0 to 1;
    /// 0 when nothing is bought.
    pub fn waste(&self) -> f64 {
        // Skeleton: docs/specs/m20-cutplan-kernel.md.
        f64::NAN
    }

    /// The shopping list: each different piece size with how many there are, largest `x`
    /// first.
    pub fn to_buy(&self) -> Vec<(DVec2, usize)> {
        // Skeleton: docs/specs/m20-cutplan-kernel.md.
        Vec::new()
    }
}
