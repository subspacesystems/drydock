// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Cut layouts whose best answer is known by hand (`docs/specs/m20-cutplan-kernel.md`; for which
//! board lengths to buy, `docs/specs/m20-cutplan-lengths.md`).

mod cutplan_common;
use cutplan_common::*;

use drydock_kernel::cutplan::*;
use drydock_kernel::stock_items::*;
use glam::DVec2;

/// The board lengths bought, in whole inches, longest first.
fn boards(plan: &CutPlan) -> Vec<i64> {
    assert_eq!(plan.stock.len(), 1, "{plan:?}");
    let pieces = &plan.stock[0].pieces;
    pieces
        .iter()
        .map(|p| (p.size.x / IN).round() as i64)
        .collect()
}

fn sheets(plan: &CutPlan) -> usize {
    assert_eq!(plan.stock.len(), 1, "{plan:?}");
    plan.stock[0].pieces.len()
}

fn reasons(plan: &CutPlan) -> Vec<(usize, usize, Reason)> {
    let list = plan.unplaced.iter();
    list.map(|u| (u.row, u.quantity, u.reason)).collect()
}

// ---- nothing to do ----

#[test]
fn no_rows_give_an_empty_plan() {
    let item = lumber(&[96.0]);
    assert_eq!(
        cut_plan(&[], &[(LUMBER, &item)], allow(0.125, 0.0)),
        CutPlan::default()
    );
    // Neither does a row of no parts.
    let plan = plan_one(&[stick(20.0, 0)], LUMBER, &item, allow(0.125, 0.0));
    assert_eq!(plan, CutPlan::default());
}

#[test]
fn waste_of_nothing_is_zero() {
    let plan = StockPlan {
        stock: PLY,
        pieces: Vec::new(),
        bought: 0.0,
        used: 0.0,
    };
    assert_eq!(plan.waste(), 0.0);
    assert_eq!(plan.to_buy(), Vec::new());
}

// ---- boards ----

#[test]
fn a_part_as_long_as_the_board_fits_without_trim() {
    let item = lumber(&[96.0]);
    let plan = plan_one(&[stick(96.0, 2)], LUMBER, &item, allow(0.125, 0.0));
    assert_eq!(boards(&plan), [96, 96]);
    assert_eq!(plan.stock[0].waste(), 0.0);
    // Nor does a hair more, within the model's tolerance.
    let long = row_m(Some(LUMBER), [96.0 * IN + 5e-6, 3.5 * IN, 1.5 * IN], 1);
    assert_eq!(
        boards(&plan_one(&[long], LUMBER, &item, allow(0.125, 0.0))),
        [96]
    );
}

#[test]
fn kerf_is_only_between_parts() {
    let item = lumber(&[96.0]);
    // 2 x 47.9375 + 0.125 = 96.
    let plan = plan_one(&[stick(47.9375, 2)], LUMBER, &item, allow(0.125, 0.0));
    assert_eq!(boards(&plan), [96]);
    let parts = &plan.stock[0].pieces[0].parts;
    assert_eq!(parts[0].at, DVec2::ZERO);
    assert!((parts[1].at.x - 48.0625 * IN).abs() < 1e-9);
    // 2 x 48 + 0.125 is too much for one.
    let plan = plan_one(&[stick(48.0, 2)], LUMBER, &item, allow(0.125, 0.0));
    assert_eq!(boards(&plan), [96, 96]);
}

#[test]
fn trim_comes_off_both_ends_but_not_the_long_edges() {
    let item = lumber(&[96.0]);
    let plan = plan_one(&[stick(94.0, 1)], LUMBER, &item, allow(0.125, 1.0));
    let part = plan.stock[0].pieces[0].parts[0];
    assert!((part.at - DVec2::new(IN, 0.0)).length() < 1e-9);
    let plan = plan_one(&[stick(94.5, 3)], LUMBER, &item, allow(0.125, 1.0));
    assert_eq!(reasons(&plan), [(0, 3, Reason::NoRoomAfterTrim)]);
    assert!(plan.stock.is_empty());
}

