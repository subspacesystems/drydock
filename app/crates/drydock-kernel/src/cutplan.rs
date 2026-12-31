// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Cut layout: the parts of cut list rows laid out on the boards and sheets of their stock
//! items, with saw kerf, edge trim and grain (`docs/specs/m20-cutplan-kernel.md`). Pure and
//! deterministic: the same input always gives the same plan.

use glam::{DVec2, DVec3};

use crate::cutlist::CutRow;
use crate::geom::LINEAR_TOL;
use crate::stock_items::{Grain, StockId, StockItem, StockKind};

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

fn sanitize(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= LINEAR_TOL
}

fn extents(size: DVec3, item: &StockItem) -> [f64; 3] {
    let [x, y, z] = size.to_array();
    match &item.kind {
        StockKind::Board { width, .. } => {
            let (wide, thin) = (width.max(item.thickness), width.min(item.thickness));
            let [along, a, b] = [[x, y, z], [y, x, z], [z, x, y]]
                .into_iter()
                .find(|[_, a, b]| same(*a, wide) && same(*b, thin))
                .unwrap_or([x, y, z]);
            if *width >= item.thickness {
                [along, a, b]
            } else {
                [along, b, a]
            }
        }
        StockKind::Sheet { .. } => [[x, y, z], [x, z, y], [y, z, x]]
            .into_iter()
            .find(|[_, _, through]| same(*through, item.thickness))
            .unwrap_or([x, y, z]),
    }
}

fn classify(row: &CutRow, item: &StockItem, s: Settings) -> Result<[f64; 3], Reason> {
    let sz = row.size;
    if !(sz.x.is_finite() && sz.y.is_finite() && sz.z.is_finite()) {
        return Err(Reason::TooBig);
    }
    let ext = extents(sz, item);
    let [along, across, through] = ext;
    if through > item.thickness + LINEAR_TOL {
        return Err(Reason::TooThick);
    }
    let (whole, trimmed) = match &item.kind {
        StockKind::Board { width, lengths } => {
            let longest = if lengths.is_empty() {
                f64::INFINITY
            } else {
                lengths.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            };
            (
                DVec2::new(longest, *width),
                DVec2::new(longest - 2.0 * s.trim, *width),
            )
        }
        StockKind::Sheet { length, width } => (
            DVec2::new(*length, *width),
            DVec2::new(length - 2.0 * s.trim, width - 2.0 * s.trim),
        ),
    };
    let fits = |a: f64, b: f64, room: DVec2| a <= room.x + LINEAR_TOL && b <= room.y + LINEAR_TOL;
    let sheet = matches!(item.kind, StockKind::Sheet { .. });
    let straight = |room: DVec2| fits(along, across, room);
    let turned = |room: DVec2| sheet && fits(across, along, room);
    let (allowed, against): (&dyn Fn(DVec2) -> bool, &dyn Fn(DVec2) -> bool) =
        match (sheet, item.grain) {
            (false, _) | (true, Grain::Length) => (&straight, &turned),
            (true, Grain::Width) => (&turned, &straight),
            (true, Grain::None) => (&|r| straight(r) || turned(r), &|_| false),
        };
    if allowed(trimmed) {
        Ok(ext)
    } else if against(trimmed) {
        Err(Reason::AgainstGrain)
    } else if allowed(whole) {
        Err(Reason::NoRoomAfterTrim)
    } else {
        Err(Reason::TooBig)
    }
}

struct RowData {
    row: usize,
    quantity: usize,
    along: f64,
    across: f64,
}

