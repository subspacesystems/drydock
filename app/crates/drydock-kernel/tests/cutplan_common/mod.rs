// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Helpers for the cut layout tests: sample stock, the rules every plan keeps (`check`) and the
//! two simple layouts no plan may be worse than (`first_fit_cost`, `shelf_count`).
#![allow(dead_code)]

use drydock_kernel::cutlist::CutRow;
use drydock_kernel::cutplan::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::stock_items::*;
use glam::{DVec2, DVec3, Vec2Swizzles};

pub const IN: f64 = 0.0254;
/// `LINEAR_TOL` plus room for rounding.
const SLACK: f64 = LINEAR_TOL + 1e-9;

pub const LUMBER: StockId = StockId(3);
pub const PLY: StockId = StockId(5);

/// 1.5 x 3.5 in lumber sold in these lengths (inches).
pub fn lumber(lengths: &[f64]) -> StockItem {
    let mut item = StockItem::board("2x4", 1.5 * IN, 3.5 * IN);
    item.kind = StockKind::Board {
        width: 3.5 * IN,
        lengths: lengths.iter().map(|l| l * IN).collect(),
    };
    item
}

/// 3/4 in plywood, 96 x 48 in.
pub fn plywood(grain: Grain) -> StockItem {
    let mut item = StockItem::sheet("3/4 ply", 0.75 * IN, 96.0 * IN, 48.0 * IN);
    item.grain = grain;
    item
}

/// A row of `quantity` parts, sizes in meters in any order.
pub fn row_m(stock: Option<StockId>, mut size: [f64; 3], quantity: usize) -> CutRow {
    size.sort_by(|a, b| b.total_cmp(a));
    CutRow {
        name: "part".to_string(),
        material: None,
        size: DVec3::from_array(size),
        quantity,
        stock,
        oversize: false,
        ends: Default::default(),
    }
}

/// 2x4 parts this long (inches).
pub fn stick(length: f64, quantity: usize) -> CutRow {
    row_m(Some(LUMBER), [length * IN, 3.5 * IN, 1.5 * IN], quantity)
}

/// 3/4 in plywood parts of this size (inches).
pub fn panel(length: f64, width: f64, quantity: usize) -> CutRow {
    row_m(Some(PLY), [length * IN, width * IN, 0.75 * IN], quantity)
}

/// Allowances in inches.
pub fn allow(kerf: f64, trim: f64) -> Settings {
    Settings {
        kerf: kerf * IN,
        trim: trim * IN,
    }
}

/// Lays out `rows` on one stock item and checks the plan.
pub fn plan_one(rows: &[CutRow], id: StockId, item: &StockItem, settings: Settings) -> CutPlan {
    let stock = [(id, item)];
    let plan = cut_plan(rows, &stock, settings);
    check(rows, &stock, settings, &plan);
    plan
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= LINEAR_TOL
}