#[test]
fn the_mix_of_lengths_buys_the_least() {
    // Listed out of order and twice: neither matters.
    let item = lumber(&[120.0, 96.0, 120.0]);
    // One 10 ft board, not two of 8 ft.
    let plan = plan_one(&[stick(48.0, 2)], LUMBER, &item, allow(0.125, 0.0));
    assert_eq!(boards(&plan), [120]);
    // 60 + 60 on one, 60 + 36 on the other: no waste.
    let rows = [stick(60.0, 3), stick(36.0, 1)];
    let plan = plan_one(&rows, LUMBER, &item, allow(0.0, 0.0));
    assert_eq!(boards(&plan), [120, 96]);
    assert!(plan.stock[0].waste().abs() < 1e-9);
    // A short part doesn't need the long board.
    let plan = plan_one(&[stick(20.0, 1)], LUMBER, &item, allow(0.125, 0.0));
    assert_eq!(boards(&plan), [96]);
    let list = plan.stock[0].to_buy();
    assert_eq!(list, [(DVec2::new(96.0 * IN, 3.5 * IN), 1)]);
}

#[test]
fn boards_are_filled_better_than_first_fit() {
    // First fit, longest first: 60 + 48, 36 + 36 + 36, and a third board for the 24.
    // Two full boards do it: 60 + 36 + 24 and 48 + 36 + 36.
    let rows = [
        stick(60.0, 1),
        stick(48.0, 1),
        stick(36.0, 3),
        stick(24.0, 1),
    ];
    let plan = plan_one(&rows, LUMBER, &lumber(&[120.0]), allow(0.0, 0.0));
    assert_eq!(boards(&plan), [120, 120]);
}

#[test]
fn equal_totals_take_the_fewest_boards() {
    // Three 8 ft boards or two of 12 ft: 24 ft either way.
    let rows = [stick(48.0, 6)];
    let plan = plan_one(&rows, LUMBER, &lumber(&[96.0, 144.0]), allow(0.0, 0.0));
    assert_eq!(boards(&plan), [144, 144]);
}

// ---- which board lengths to buy ----

/// 8, 10, 12, 14 and 16 ft.
const YARD: [f64; 5] = [96.0, 120.0, 144.0, 168.0, 192.0];

/// The boards bought for `rows` with a 1/8 in kerf and no trim.
fn buy(rows: &[drydock_kernel::cutlist::CutRow], lengths: &[f64]) -> Vec<i64> {
    let plan = plan_one(rows, LUMBER, &lumber(lengths), allow(0.125, 0.0));
    boards(&plan)
}

#[test]
fn studs_come_from_short_boards() {
    // Two of them on a 16 ft board leave less over, but cost more than two 8 ft boards.
    assert_eq!(buy(&[stick(92.0, 6)], &YARD), [96; 6]);
    // Not even when nothing at all is left over of the 16 ft one.
    let plan = plan_one(
        &[stick(96.0, 2)],
        LUMBER,
        &lumber(&[96.0, 192.0]),
        allow(0.0, 0.0),
    );
    assert_eq!(boards(&plan), [96, 96]);
}

#[test]
fn a_longer_board_is_bought_when_it_saves_a_tenth() {
    // Two 80 in parts: 14 ft x 1.1 = 15.4 against two of 8 ft.
    let rows = [stick(92.0, 6), stick(80.0, 4)];
    assert_eq!(buy(&rows, &YARD), [168, 168, 96, 96, 96, 96, 96, 96]);
    // Three 63 in parts: 16 ft x 1.1 = 17.6 against three of 8 ft.
    assert_eq!(buy(&[stick(63.0, 3)], &[96.0, 192.0]), [192]);
    // 100 + 80 in: 17.6 against 10 + 8.
    assert_eq!(buy(&[stick(100.0, 1), stick(80.0, 1)], &YARD), [192]);
}