/// Lays out the parts of `rows` on the boards and sheets of the stock items they are made
/// from. `stock` is what `Model::stock_items` lists; the first entry with an id counts.
pub fn cut_plan(rows: &[CutRow], stock: &[(StockId, &StockItem)], settings: Settings) -> CutPlan {
    let s = Settings {
        kerf: sanitize(settings.kerf),
        trim: sanitize(settings.trim),
    };
    let mut plan = CutPlan::default();
    let mut groups: Vec<(StockId, Vec<RowData>)> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row.quantity == 0 {
            continue;
        }
        let found = row
            .stock
            .and_then(|id| stock.iter().find(|(sid, _)| *sid == id).map(|(_, it)| *it));
        let Some(item) = found else {
            plan.unplaced.push(Unplaced {
                row: i,
                quantity: row.quantity,
                reason: Reason::NoStock,
            });
            continue;
        };
        match classify(row, item, s) {
            Err(reason) => plan.unplaced.push(Unplaced {
                row: i,
                quantity: row.quantity,
                reason,
            }),
            Ok([along, across, _]) => {
                let id = row.stock.unwrap();
                let data = RowData {
                    row: i,
                    quantity: row.quantity,
                    along,
                    across,
                };
                if let Some((_, list)) = groups.iter_mut().find(|(gid, _)| *gid == id) {
                    list.push(data);
                } else {
                    groups.push((id, vec![data]));
                }
            }
        }
    }
    for (id, group) in groups {
        let item = stock
            .iter()
            .find(|(sid, _)| *sid == id)
            .map(|(_, it)| *it)
            .unwrap();
        let sp = match &item.kind {
            StockKind::Board { .. } => plan_boards(id, item, &group, s),
            StockKind::Sheet { .. } => plan_sheets(id, item, &group, s),
        };
        plan.stock.push(sp);
    }
    plan
}

// ---- boards ----

#[derive(Clone, Copy)]
struct BPart {
    row: usize,
    len: f64,
    across: f64,
}

fn board_need(parts: &[usize], all: &[BPart], kerf: f64) -> f64 {
    if parts.is_empty() {
        return 0.0;
    }
    let sum: f64 = parts.iter().map(|&i| all[i].len).sum();
    sum + kerf * (parts.len() - 1) as f64
}

/// The length boards of 12 ft or less may have without costing more than their length.
const PREFERRED_LENGTH: f64 = 3.6576;
/// The longest board that is still "fair": boards over 16 ft are only for parts that need them.
const FAIR_LENGTH: f64 = 4.8768;
/// What a board over the fair length costs per meter, instead of its length.
const LONG_PRICE: f64 = 1.1;

/// What a board of this length costs (`docs/specs/m20-cutplan-lengths.md`).
fn board_cost(len: f64) -> f64 {
    if len <= PREFERRED_LENGTH + LINEAR_TOL {
        len
    } else {
        LONG_PRICE * len
    }
}

/// The key a layout is chosen by: its total cost, then its number of boards.
fn cost_key(boards: &[BoardLayout]) -> (f64, usize) {
    let total: f64 = boards.iter().map(|b| board_cost(b.len)).sum();
    (total, boards.len())
}

/// Whether a key beats the best so far. Equal totals differ by rounding: the lengths were added
/// in another order.
fn better_key(key: (f64, usize), best: (f64, usize)) -> bool {
    key.0 < best.0 - LINEAR_TOL || (key.0 < best.0 + LINEAR_TOL && key.1 < best.1)
}

fn shortest_length(listed: &[f64], need: f64, trim: f64) -> Option<f64> {
    listed
        .iter()
        .copied()
        .filter(|l| need <= *l - 2.0 * trim + LINEAR_TOL)
        .fold(None, |acc: Option<f64>, l| {
            Some(match acc {
                Some(a) if a <= l => a,
                _ => l,
            })
        })
}

#[derive(Clone)]
struct BoardLayout {
    len: f64,
    parts: Vec<usize>,
}