/// A part's extents for an item: along its length, across it, and through the thickness.
pub fn extents(size: DVec3, item: &StockItem) -> [f64; 3] {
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

/// The largest board or the sheet.
fn largest(item: &StockItem) -> DVec2 {
    match &item.kind {
        StockKind::Board { width, lengths } => {
            let longest = lengths.iter().copied().fold(0.0, f64::max);
            let longest = if lengths.is_empty() {
                f64::INFINITY
            } else {
                longest
            };
            DVec2::new(longest, *width)
        }
        StockKind::Sheet { length, width } => DVec2::new(*length, *width),
    }
}

/// The strip trimmed off each end in `x` and in `y`.
fn trims(item: &StockItem, settings: Settings) -> DVec2 {
    match item.kind {
        StockKind::Board { .. } => DVec2::new(settings.trim, 0.0),
        StockKind::Sheet { .. } => DVec2::splat(settings.trim),
    }
}

/// Why the row's parts have no place, `None` when they do.
pub fn expected_reason(row: &CutRow, item: Option<&StockItem>, s: Settings) -> Option<Reason> {
    let Some(item) = item else {
        return Some(Reason::NoStock);
    };
    let [along, across, through] = extents(row.size, item);
    let whole = largest(item);
    let trimmed = whole - 2.0 * trims(item, s);
    let fits = |x: f64, y: f64, room: DVec2| x <= room.x + LINEAR_TOL && y <= room.y + LINEAR_TOL;
    let sheet = matches!(item.kind, StockKind::Sheet { .. });
    let straight = |room| fits(along, across, room);
    let turned = |room| sheet && fits(across, along, room);
    let (allowed, against): (&dyn Fn(DVec2) -> bool, &dyn Fn(DVec2) -> bool) =
        match (sheet, item.grain) {
            (false, _) | (true, Grain::Length) => (&straight, &turned),
            (true, Grain::Width) => (&turned, &straight),
            (true, Grain::None) => (&|room| straight(room) || turned(room), &|_| false),
        };
    if through > item.thickness + LINEAR_TOL {
        Some(Reason::TooThick)
    } else if allowed(trimmed) {
        None
    } else if against(trimmed) {
        Some(Reason::AgainstGrain)
    } else if allowed(whole) {
        Some(Reason::NoRoomAfterTrim)
    } else {
        Some(Reason::TooBig)
    }
}

/// Panics unless `plan` keeps every rule of `docs/specs/m20-cutplan-kernel.md` that isn't about
/// how good the layout is.
pub fn check(rows: &[CutRow], stock: &[(StockId, &StockItem)], s: Settings, plan: &CutPlan) {
    let find = |id: StockId| stock.iter().find(|(i, _)| *i == id).map(|(_, item)| *item);

    // Every part is placed once or its row is listed with the right reason.
    let mut placed = vec![0; rows.len()];
    for part in plan
        .stock
        .iter()
        .flat_map(|p| &p.pieces)
        .flat_map(|p| &p.parts)
    {
        placed[part.row] += 1;
    }
    let mut unplaced = Vec::new();
    let mut order: Vec<StockId> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let reason = expected_reason(row, row.stock.and_then(find), s);
        if row.quantity == 0 {
            assert_eq!(placed[i], 0);
        } else if let Some(reason) = reason {
            assert_eq!(placed[i], 0, "row {i} should be unplaced: {reason:?}");
            unplaced.push(Unplaced {
                row: i,
                quantity: row.quantity,
                reason,
            });
        } else {
            assert_eq!(placed[i], row.quantity, "row {i}");
            let id = row.stock.unwrap();
            if !order.contains(&id) {
                order.push(id);
            }
        }
    }
    assert_eq!(plan.unplaced, unplaced);
    let ids: Vec<StockId> = plan.stock.iter().map(|p| p.stock).collect();
    assert_eq!(ids, order, "stock items in the order the rows use them");

    for stock_plan in &plan.stock {
        check_stock_plan(rows, find(stock_plan.stock).unwrap(), s, stock_plan);
    }
}