#[test]
fn a_long_board_is_split_when_two_short_ones_cost_less() {
    // 57 + 57 + 32 + 32 fills a 16 ft board well; two of 57 + 32 on 8 ft cost less.
    let rows = [stick(57.0, 4), stick(32.0, 2)];
    assert_eq!(buy(&rows, &YARD), [120, 96, 96]);
}

#[test]
fn a_part_over_12_ft_takes_the_board_it_needs() {
    assert_eq!(buy(&[stick(168.0, 1)], &YARD), [168]);
    assert_eq!(
        buy(&[stick(160.0, 1), stick(92.0, 2)], &YARD),
        [168, 96, 96]
    );
}

#[test]
fn boards_over_16_ft_are_only_for_parts_that_need_them() {
    let lengths = [96.0, 120.0, 144.0, 168.0, 192.0, 240.0, 288.0];
    assert_eq!(buy(&[stick(204.0, 1)], &lengths), [240]);
    assert_eq!(
        buy(&[stick(204.0, 1), stick(92.0, 3)], &lengths),
        [240, 96, 96, 96]
    );
    // What is left of it is used,
    assert_eq!(buy(&[stick(204.0, 1), stick(30.0, 1)], &lengths), [240]);
    // but it isn't made longer to hold more.
    assert_eq!(buy(&[stick(204.0, 1), stick(40.0, 1)], &lengths), [240, 96]);
    // Five 57 in parts fill a 24 ft board; no part needs one.
    let long = buy(&[stick(57.0, 5)], &lengths);
    assert!(long.iter().all(|l| *l <= 192), "{long:?}");
}

#[test]
fn a_part_with_no_room_after_the_trim_needs_the_longer_board() {
    let item = lumber(&[192.0, 240.0]);
    let plan = plan_one(&[stick(192.0, 1)], LUMBER, &item, allow(0.125, 0.0));
    assert_eq!(boards(&plan), [192]);
    let plan = plan_one(&[stick(192.0, 1)], LUMBER, &item, allow(0.125, 0.5));
    assert_eq!(boards(&plan), [240]);
}

#[test]
fn an_item_sold_only_in_long_boards_still_gets_a_layout() {
    // 20 ft and 24 ft: two parts of 100 in fit either.
    assert_eq!(buy(&[stick(100.0, 4)], &[288.0, 240.0]), [240, 240]);
}

#[test]
fn an_item_with_no_lengths_gives_one_board_of_the_length_needed() {
    let rows = [stick(200.0, 2), stick(30.0, 1)];
    let plan = plan_one(&rows, LUMBER, &lumber(&[]), allow(0.125, 0.5));
    let stock = &plan.stock[0];
    assert_eq!(stock.pieces.len(), 1);
    // 200 + 200 + 30, two cuts, two trims.
    assert!((stock.bought - 431.25 * IN).abs() < 1e-9);
    assert!((stock.used - 430.0 * IN).abs() < 1e-9);
}

#[test]
fn a_block_shorter_than_the_board_is_wide_takes_only_its_length() {
    // 2 in off a 1.5 x 3.5: its cut list size is 3.5 x 2 x 1.5.
    let plan = plan_one(&[stick(2.0, 6)], LUMBER, &lumber(&[12.0]), allow(0.0, 0.0));
    assert_eq!(boards(&plan), [12]);
    let part = plan.stock[0].pieces[0].parts[0];
    assert!((part.size - DVec2::new(2.0, 3.5) * IN).length() < 1e-9);
    assert!(!part.turned);
}

#[test]
fn ripped_and_planed_parts_take_a_board_of_their_own() {
    // Two 1.5 in wide strips would fit side by side; parts are only crosscut.
    let strip = row_m(Some(LUMBER), [90.0 * IN, 1.5 * IN, 1.0 * IN], 2);
    let plan = plan_one(&[strip], LUMBER, &lumber(&[96.0]), allow(0.125, 0.0));
    assert_eq!(boards(&plan), [96, 96]);
    assert!((plan.stock[0].used - 180.0 * IN).abs() < 1e-9);
}