fn finish_boards(
    mut boards: Vec<BoardLayout>,
    all: &[BPart],
    listed: &[f64],
    kerf: f64,
    trim: f64,
) -> Vec<BoardLayout> {
    for b in &mut boards {
        let need = board_need(&b.parts, all, kerf);
        if let Some(l) = shortest_length(listed, need, trim) {
            b.len = l;
        }
    }
    loop {
        let mut changed = false;
        // Join two boards when one board holds the parts of both and costs no more than the two
        // together. The joined board is the shortest length that may be bought and has the room;
        // if there is none, it is one of the two as it is.
        let mut i = 0;
        while i < boards.len() {
            let mut j = i + 1;
            while j < boards.len() {
                let ni = board_need(&boards[i].parts, all, kerf);
                let nj = board_need(&boards[j].parts, all, kerf);
                let combined = ni + kerf + nj;
                let budget = board_cost(boards[i].len) + board_cost(boards[j].len);
                let joined = shortest_length(listed, combined, trim)
                    .filter(|l| board_cost(*l) <= budget)
                    .or_else(|| {
                        [boards[i].len, boards[j].len]
                            .into_iter()
                            .filter(|l| combined <= *l - 2.0 * trim + LINEAR_TOL)
                            .min_by(|a, b| board_cost(*a).total_cmp(&board_cost(*b)))
                    });
                if let Some(l) = joined {
                    let other = boards.remove(j);
                    boards[i].parts.extend(other.parts);
                    boards[i].len = l;
                    changed = true;
                    continue;
                }
                j += 1;
            }
            i += 1;
        }
        // Split a board over 12 ft in two when that costs less by more than 1e-9.
        let mut i = 0;
        while i < boards.len() {
            if boards[i].len > PREFERRED_LENGTH + LINEAR_TOL {
                let board = boards[i].clone();
                let mut longest = 0;
                for (k, &pi) in board.parts.iter().enumerate() {
                    if all[pi].len > all[board.parts[longest]].len {
                        longest = k;
                    }
                }
                let first = all[board.parts[longest]];
                let mut others: Vec<usize> = board.parts.clone();
                others.remove(longest);
                let whole = board_cost(board.len);
                let mut best: Option<(f64, f64, Vec<usize>, Vec<usize>)> = None;
                for &l in listed {
                    if first.len > l - 2.0 * trim + LINEAR_TOL {
                        continue;
                    }
                    let available = l - 2.0 * trim;
                    let (_, sub) = fullest_search(all, &others, first.len, available, kerf);
                    let rest: Vec<usize> = others
                        .iter()
                        .copied()
                        .filter(|i| !sub.contains(i))
                        .collect();
                    if rest.is_empty() {
                        continue;
                    }
                    let rest_len = match shortest_length(listed, board_need(&rest, all, kerf), trim)
                    {
                        Some(l) => l,
                        None => continue,
                    };
                    let pair = board_cost(l) + board_cost(rest_len);
                    if pair < whole - 1e-9
                        && best.as_ref().is_none_or(|(bp, _, _, _)| pair < *bp - 1e-9)
                    {
                        let mut parts = vec![board.parts[longest]];
                        parts.extend(sub);
                        best = Some((pair, l, parts, rest));
                    }
                }
                if let Some((_, l, parts, rest)) = best {
                    let rest_len = shortest_length(listed, board_need(&rest, all, kerf), trim)
                        .expect("a length holds the rest");
                    boards[i] = BoardLayout { len: l, parts };
                    boards.push(BoardLayout {
                        len: rest_len,
                        parts: rest,
                    });
                    changed = true;
                }
            }
            i += 1;
        }
        if !changed {
            break;
        }
    }
    boards
}

fn first_fit_layout(
    all: &[BPart],
    open: &[BoardLayout],
    cand: &[usize],
    listed: &[f64],
    main: f64,
    kerf: f64,
    trim: f64,
) -> Vec<BoardLayout> {
    let mut boards: Vec<(f64, f64, Vec<usize>)> = open
        .iter()
        .map(|b| (b.len, board_need(&b.parts, all, kerf), b.parts.clone()))
        .collect();
    for &pi in cand {
        let part = all[pi];
        let open = boards
            .iter_mut()
            .find(|(len, need, _)| *need + kerf + part.len <= *len - 2.0 * trim + LINEAR_TOL);
        if let Some((_, need, parts)) = open {
            *need += kerf + part.len;
            parts.push(pi);
        } else if part.len <= main - 2.0 * trim + LINEAR_TOL {
            boards.push((main, part.len, vec![pi]));
        } else if let Some(l) = shortest_length(listed, part.len, trim) {
            boards.push((l, part.len, vec![pi]));
        }
    }
    boards
        .into_iter()
        .map(|(len, _, parts)| BoardLayout { len, parts })
        .collect()
}

struct Search<'a> {
    all: &'a [BPart],
    cand: &'a [usize],
    available: f64,
    kerf: f64,
    steps: usize,
    limit: usize,
    chosen: Vec<usize>,
    best: Vec<usize>,
    best_need: f64,
    stop: bool,
}

impl Search<'_> {
    fn dfs(&mut self, start: usize, need: f64) {
        let mut last: Option<f64> = None;
        let mut k = start;
        while k < self.cand.len() {
            if self.stop || self.steps >= self.limit {
                break;
            }
            let idx = self.cand[k];
            let len = self.all[idx].len;
            if let Some(prev) = last
                && same(len, prev)
            {
                k += 1;
                continue;
            }
            last = Some(len);
            self.steps += 1;
            let new_need = need + self.kerf + len;
            if new_need <= self.available + LINEAR_TOL {
                self.chosen.push(idx);
                if new_need > self.best_need {
                    self.best_need = new_need;
                    self.best = self.chosen.clone();
                }
                if self.available - new_need <= LINEAR_TOL {
                    self.stop = true;
                    self.chosen.pop();
                    return;
                }
                self.dfs(k + 1, new_need);
                self.chosen.pop();
                if self.stop {
                    return;
                }
            }
            k += 1;
        }
    }
}