fn check_stock_plan(rows: &[CutRow], item: &StockItem, s: Settings, plan: &StockPlan) {
    let trim = trims(item, s);
    let (mut bought, mut used) = (0.0, 0.0);
    for piece in &plan.pieces {
        assert!(!piece.parts.is_empty(), "a board or sheet with no part");
        match &item.kind {
            StockKind::Board { width, lengths } => {
                assert_eq!(piece.size.y, *width);
                assert!(lengths.is_empty() || lengths.contains(&piece.size.x));
                bought += piece.size.x;
            }
            StockKind::Sheet { length, width } => {
                assert_eq!(piece.size, DVec2::new(*length, *width));
                bought += length * width;
            }
        }
        for part in &piece.parts {
            assert!(rows[part.row].stock == Some(plan.stock));
            let [along, across, _] = extents(rows[part.row].size, item);
            let size = if part.turned {
                DVec2::new(across, along)
            } else {
                DVec2::new(along, across)
            };
            assert!(
                (part.size - size).abs().max_element() <= 1e-12,
                "{part:?}, expected size {size}"
            );
            let end = piece.size - trim;
            let far = part.at + part.size;
            assert!(
                part.at.cmpge(trim - DVec2::splat(1e-9)).all()
                    && far.cmple(end + DVec2::splat(SLACK)).all(),
                "{part:?} leaves the trimmed piece of {}",
                piece.size
            );
            match item.kind {
                StockKind::Board { .. } => {
                    assert_eq!(part.at.y, 0.0);
                    assert!(!part.turned);
                    used += part.size.x;
                }
                StockKind::Sheet { .. } => {
                    match item.grain {
                        Grain::Length => assert!(!part.turned),
                        Grain::Width => assert!(part.turned),
                        Grain::None => {}
                    }
                    used += part.size.x * part.size.y;
                }
            }
        }
        for (i, a) in piece.parts.iter().enumerate() {
            for b in &piece.parts[i + 1..] {
                assert!(
                    (a.at.x, a.at.y) <= (b.at.x, b.at.y),
                    "parts in order of position: {a:?} before {b:?}"
                );
                let gap = (b.at - a.at - a.size).max(a.at - b.at - b.size);
                let gap = match item.kind {
                    StockKind::Board { .. } => gap.x,
                    StockKind::Sheet { .. } => gap.max_element(),
                };
                assert!(gap >= s.kerf - SLACK, "{a:?} and {b:?} are {gap} apart");
            }
        }
        assert!(
            separable(&piece.parts, s.kerf),
            "no edge-to-edge cuts free every part: {piece:#?}"
        );
    }
    if let StockKind::Board { lengths, .. } = &item.kind {
        assert!(plan.pieces.is_sorted_by(|a, b| a.size.x >= b.size.x));
        if lengths.is_empty() {
            assert_eq!(plan.pieces.len(), 1, "one board of the length needed");
            let need: f64 = used + s.kerf * (plan.pieces[0].parts.len() - 1) as f64;
            assert!((plan.pieces[0].size.x - need - 2.0 * s.trim).abs() <= 1e-9);
        }
    }
    assert!((plan.bought - bought).abs() <= 1e-9 * bought.max(1.0));
    assert!((plan.used - used).abs() <= 1e-9 * used.max(1.0));
    assert!((plan.waste() - (1.0 - used / bought).max(0.0)).abs() <= 1e-9);

    let list = plan.to_buy();
    assert!(list.is_sorted_by(|a, b| a.0.x > b.0.x));
    for (size, count) in &list {
        let same = plan.pieces.iter().filter(|p| p.size == *size).count();
        assert_eq!(same, *count);
    }
    assert_eq!(
        list.iter().map(|(_, n)| n).sum::<usize>(),
        plan.pieces.len()
    );
}

/// Whether straight cuts, each right across what is left, can free every part.
pub fn separable(parts: &[Placed], kerf: f64) -> bool {
    if parts.len() <= 1 {
        return true;
    }
    for axis in 0..2 {
        let mut sorted = parts.to_vec();
        sorted.sort_by(|a, b| a.at[axis].total_cmp(&b.at[axis]));
        let mut end = f64::NEG_INFINITY;
        for i in 0..sorted.len() {
            if i > 0 && sorted[i].at[axis] - end >= kerf - SLACK {
                return separable(&sorted[..i], kerf) && separable(&sorted[i..], kerf);
            }
            end = end.max(sorted[i].at[axis] + sorted[i].size[axis]);
        }
    }
    false
}

/// The extents (along, across) of every part the plan placed.
fn placed_parts(rows: &[CutRow], item: &StockItem, plan: &StockPlan) -> Vec<DVec2> {
    let parts = plan.pieces.iter().flat_map(|p| &p.parts);
    parts
        .map(|p| {
            let [along, across, _] = extents(rows[p.row].size, item);
            DVec2::new(along, across)
        })
        .collect()
}

/// The longest board that costs its length (12 ft), and the longest one bought for parts that
/// a shorter one holds (16 ft).
const BEST: f64 = 144.0 * IN;
const FAIR: f64 = 192.0 * IN;

/// What a board of this length costs (`docs/specs/m20-cutplan-lengths.md`).
pub fn cost(length: f64) -> f64 {
    if length <= BEST + LINEAR_TOL {
        length
    } else {
        1.1 * length
    }
}