#[test]
fn boards_too_small_for_the_part_say_why() {
    let rows = [
        stick(121.0, 1),
        row_m(Some(LUMBER), [50.0 * IN, 5.5 * IN, 1.5 * IN], 2),
        row_m(Some(LUMBER), [50.0 * IN, 3.5 * IN, 3.5 * IN], 3),
        stick(50.0, 1),
    ];
    let plan = plan_one(&rows, LUMBER, &lumber(&[96.0, 120.0]), allow(0.125, 0.0));
    assert_eq!(
        reasons(&plan),
        [
            (0, 1, Reason::TooBig),
            (1, 2, Reason::TooBig),
            (2, 3, Reason::TooThick)
        ]
    );
    assert_eq!(boards(&plan), [96]);
}

// ---- sheets ----

#[test]
fn a_full_sheet_part_fits_without_trim() {
    let item = plywood(Grain::Length);
    let plan = plan_one(&[panel(96.0, 48.0, 1)], PLY, &item, allow(0.125, 0.0));
    assert_eq!(sheets(&plan), 1);
    assert_eq!(plan.stock[0].waste(), 0.0);
    let plan = plan_one(&[panel(96.0, 48.0, 1)], PLY, &item, allow(0.125, 0.25));
    assert_eq!(reasons(&plan), [(0, 1, Reason::NoRoomAfterTrim)]);
    // Trimmed off every edge.
    let plan = plan_one(&[panel(95.0, 47.0, 1)], PLY, &item, allow(0.125, 0.5));
    let part = plan.stock[0].pieces[0].parts[0];
    assert!((part.at - DVec2::splat(0.5 * IN)).length() < 1e-9);
}

#[test]
fn quarters_with_kerf_fill_one_sheet() {
    // 2 x 47.9375 + 0.125 = 96 and 2 x 23.9375 + 0.125 = 48.
    let item = plywood(Grain::Length);
    let rows = [panel(47.9375, 23.9375, 5)];
    let plan = plan_one(&rows, PLY, &item, allow(0.125, 0.0));
    assert_eq!(sheets(&plan), 2);
    let mut counts: Vec<usize> = plan.stock[0].pieces.iter().map(|p| p.parts.len()).collect();
    counts.sort();
    assert_eq!(counts, [1, 4]);
}

#[test]
fn grain_decides_which_way_parts_lie() {
    // Along the sheet two 40 x 30 parts fit; across it, three.
    let rows = [panel(40.0, 30.0, 6)];
    let count = |grain| {
        let plan = plan_one(&rows, PLY, &plywood(grain), allow(0.125, 0.0));
        sheets(&plan)
    };
    assert_eq!(count(Grain::Length), 3);
    assert_eq!(count(Grain::Width), 2);
    assert_eq!(count(Grain::None), 2);
}

#[test]
fn a_part_that_fits_only_against_the_grain_is_not_placed() {
    let rows = [panel(90.0, 40.0, 2), panel(97.0, 40.0, 1)];
    let plan = plan_one(&rows, PLY, &plywood(Grain::Width), allow(0.125, 0.0));
    assert_eq!(
        reasons(&plan),
        [(0, 2, Reason::AgainstGrain), (1, 1, Reason::TooBig)]
    );
    // A sheet given with its short side as the length, grain along it.
    let mut item = StockItem::sheet("crosscut ply", 0.75 * IN, 48.0 * IN, 96.0 * IN);
    let plan = plan_one(&rows, PLY, &item, allow(0.125, 0.0));
    assert_eq!(reasons(&plan)[0], (0, 2, Reason::AgainstGrain));
    item.grain = Grain::None;
    let plan = plan_one(&rows, PLY, &item, allow(0.125, 0.0));
    assert_eq!(sheets(&plan), 2);
    assert_eq!(reasons(&plan), [(1, 1, Reason::TooBig)]);
}