fn fullest_search(
    all: &[BPart],
    cand: &[usize],
    used: f64,
    available: f64,
    kerf: f64,
) -> (f64, Vec<usize>) {
    let mut search = Search {
        all,
        cand,
        available,
        kerf,
        steps: 0,
        limit: 2000,
        chosen: Vec::new(),
        best: Vec::new(),
        best_need: used,
        stop: false,
    };
    search.dfs(0, used);
    (search.best_need, search.best)
}

fn fullest_fixed_layout(
    all: &[BPart],
    open: &[BoardLayout],
    cand: &[usize],
    listed: &[f64],
    main: f64,
    kerf: f64,
    trim: f64,
) -> Vec<BoardLayout> {
    let mut boards: Vec<BoardLayout> = open.to_vec();
    let mut remaining: Vec<usize> = cand.to_vec();
    let mut mark = vec![false; all.len()];
    // Fill each open board in turn with the set of parts that leaves the least over.
    for b in &mut boards {
        let available = b.len - 2.0 * trim;
        let used = board_need(&b.parts, all, kerf);
        let rest: Vec<usize> = remaining.iter().copied().filter(|i| !mark[*i]).collect();
        let (_, sub) = fullest_search(all, &rest, used, available, kerf);
        for &i in &sub {
            mark[i] = true;
        }
        b.parts.extend(sub);
    }
    // Go on with new boards of length `main` for the parts still left.
    while !remaining.is_empty() {
        remaining.retain(|i| !mark[*i]);
        if remaining.is_empty() {
            break;
        }
        let first_idx = remaining[0];
        let first = all[first_idx];
        let target = if first.len <= main - 2.0 * trim + LINEAR_TOL {
            main
        } else {
            shortest_length(listed, first.len, trim).unwrap_or(main)
        };
        let available = target - 2.0 * trim;
        let (_, mut sub) = fullest_search(all, &remaining[1..], first.len, available, kerf);
        let mut parts = vec![first_idx];
        parts.append(&mut sub);
        for &i in &parts {
            mark[i] = true;
        }
        boards.push(BoardLayout { len: target, parts });
    }
    boards
}

fn fullest_any_layout(
    all: &[BPart],
    open: &[BoardLayout],
    cand: &[usize],
    listed: &[f64],
    kerf: f64,
    trim: f64,
) -> Vec<BoardLayout> {
    let mut boards: Vec<BoardLayout> = open.to_vec();
    let mut remaining: Vec<usize> = cand.to_vec();
    let mut mark = vec![false; all.len()];
    // Fill each open board in turn with the set of parts that leaves the least over.
    for b in &mut boards {
        let available = b.len - 2.0 * trim;
        let used = board_need(&b.parts, all, kerf);
        let rest: Vec<usize> = remaining.iter().copied().filter(|i| !mark[*i]).collect();
        let (_, sub) = fullest_search(all, &rest, used, available, kerf);
        for &i in &sub {
            mark[i] = true;
        }
        b.parts.extend(sub);
    }
    // New boards, each of the length with the least board_cost / need.
    remaining.retain(|i| !mark[*i]);
    while !remaining.is_empty() {
        let first_idx = remaining[0];
        let first = all[first_idx];
        let mut best: Option<(f64, f64, f64, Vec<usize>)> = None;
        for &l in listed {
            if first.len > l - 2.0 * trim + LINEAR_TOL {
                continue;
            }
            let available = l - 2.0 * trim;
            let (need, sub) = fullest_search(all, &remaining[1..], first.len, available, kerf);
            let ratio = board_cost(l) / need;
            let better = match &best {
                None => true,
                Some((br, bn, bl, _)) => {
                    ratio < *br - 1e-12
                        || ((ratio - *br).abs() <= 1e-12
                            && (need > *bn + 1e-12 || ((need - *bn).abs() <= 1e-12 && l < *bl)))
                }
            };
            if better {
                best = Some((ratio, need, l, sub));
            }
        }
        let (_, _, l, sub) = best.unwrap();
        let mut parts = vec![first_idx];
        parts.extend(sub);
        for &i in &parts {
            mark[i] = true;
        }
        remaining.retain(|&i| !mark[i]);
        for &i in &parts {
            mark[i] = false;
        }
        boards.push(BoardLayout { len: l, parts });
    }
    boards
}