/// What the plan's boards cost together.
pub fn plan_cost(plan: &StockPlan) -> f64 {
    plan.pieces.iter().map(|p| cost(p.size.x)).sum()
}

/// The item's lengths up to 16 ft, and those over it.
fn short_and_long(item: &StockItem) -> (Vec<f64>, Vec<f64>) {
    let StockKind::Board { lengths, .. } = &item.kind else {
        panic!("not a board");
    };
    lengths.iter().partition(|l| **l <= FAIR + LINEAR_TOL)
}

/// The shortest of `lengths` with room for `need`, infinite when none has.
fn shortest(lengths: &[f64], need: f64, s: Settings) -> f64 {
    let fits = lengths
        .iter()
        .filter(|l| need <= **l - 2.0 * s.trim + LINEAR_TOL);
    fits.copied().fold(f64::INFINITY, f64::min)
}

/// The room these part lengths take on one board.
fn need_of(parts: &[f64], s: Settings) -> f64 {
    parts.iter().sum::<f64>() + s.kerf * parts.len().saturating_sub(1) as f64
}

/// The lengths of the parts on a board that satisfy `keep`.
fn part_lengths(piece: &Piece, keep: impl Fn(f64) -> bool) -> Vec<f64> {
    let all = piece.parts.iter().map(|p| p.size.x);
    all.filter(|x| keep(*x)).collect()
}

/// What first fit costs, longest part first: each part goes on the first of the `open` boards
/// (length, length needed so far) with room, else on a new one of length `main`, or the shortest
/// of `lengths` that holds it. New boards are cut down to the shortest length that will do.
fn first_fit(
    open: &[(f64, f64)],
    mut parts: Vec<f64>,
    lengths: &[f64],
    s: Settings,
    main: f64,
) -> f64 {
    parts.sort_by(|a, b| b.total_cmp(a));
    let mut boards = open.to_vec();
    for part in parts {
        let found = boards
            .iter_mut()
            .find(|(l, need)| *need + s.kerf + part <= *l - 2.0 * s.trim + LINEAR_TOL);
        if let Some((_, need)) = found {
            *need += s.kerf + part;
        } else if part <= main - 2.0 * s.trim + LINEAR_TOL {
            boards.push((main, part));
        } else {
            boards.push((shortest(lengths, part, s), part));
        }
    }
    let (old, new) = boards.split_at(open.len());
    let old: f64 = old.iter().map(|(l, _)| cost(*l)).sum();
    let new: f64 = new
        .iter()
        .map(|(_, need)| cost(shortest(lengths, *need, s)))
        .sum();
    old + new
}

/// Panics unless boards over 16 ft are bought only for parts no shorter length holds, no longer
/// than those parts need, and at no more than first fit costs for them.
pub fn check_long_boards(item: &StockItem, s: Settings, plan: &StockPlan) {
    let (short, long) = short_and_long(item);
    let needy = |x: f64| shortest(&short, x, s).is_infinite();
    let (mut parts, mut spent) = (Vec::new(), 0.0);
    for piece in plan.pieces.iter().filter(|p| p.size.x > FAIR + LINEAR_TOL) {
        let mine = part_lengths(piece, needy);
        assert!(!mine.is_empty(), "no part needs this long board: {piece:?}");
        assert_eq!(
            piece.size.x,
            shortest(&long, need_of(&mine, s), s),
            "longer than the parts that need it: {piece:?}"
        );
        parts.extend(mine);
        spent += cost(piece.size.x);
    }
    for main in &long {
        let simple = first_fit(&[], parts.clone(), &long, s, *main);
        assert!(
            spent <= simple + 1e-9,
            "long boards cost {spent} but first fit with {main} only {simple}"
        );
    }
}