#[test]
fn mixed_panels_share_one_full_sheet() {
    // Three full-length strips, 11.9375 + 17.9375 + 17.875 + 2 x 0.125 = 48 wide.
    let rows = [
        panel(95.875, 11.9375, 1),
        panel(47.875, 17.9375, 2),
        panel(23.875, 17.875, 4),
    ];
    let plan = plan_one(&rows, PLY, &plywood(Grain::Length), allow(0.125, 0.0));
    assert_eq!(sheets(&plan), 1);
}

#[test]
fn parts_that_fill_a_sheet_exactly_take_one() {
    // No kerf and no waste: the areas add up to the sheet's, give or take rounding.
    let sizes = [
        (18.0, 12.0),
        (41.0, 31.0),
        (55.0, 30.0),
        (17.0, 11.0),
        (30.0, 17.0),
        (27.0, 18.0),
        (18.0, 16.0),
    ];
    let rows = sizes.map(|(length, width)| panel(length, width, 1));
    let plan = plan_one(&rows, PLY, &plywood(Grain::None), allow(0.0, 0.0));
    assert_eq!(sheets(&plan), 1);
}

#[test]
fn turning_a_part_saves_a_sheet() {
    // The 48 x 30 part stands across the sheet, the two long ones lie beside it.
    let rows = [panel(48.0, 30.0, 1), panel(65.875, 23.9375, 2)];
    let plan = plan_one(&rows, PLY, &plywood(Grain::None), allow(0.125, 0.0));
    assert_eq!(sheets(&plan), 1);
    let plan = plan_one(&rows, PLY, &plywood(Grain::Length), allow(0.125, 0.0));
    assert_eq!(sheets(&plan), 2);
}

#[test]
fn a_cabinet_takes_two_sheets() {
    // 4728 sq in of parts on 4608 sq in sheets.
    let rows = [
        panel(30.0, 23.25, 2),
        panel(34.5, 23.25, 1),
        panel(34.0, 22.0, 2),
        panel(34.5, 30.0, 1),
    ];
    let plan = plan_one(&rows, PLY, &plywood(Grain::Length), allow(0.125, 0.25));
    assert_eq!(sheets(&plan), 2);
}

#[test]
fn a_strip_ripped_narrower_than_the_sheet_is_thick_lies_flat() {
    // 0.5 in wide from 0.75 in ply: its cut list size is 40 x 0.75 x 0.5.
    let strip = row_m(Some(PLY), [40.0 * IN, 0.75 * IN, 0.5 * IN], 1);
    let plan = plan_one(&[strip], PLY, &plywood(Grain::Length), allow(0.125, 0.0));
    let part = plan.stock[0].pieces[0].parts[0];
    assert!((part.size - DVec2::new(40.0, 0.5) * IN).length() < 1e-9);
}

#[test]
fn a_part_thicker_than_the_sheet_is_not_placed() {
    let block = row_m(Some(PLY), [20.0 * IN, 10.0 * IN, 1.0 * IN], 2);
    let thin = row_m(Some(PLY), [20.0 * IN, 10.0 * IN, 0.5 * IN], 1);
    let rows = [block, thin];
    let plan = plan_one(&rows, PLY, &plywood(Grain::Length), allow(0.125, 0.0));
    assert_eq!(reasons(&plan), [(0, 2, Reason::TooThick)]);
    assert_eq!(sheets(&plan), 1);
}

// ---- the whole list ----