fn plan_boards(id: StockId, item: &StockItem, group: &[RowData], s: Settings) -> StockPlan {
    let width = match &item.kind {
        StockKind::Board { width, .. } => *width,
        StockKind::Sheet { .. } => unreachable!(),
    };
    let mut parts: Vec<BPart> = Vec::new();
    for r in group {
        for _ in 0..r.quantity {
            parts.push(BPart {
                row: r.row,
                len: r.along,
                across: r.across,
            });
        }
    }
    parts.sort_by(|a, b| b.len.total_cmp(&a.len));

    let listed: Vec<f64> = match &item.kind {
        StockKind::Board { lengths, .. } => lengths.clone(),
        StockKind::Sheet { .. } => unreachable!(),
    };

    let best_boards = if listed.is_empty() {
        let need: f64 = parts.iter().map(|p| p.len).sum::<f64>()
            + s.kerf * (parts.len().saturating_sub(1)) as f64;
        let all_parts: Vec<usize> = (0..parts.len()).collect();
        vec![BoardLayout {
            len: need + 2.0 * s.trim,
            parts: all_parts,
        }]
    } else {
        let (short, long): (Vec<f64>, Vec<f64>) = listed
            .iter()
            .copied()
            .partition(|l| *l <= FAIR_LENGTH + LINEAR_TOL);
        // The parts no short length holds go first, on the long lengths alone; the boards they
        // get are open for the rest.
        let mut needy = vec![false; parts.len()];
        for (i, p) in parts.iter().enumerate() {
            needy[i] = shortest_length(&short, p.len, s.trim).is_none();
        }
        let mut open: Vec<BoardLayout> = Vec::new();
        if !long.is_empty() && needy.iter().any(|&n| n) {
            let step1: Vec<usize> = (0..parts.len()).filter(|&i| needy[i]).collect();
            let mut best: Option<Vec<BoardLayout>> = None;
            let mut best_key = (f64::INFINITY, usize::MAX);
            for &main in &long {
                let cands = [
                    first_fit_layout(&parts, &[], &step1, &long, main, s.kerf, s.trim),
                    fullest_fixed_layout(&parts, &[], &step1, &long, main, s.kerf, s.trim),
                ];
                for c in cands {
                    let finished = finish_boards(c, &parts, &long, s.kerf, s.trim);
                    let key = cost_key(&finished);
                    if better_key(key, best_key) {
                        best_key = key;
                        best = Some(finished);
                    }
                }
            }
            let mut best = best.unwrap();
            best.sort_by(|a, b| b.len.total_cmp(&a.len));
            open = best;
        }
        let rest: Vec<usize> = (0..parts.len()).filter(|&i| !needy[i]).collect();
        let mut candidates: Vec<Vec<BoardLayout>> = Vec::new();
        for &main in &short {
            candidates.push(first_fit_layout(
                &parts, &open, &rest, &short, main, s.kerf, s.trim,
            ));
            candidates.push(fullest_fixed_layout(
                &parts, &open, &rest, &short, main, s.kerf, s.trim,
            ));
        }
        candidates.push(fullest_any_layout(
            &parts, &open, &rest, &short, s.kerf, s.trim,
        ));
        let mut best: Option<Vec<BoardLayout>> = None;
        let mut best_key = (f64::INFINITY, usize::MAX);
        for c in candidates {
            let finished = finish_boards(c, &parts, &short, s.kerf, s.trim);
            let key = cost_key(&finished);
            if better_key(key, best_key) {
                best_key = key;
                best = Some(finished);
            }
        }
        best.unwrap()
    };

    let mut boards = best_boards;
    boards.sort_by(|a, b| b.len.total_cmp(&a.len));
    let mut pieces = Vec::new();
    let mut bought = 0.0;
    let mut used = 0.0;
    for b in boards {
        let mut inds = b.parts;
        inds.sort_by(|&x, &y| {
            parts[y]
                .len
                .total_cmp(&parts[x].len)
                .then_with(|| x.cmp(&y))
        });
        let mut placed = Vec::new();
        let mut x = s.trim;
        for &pi in &inds {
            let p = parts[pi];
            placed.push(Placed {
                row: p.row,
                at: DVec2::new(x, 0.0),
                size: DVec2::new(p.len, p.across),
                turned: false,
            });
            x += p.len + s.kerf;
            used += p.len;
        }
        bought += b.len;
        pieces.push(Piece {
            size: DVec2::new(b.len, width),
            parts: placed,
        });
    }
    StockPlan {
        stock: id,
        pieces,
        bought,
        used,
    }
}