/// The cost of the spec's first-fit layout for each listed length up to 16 ft, with the plan's
/// longer boards open from the start.
pub fn first_fit_costs(item: &StockItem, s: Settings, plan: &StockPlan) -> Vec<(f64, f64)> {
    let (short, _) = short_and_long(item);
    let needy = |x: f64| shortest(&short, x, s).is_infinite();
    let open: Vec<(f64, f64)> = plan
        .pieces
        .iter()
        .filter(|p| p.size.x > FAIR + LINEAR_TOL)
        .map(|p| (p.size.x, need_of(&part_lengths(p, needy), s)))
        .collect();
    let pieces = plan.pieces.iter();
    let rest: Vec<f64> = pieces
        .flat_map(|p| part_lengths(p, |x| !needy(x)))
        .collect();
    let costs = short.iter().map(|main| {
        let cost = first_fit(&open, rest.clone(), &short, s, *main);
        (*main, cost)
    });
    costs.collect()
}

/// Two boards of the plan that one board could replace for less: a listed length up to 16 ft, or
/// the longer of the two as it is.
pub fn joinable(item: &StockItem, s: Settings, plan: &StockPlan) -> Option<(usize, usize)> {
    let (short, _) = short_and_long(item);
    let need = |p: &Piece| need_of(&part_lengths(p, |_| true), s);
    for (i, a) in plan.pieces.iter().enumerate() {
        for (j, b) in plan.pieces.iter().enumerate().skip(i + 1) {
            let need = need(a) + s.kerf + need(b);
            let one = short.iter().chain([&a.size.x, &b.size.x]).any(|l| {
                // A hair inside the tolerance, so rounding decides nothing.
                need <= *l - 2.0 * s.trim + 0.5 * LINEAR_TOL
                    && cost(*l) <= cost(a.size.x) + cost(b.size.x) - 1e-9
            });
            if one {
                return Some((i, j));
            }
        }
    }
    None
}

/// A board between 12 and 16 ft whose parts two listed lengths would hold for less, and those
/// two lengths. Boards of more than 10 parts are not looked at.
pub fn splittable(item: &StockItem, s: Settings, plan: &StockPlan) -> Option<(usize, f64, f64)> {
    let (short, _) = short_and_long(item);
    for (i, piece) in plan.pieces.iter().enumerate() {
        let parts = part_lengths(piece, |_| true);
        let length = piece.size.x;
        if length <= BEST + LINEAR_TOL || length > FAIR + LINEAR_TOL || parts.len() > 10 {
            continue;
        }
        for set in 1..(1usize << parts.len()) - 1 {
            let side = |bit: usize| {
                let mine = parts.iter().enumerate();
                let mine = mine.filter(|(k, _)| set >> k & 1 == bit).map(|(_, x)| *x);
                shortest(&short, need_of(&mine.collect::<Vec<_>>(), s), s)
            };
            let (a, b) = (side(1), side(0));
            if cost(a) + cost(b) < cost(length) - 1e-6 {
                return Some((i, a, b));
            }
        }
    }
    None
}

/// The spec's shelf layout: how many sheets it takes.
pub fn shelf_count(rows: &[CutRow], item: &StockItem, s: Settings, plan: &StockPlan) -> usize {
    let room = largest(item) - 2.0 * trims(item, s) + DVec2::splat(LINEAR_TOL);
    let mut parts: Vec<DVec2> = placed_parts(rows, item, plan)
        .into_iter()
        .map(|p| match item.grain {
            Grain::Length => p,
            Grain::Width => p.yx(),
            Grain::None if p.cmple(room).all() => p,
            Grain::None => p.yx(),
        })
        .collect();
    parts.sort_by(|a, b| b.y.total_cmp(&a.y).then(b.x.total_cmp(&a.x)));
    // Each shelf's height and the end of its last part.
    let mut shelves: Vec<(f64, f64)> = Vec::new();
    // Where the next shelf of each sheet starts.
    let mut tops: Vec<f64> = Vec::new();
    for part in parts {
        if let Some((_, end)) = shelves
            .iter_mut()
            .find(|(height, end)| end + s.kerf + part.x <= room.x && part.y <= height + LINEAR_TOL)
        {
            *end += s.kerf + part.x;
            continue;
        }
        let sheet = match tops.iter().position(|top| top + part.y <= room.y) {
            Some(sheet) => sheet,
            None => {
                tops.push(0.0);
                tops.len() - 1
            }
        };
        tops[sheet] += part.y + s.kerf;
        shelves.push((part.y, part.x));
    }
    tops.len()
}
