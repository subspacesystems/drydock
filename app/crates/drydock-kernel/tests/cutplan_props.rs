// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Rules every cut layout keeps, on random cut lists (`docs/specs/m20-cutplan-kernel.md`; for
//! which board lengths to buy, `docs/specs/m20-cutplan-lengths.md`).

mod cutplan_common;
use cutplan_common::*;

use drydock_kernel::cutlist::CutRow;
use drydock_kernel::cutplan::*;
use drydock_kernel::stock_items::*;
use proptest::prelude::*;

const THICK: f64 = 0.02;

fn lengths() -> impl Strategy<Value = Vec<f64>> {
    prop::collection::vec((4u32..=24).prop_map(|n| n as f64 * 0.25), 0..4)
}

fn board() -> impl Strategy<Value = StockItem> {
    (lengths(), 2u32..=20).prop_map(|(lengths, width)| {
        let width = width as f64 * 0.01;
        let mut item = StockItem::board("board", THICK, width);
        item.kind = StockKind::Board { width, lengths };
        item
    })
}

fn sheet() -> impl Strategy<Value = StockItem> {
    let grain = prop_oneof![Just(Grain::Length), Just(Grain::Width), Just(Grain::None)];
    (4u32..=25, 4u32..=25, grain).prop_map(|(l, w, grain)| {
        let mut item = StockItem::sheet("sheet", THICK, l as f64 * 0.1, w as f64 * 0.1);
        item.grain = grain;
        item
    })
}

fn settings() -> impl Strategy<Value = Settings> {
    let kerf = prop_oneof![Just(0.0), Just(0.003), Just(0.01)];
    let trim = prop_oneof![Just(0.0), Just(0.005), Just(0.05)];
    (kerf, trim).prop_map(|(kerf, trim)| Settings { kerf, trim })
}

fn thickness() -> impl Strategy<Value = f64> {
    prop_oneof![8 => Just(THICK), 1 => Just(0.012), 1 => Just(0.03)]
}

/// Rows for `id`, some with a thickness that needs planing or doesn't fit.
fn rows_of(
    id: StockId,
    length: std::ops::RangeInclusive<u32>,
    width: std::ops::RangeInclusive<u32>,
) -> impl Strategy<Value = Vec<CutRow>> {
    let row = (length, width, thickness(), 1usize..=6)
        .prop_map(move |(l, w, t, q)| row_m(Some(id), [l as f64 * 0.01, w as f64 * 0.01, t], q));
    prop::collection::vec(row, 0..10)
}

fn sticks() -> impl Strategy<Value = Vec<CutRow>> {
    rows_of(LUMBER, 1..=400, 1..=12)
}

fn panels() -> impl Strategy<Value = Vec<CutRow>> {
    rows_of(PLY, 5..=150, 1..=100)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn board_plans_keep_the_rules(rows in sticks(), item in board(), s in settings()) {
        let plan = plan_one(&rows, LUMBER, &item, s);
        prop_assert_eq!(&plan, &plan_one(&rows, LUMBER, &item, s));
        let StockKind::Board { lengths, .. } = &item.kind else { unreachable!() };
        if lengths.is_empty() {
            return Ok(());
        }
        for stock in &plan.stock {
            check_long_boards(&item, s, stock);
            let spent = plan_cost(stock);
            for (main, simple) in first_fit_costs(&item, s, stock) {
                prop_assert!(
                    spent <= simple + 1e-9,
                    "boards cost {spent} but first fit with {main} only {simple}"
                );
            }
            prop_assert_eq!(joinable(&item, s, stock), None);
            prop_assert_eq!(splittable(&item, s, stock), None);
        }
    }

    #[test]
    fn sheet_plans_keep_the_rules(rows in panels(), item in sheet(), s in settings()) {
        let plan = plan_one(&rows, PLY, &item, s);
        prop_assert_eq!(&plan, &plan_one(&rows, PLY, &item, s));
        for stock in &plan.stock {
            let simple = shelf_count(&rows, &item, s, stock);
            prop_assert!(
                stock.pieces.len() <= simple,
                "{} sheets but shelves need only {simple}",
                stock.pieces.len()
            );
        }
    }

    #[test]
    fn mixed_lists_keep_the_rules(
        sticks in sticks(),
        panels in panels(),
        wood in board(),
        ply in sheet(),
        s in settings(),
        lost in prop::collection::vec(any::<(bool, bool)>(), 20),
    ) {
        // Boards and sheets in turn, some rows with no stock item or a missing one.
        let mut rows: Vec<CutRow> = Vec::new();
        let (mut a, mut b) = (sticks.into_iter(), panels.into_iter());
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                break;
            }
            rows.extend(x);
            rows.extend(y);
        }
        for (row, lost) in rows.iter_mut().zip(lost) {
            match lost {
                (true, true) => row.stock = None,
                (true, false) => row.stock = Some(StockId(99)),
                _ => {}
            }
        }
        let stock = [(LUMBER, &wood), (PLY, &ply)];
        let plan = cut_plan(&rows, &stock, s);
        check(&rows, &stock, s, &plan);
    }
}