// ---- sheets ----

#[derive(Clone, Copy)]
enum PartOrder {
    Area,
    Longer,
    Shorter,
    Sum,
}

#[derive(Clone, Copy)]
enum BestRect {
    Area,
    Short,
    Long,
}

#[derive(Clone, Copy)]
enum SplitMode {
    AlongX,
    AlongY,
    Shorter,
    Longer,
}

#[derive(Clone, Copy)]
enum Dir {
    Best,
    Straight,
    Turned,
}

#[derive(Clone, Copy)]
struct SheetPart {
    row: usize,
    along: f64,
    across: f64,
}

#[derive(Clone, Copy)]
struct SRect {
    sheet: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Copy)]
struct Candidate {
    rect: usize,
    turned: bool,
    pw: f64,
    ph: f64,
    score: f64,
}

const MAX_CHECKS: usize = 20_000_000;

fn rect_score(r: &SRect, pw: f64, ph: f64, mode: BestRect) -> f64 {
    let rx = (r.w - pw).max(0.0);
    let ry = (r.h - ph).max(0.0);
    match mode {
        BestRect::Area => (r.w * r.h - pw * ph).max(0.0),
        BestRect::Short => rx.min(ry),
        BestRect::Long => rx.max(ry),
    }
}

fn scan_rects(
    rects: &[SRect],
    orientations: &[(bool, f64, f64)],
    mode: BestRect,
    checks: &mut usize,
) -> Result<Option<Candidate>, ()> {
    let mut best: Option<Candidate> = None;
    for (ri, r) in rects.iter().enumerate() {
        for &(turned, pw, ph) in orientations {
            *checks += 1;
            if *checks > MAX_CHECKS {
                return Err(());
            }
            if pw <= r.w + LINEAR_TOL && ph <= r.h + LINEAR_TOL {
                let score = rect_score(r, pw, ph, mode);
                if best.is_none_or(|b| score < b.score) {
                    best = Some(Candidate {
                        rect: ri,
                        turned,
                        pw,
                        ph,
                        score,
                    });
                }
            }
        }
    }
    Ok(best)
}

fn orientations(p: &SheetPart, item: &StockItem, usable: DVec2, dir: Dir) -> Vec<(bool, f64, f64)> {
    let straight = (false, p.along, p.across);
    let turned = (true, p.across, p.along);
    match item.grain {
        Grain::Length => vec![straight],
        Grain::Width => vec![turned],
        Grain::None => {
            let fs = p.along <= usable.x + LINEAR_TOL && p.across <= usable.y + LINEAR_TOL;
            let ft = p.across <= usable.x + LINEAR_TOL && p.along <= usable.y + LINEAR_TOL;
            match dir {
                Dir::Straight => {
                    if fs {
                        vec![straight]
                    } else {
                        vec![turned]
                    }
                }
                Dir::Turned => {
                    if ft {
                        vec![turned]
                    } else {
                        vec![straight]
                    }
                }
                Dir::Best => {
                    let mut v = Vec::new();
                    if fs {
                        v.push(straight);
                    }
                    if ft {
                        v.push(turned);
                    }
                    v
                }
            }
        }
    }
}