#[test]
fn each_stock_item_gets_its_own_plan() {
    let (wood, ply) = (lumber(&[96.0]), plywood(Grain::Length));
    let mut lost = stick(10.0, 4);
    lost.stock = None;
    let mut gone = stick(10.0, 5);
    gone.stock = Some(StockId(99));
    let rows = [panel(20.0, 20.0, 1), lost, stick(30.0, 2), gone];
    let stock = [(LUMBER, &wood), (PLY, &ply)];
    let plan = cut_plan(&rows, &stock, allow(0.125, 0.0));
    check(&rows, &stock, allow(0.125, 0.0), &plan);
    // In the order the rows use them.
    let ids: Vec<StockId> = plan.stock.iter().map(|p| p.stock).collect();
    assert_eq!(ids, [PLY, LUMBER]);
    assert_eq!(
        reasons(&plan),
        [(1, 4, Reason::NoStock), (3, 5, Reason::NoStock)]
    );
}

#[test]
fn bad_allowances_and_sizes_do_no_harm() {
    let rows = [panel(96.0, 48.0, 1), stick(96.0, 1)];
    let (wood, ply) = (lumber(&[96.0]), plywood(Grain::Length));
    let stock = [(LUMBER, &wood), (PLY, &ply)];
    let good = cut_plan(&rows, &stock, allow(0.0, 0.0));
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        let settings = Settings {
            kerf: bad,
            trim: bad,
        };
        assert_eq!(cut_plan(&rows, &stock, settings), good, "{bad}");
    }
    let mut odd = panel(10.0, 10.0, 1);
    odd.size.x = f64::NAN;
    let mut long = stick(10.0, 1);
    long.size.x = f64::INFINITY;
    let any = lumber(&[]);
    let plan = cut_plan(
        &[odd, long],
        &[(LUMBER, &any), (PLY, &ply)],
        allow(0.0, 0.0),
    );
    assert_eq!(
        reasons(&plan),
        [(0, 1, Reason::TooBig), (1, 1, Reason::TooBig)]
    );
}

#[test]
fn a_few_hundred_different_parts_are_quick() {
    // 320 parts, all different. The bound is loose: it catches a layout that takes minutes.
    let mut rows = Vec::new();
    for i in 0..160 {
        let n = i as f64;
        rows.push(panel(12.0 + (n * 7.3) % 50.0, 4.0 + (n * 3.7) % 8.0, 1));
        rows.push(stick(5.0 + (n * 11.9) % 85.0, 1));
    }
    let (wood, ply) = (lumber(&[96.0, 120.0, 144.0]), plywood(Grain::None));
    let stock = [(LUMBER, &wood), (PLY, &ply)];
    let start = std::time::Instant::now();
    let plan = cut_plan(&rows, &stock, allow(0.125, 0.25));
    let took = start.elapsed();
    check(&rows, &stock, allow(0.125, 0.25), &plan);
    assert!(took.as_secs() < 30, "{took:?}");
    // Sheets this small-parted come out nearly full.
    let sheet_plan = plan.stock.iter().find(|p| p.stock == PLY).unwrap();
    let least = (sheet_plan.used / (96.0 * 48.0 * IN * IN)).ceil() as usize;
    assert!(sheet_plan.pieces.len() <= least + 2);
}

#[test]
fn thousands_of_parts_still_finish() {
    // 40 rows of 50 panels and 40 of 50 sticks.
    let mut rows = Vec::new();
    for i in 0..40 {
        let n = i as f64;
        rows.push(panel(12.0 + (n * 7.3) % 50.0, 4.0 + (n * 3.7) % 8.0, 50));
        rows.push(stick(5.0 + (n * 11.9) % 85.0, 50));
    }
    let (wood, ply) = (lumber(&[96.0, 120.0, 144.0]), plywood(Grain::None));
    let stock = [(LUMBER, &wood), (PLY, &ply)];
    let start = std::time::Instant::now();
    let plan = cut_plan(&rows, &stock, allow(0.125, 0.25));
    let took = start.elapsed();
    assert!(took.as_secs() < 60, "{took:?}");
    check(&rows, &stock, allow(0.125, 0.25), &plan);
}