fn order_key(p: &SheetPart, order: PartOrder) -> f64 {
    match order {
        PartOrder::Area => p.along * p.across,
        PartOrder::Longer => p.along.max(p.across),
        PartOrder::Shorter => p.along.min(p.across),
        PartOrder::Sum => p.along + p.across,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_free_layout(
    parts: &[SheetPart],
    item: &StockItem,
    usable: DVec2,
    s: Settings,
    order: PartOrder,
    best_mode: BestRect,
    split_mode: SplitMode,
    dir: Dir,
    checks: &mut usize,
) -> Option<Vec<Vec<Placed>>> {
    let mut idxs: Vec<usize> = (0..parts.len()).collect();
    idxs.sort_by(|&a, &b| order_key(&parts[b], order).total_cmp(&order_key(&parts[a], order)));
    let mut rects: Vec<SRect> = Vec::new();
    let mut sheets: Vec<Vec<Placed>> = Vec::new();
    for &pi in &idxs {
        let p = parts[pi];
        let ors = orientations(&p, item, usable, dir);
        let found = scan_rects(&rects, &ors, best_mode, checks).ok()?;
        let cand = match found {
            Some(c) => c,
            None => {
                let sheet = sheets.len();
                sheets.push(Vec::new());
                rects.push(SRect {
                    sheet,
                    x: 0.0,
                    y: 0.0,
                    w: usable.x,
                    h: usable.y,
                });
                let ri = rects.len() - 1;
                let one = [SRect {
                    sheet,
                    x: 0.0,
                    y: 0.0,
                    w: usable.x,
                    h: usable.y,
                }];
                let picked = scan_rects(&one, &ors, best_mode, checks).ok()?;
                let Some(mut c) = picked else {
                    rects.pop();
                    sheets.pop();
                    return None;
                };
                c.rect = ri;
                c
            }
        };
        let r = rects[cand.rect];
        sheets[r.sheet].push(Placed {
            row: p.row,
            at: DVec2::new(s.trim + r.x, s.trim + r.y),
            size: DVec2::new(cand.pw, cand.ph),
            turned: cand.turned,
        });
        rects.swap_remove(cand.rect);
        let lx = r.w - cand.pw - s.kerf;
        let ly = r.h - cand.ph - s.kerf;
        let along_x = match split_mode {
            SplitMode::AlongX => true,
            SplitMode::AlongY => false,
            SplitMode::Shorter => lx <= ly,
            SplitMode::Longer => lx >= ly,
        };
        if along_x {
            if lx > 0.0 {
                rects.push(SRect {
                    sheet: r.sheet,
                    x: r.x + cand.pw + s.kerf,
                    y: r.y,
                    w: lx,
                    h: r.h,
                });
            }
            if ly > 0.0 {
                rects.push(SRect {
                    sheet: r.sheet,
                    x: r.x,
                    y: r.y + cand.ph + s.kerf,
                    w: cand.pw,
                    h: ly,
                });
            }
        } else {
            if lx > 0.0 {
                rects.push(SRect {
                    sheet: r.sheet,
                    x: r.x + cand.pw + s.kerf,
                    y: r.y,
                    w: lx,
                    h: cand.ph,
                });
            }
            if ly > 0.0 {
                rects.push(SRect {
                    sheet: r.sheet,
                    x: r.x,
                    y: r.y + cand.ph + s.kerf,
                    w: r.w,
                    h: ly,
                });
            }
        }
    }
    Some(sheets)
}

fn shelf_layout(
    parts: &[SheetPart],
    item: &StockItem,
    usable: DVec2,
    s: Settings,
) -> Vec<Vec<Placed>> {
    let room = usable + DVec2::splat(LINEAR_TOL);
    let mut oriented: Vec<(bool, f64, f64, usize)> = Vec::new();
    for p in parts {
        let (turned, w, h) = match item.grain {
            Grain::Length => (false, p.along, p.across),
            Grain::Width => (true, p.across, p.along),
            Grain::None => {
                if p.along <= room.x && p.across <= room.y {
                    (false, p.along, p.across)
                } else {
                    (true, p.across, p.along)
                }
            }
        };
        oriented.push((turned, w, h, p.row));
    }
    oriented.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| b.1.total_cmp(&a.1)));
    struct Shelf {
        sheet: usize,
        y: f64,
        height: f64,
        end: f64,
    }
    let mut shelves: Vec<Shelf> = Vec::new();
    let mut tops: Vec<f64> = Vec::new();
    let mut placed_sheets: Vec<Vec<Placed>> = Vec::new();
    for (turned, w, h, row) in oriented {
        if let Some(sh) = shelves
            .iter_mut()
            .find(|sh| sh.end + s.kerf + w <= room.x && h <= sh.height + LINEAR_TOL)
        {
            let x = sh.end + s.kerf;
            sh.end = x + w;
            placed_sheets[sh.sheet].push(Placed {
                row,
                at: DVec2::new(s.trim + x, s.trim + sh.y),
                size: DVec2::new(w, h),
                turned,
            });
        } else {
            let sheet = match tops.iter().position(|top| *top + h <= room.y) {
                Some(i) => i,
                None => {
                    tops.push(0.0);
                    placed_sheets.push(Vec::new());
                    tops.len() - 1
                }
            };
            let y = tops[sheet];
            tops[sheet] += h + s.kerf;
            placed_sheets[sheet].push(Placed {
                row,
                at: DVec2::new(s.trim, s.trim + y),
                size: DVec2::new(w, h),
                turned,
            });
            shelves.push(Shelf {
                sheet,
                y,
                height: h,
                end: w,
            });
        }
    }
    placed_sheets
}

fn plan_sheets(id: StockId, item: &StockItem, group: &[RowData], s: Settings) -> StockPlan {
    let (length, width) = match &item.kind {
        StockKind::Sheet { length, width } => (*length, *width),
        StockKind::Board { .. } => unreachable!(),
    };
    let usable = DVec2::new(length - 2.0 * s.trim, width - 2.0 * s.trim);
    let mut parts: Vec<SheetPart> = Vec::new();
    for r in group {
        for _ in 0..r.quantity {
            parts.push(SheetPart {
                row: r.row,
                along: r.along,
                across: r.across,
            });
        }
    }
    let mut best = shelf_layout(&parts, item, usable, s);
    let mut best_count = best.len();
    let parts_area: f64 = parts.iter().map(|p| p.along * p.across).sum();
    let usable_area = usable.x * usable.y;
    let lower = if usable_area > 0.0 {
        // Less a hair, or rounding asks for one sheet more than parts that fill theirs exactly.
        ((parts_area / usable_area - 1e-6).ceil() as usize).max(1)
    } else {
        usize::MAX
    };
    let mut checks = 0usize;
    if best_count > lower {
        let orders = [
            PartOrder::Area,
            PartOrder::Longer,
            PartOrder::Shorter,
            PartOrder::Sum,
        ];
        let bests = [BestRect::Area, BestRect::Short, BestRect::Long];
        let splits = [
            SplitMode::AlongX,
            SplitMode::AlongY,
            SplitMode::Shorter,
            SplitMode::Longer,
        ];
        let dirs: Vec<Dir> = match item.grain {
            Grain::None => vec![Dir::Best, Dir::Straight, Dir::Turned],
            _ => vec![Dir::Best],
        };
        'outer: for &order in &orders {
            for &bm in &bests {
                for &sp in &splits {
                    for &dir in &dirs {
                        if best_count <= lower {
                            break 'outer;
                        }
                        match build_free_layout(
                            &parts,
                            item,
                            usable,
                            s,
                            order,
                            bm,
                            sp,
                            dir,
                            &mut checks,
                        ) {
                            Some(layout) => {
                                if layout.len() < best_count {
                                    best_count = layout.len();
                                    best = layout;
                                }
                            }
                            // Out of steps: the best layout so far is the answer.
                            None => break 'outer,
                        }
                    }
                }
            }
        }
    }
    let mut bought = 0.0;
    let mut used = 0.0;
    let mut pieces = Vec::new();
    for mut sheet_parts in best {
        sheet_parts.sort_by(|a, b| {
            a.at.x
                .total_cmp(&b.at.x)
                .then_with(|| a.at.y.total_cmp(&b.at.y))
        });
        for p in &sheet_parts {
            used += p.size.x * p.size.y;
        }
        bought += length * width;
        pieces.push(Piece {
            size: DVec2::new(length, width),
            parts: sheet_parts,
        });
    }
    StockPlan {
        stock: id,
        pieces,
        bought,
        used,
    }
}

impl StockPlan {
    /// The part of the bought stock that isn't parts (offcuts, trim and kerf), from 0 to 1;
    /// 0 when nothing is bought.
    pub fn waste(&self) -> f64 {
        if self.bought <= 0.0 || !self.bought.is_finite() {
            0.0
        } else {
            (1.0 - self.used / self.bought).clamp(0.0, 1.0)
        }
    }

    /// The shopping list: each different piece size with how many there are, largest `x`
    /// first.
    pub fn to_buy(&self) -> Vec<(DVec2, usize)> {
        let mut out: Vec<(DVec2, usize)> = Vec::new();
        for p in &self.pieces {
            if let Some(e) = out.iter_mut().find(|(size, _)| *size == p.size) {
                e.1 += 1;
            } else {
                out.push((p.size, 1));
            }
        }
        out.sort_by(|a, b| {
            b.0.x
                .total_cmp(&a.0.x)
                .then_with(|| b.0.y.total_cmp(&a.0.y))
        });
        out
    }
}
