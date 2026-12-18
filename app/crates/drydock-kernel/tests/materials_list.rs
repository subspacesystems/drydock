// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Materials list (`docs/specs/m14-materials-list.md`, by stock item since
//! `docs/specs/m14-material-no-stock-type.md`): sheets per sheet stock item, everything else in
//! board feet by material.

use drydock_kernel::cutlist::{CutRow, MaterialLine, materials_list};
use drydock_kernel::model::*;
use drydock_kernel::stock_items::{StockId, StockItem};
use glam::{DVec2, DVec3};

const IN: f64 = 0.0254;

fn row(
    name: &str,
    material: Option<MaterialId>,
    stock: Option<StockId>,
    l: f64,
    w: f64,
    t: f64,
    q: usize,
) -> CutRow {
    CutRow {
        name: name.to_string(),
        material,
        size: DVec3::new(l * IN, w * IN, t * IN),
        quantity: q,
        stock,
        oversize: false,
        ends: Default::default(),
    }
}

fn add(model: &mut Model, name: &str) -> MaterialId {
    model.add_material(
        Material::new(name, [0.5, 0.5, 0.5, 1.0]),
        &mut ModelEdit::new(),
    )
}

fn add_stock(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

/// A 3/4 in sheet item of 96 x 48 in.
fn ply_4x8(model: &mut Model) -> StockId {
    add_stock(
        model,
        StockItem::sheet("3/4 ply", 0.75 * IN, 96.0 * IN, 48.0 * IN),
    )
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn no_rows_gives_no_lines() {
    assert!(materials_list(&Model::new(), &[]).is_empty());
}

// ---- board feet by material ----

#[test]
fn boards_board_feet_and_linear_length() {
    let mut model = Model::new();
    let oak = add(&mut model, "Oak");
    let rows: Vec<CutRow> = ["a", "b", "c", "d"]
        .iter()
        .map(|n| row(n, Some(oak), None, 30.0, 5.5, 0.75, 4))
        .collect();
    let list = materials_list(&model, &rows);
    assert_eq!(list.len(), 1);
    let MaterialLine::Boards {
        material,
        board_feet,
        length_by_thickness,
    } = &list[0]
    else {
        panic!("expected boards, got {:?}", list[0]);
    };
    assert_eq!(*material, Some(oak));
    assert!(near(*board_feet, 13.75), "{board_feet}");
    assert_eq!(length_by_thickness.len(), 1);
    assert!(near(length_by_thickness[0].0, 0.75 * IN));
    assert!(near(length_by_thickness[0].1, 16.0 * 30.0 * IN));
}

#[test]
fn rows_without_material_are_boards_with_none() {
    let model = Model::new();
    // 1 x 6 x 48 in, twice: 2 * 288 / 144 = 4 bf.
    let list = materials_list(&model, &[row("rail", None, None, 48.0, 6.0, 1.0, 2)]);
    assert_eq!(list.len(), 1);
    let MaterialLine::Boards {
        material,
        board_feet,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, None);
    assert!(near(*board_feet, 4.0), "{board_feet}");
}

#[test]
fn a_material_missing_from_the_model_counts_as_boards() {
    let model = Model::new();
    let list = materials_list(
        &model,
        &[row("x", Some(MaterialId(99)), None, 12.0, 12.0, 1.0, 1)],
    );
    let MaterialLine::Boards {
        material,
        board_feet,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, Some(MaterialId(99)));
    assert!(near(*board_feet, 1.0));
}

#[test]
fn length_is_grouped_by_thickness() {
    let mut model = Model::new();
    let oak = add(&mut model, "Oak");
    let rows = vec![
        row("thick", Some(oak), None, 24.0, 4.0, 1.5, 2),
        row("thin a", Some(oak), None, 30.0, 5.0, 0.75, 1),
        // within the linear tolerance of 0.75 in, so the same group
        CutRow {
            name: "thin b".into(),
            material: Some(oak),
            size: DVec3::new(10.0 * IN, 3.0 * IN, 0.75 * IN + 1e-7),
            quantity: 3,
            stock: None,
            oversize: false,
            ends: Default::default(),
        },
    ];
    let list = materials_list(&model, &rows);
    let MaterialLine::Boards {
        board_feet,
        length_by_thickness,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(length_by_thickness.len(), 2);
    assert!(near(length_by_thickness[0].0, 0.75 * IN));
    assert!(near(length_by_thickness[0].1, (30.0 + 30.0) * IN));
    assert!(near(length_by_thickness[1].0, 1.5 * IN));
    assert!(near(length_by_thickness[1].1, 48.0 * IN));
    // 2*24*4*1.5 + 30*5*.75 + 3*10*3*.75 = 288 + 112.5 + 67.5 = 468 in^3 -> 3.25 bf
    assert!(near(*board_feet, 3.25), "{board_feet}");
}

#[test]
fn one_line_per_board_material_none_first_then_by_id() {
    let mut model = Model::new();
    let a = add(&mut model, "A");
    let b = add(&mut model, "B");
    assert!(a < b);
    let rows = vec![
        row("p", Some(b), None, 12.0, 12.0, 1.0, 1),
        row("q", Some(a), None, 12.0, 12.0, 1.0, 1),
        row("r", None, None, 12.0, 12.0, 1.0, 1),
    ];
    let ids: Vec<Option<MaterialId>> = materials_list(&model, &rows)
        .iter()
        .map(|l| match l {
            MaterialLine::Boards { material, .. } => *material,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(ids, vec![None, Some(a), Some(b)]);
}

#[test]
fn a_material_never_makes_sheets_on_its_own() {
    // Before m14-material-no-stock-type a material could say "sheet"; now a part made from no
    // stock item is always counted in board feet, whatever its material.
    let mut model = Model::new();
    let ply = add(&mut model, "Birch ply");
    let list = materials_list(&model, &[row("top", Some(ply), None, 48.0, 24.0, 0.75, 1)]);
    assert_eq!(list.len(), 1);
    let MaterialLine::Boards {
        material,
        board_feet,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, Some(ply));
    // 48 x 24 x 0.75 / 144 = 6.
    assert!(near(*board_feet, 6.0), "{board_feet}");
}

#[test]
fn board_stock_items_count_board_feet_by_material() {
    let mut model = Model::new();
    let oak = add(&mut model, "Oak");
    let one_by_four = add_stock(&mut model, StockItem::board("Oak 1x4", 0.75 * IN, 3.5 * IN));
    let rows = vec![
        row("side", Some(oak), Some(one_by_four), 30.0, 3.5, 0.75, 2),
        // Same material, no stock item: the same line.
        row("cleat", Some(oak), None, 12.0, 2.0, 1.0, 1),
    ];
    let list = materials_list(&model, &rows);
    assert_eq!(list.len(), 1, "{list:?}");
    let MaterialLine::Boards {
        material,
        board_feet,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, Some(oak));
    // (2 x 30 x 3.5 x 0.75 + 12 x 2 x 1) / 144 = (157.5 + 24) / 144.
    assert!(near(*board_feet, 181.5 / 144.0), "{board_feet}");
}

// ---- sheets per sheet stock item ----

#[test]
fn sheets_are_counted_by_area_rounded_up() {
    let mut model = Model::new();
    let ply = ply_4x8(&mut model);
    // 4 panels of 48 x 30 in = 5760 in^2 over 4608 in^2 per sheet: 2 sheets.
    let list = materials_list(&model, &[row("side", None, Some(ply), 48.0, 30.0, 0.75, 4)]);
    assert_eq!(list.len(), 1);
    let MaterialLine::Sheets {
        stock,
        sheet_size,
        thickness,
        sheets,
        area,
        oversize_parts,
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*stock, ply);
    assert_eq!(*sheet_size, DVec2::new(96.0 * IN, 48.0 * IN));
    assert!(near(*thickness, 0.75 * IN));
    assert_eq!(*sheets, 2);
    assert!(near(*area, 5760.0 * IN * IN), "{area}");
    assert!(oversize_parts.is_empty());
}

#[test]
fn an_exact_multiple_of_the_sheet_area_does_not_round_up() {
    let mut model = Model::new();
    let ply = ply_4x8(&mut model);
    // 4 x (48 x 24 in) = 4608 in^2 = exactly one sheet.
    let list = materials_list(
        &model,
        &[row("shelf", None, Some(ply), 48.0, 24.0, 0.75, 4)],
    );
    let MaterialLine::Sheets { sheets, .. } = &list[0] else {
        panic!("{:?}", list[0])
    };
    assert_eq!(*sheets, 1);
}

#[test]
fn the_try_it_cabinet_needs_one_sheet() {
    let mut model = Model::new();
    let birch = add(&mut model, "Birch ply");
    let mut item = StockItem::sheet("3/4 Birch ply", 0.75 * IN, 96.0 * IN, 48.0 * IN);
    item.material = Some(birch);
    let ply = add_stock(&mut model, item);
    let rows = vec![
        row("top", Some(birch), Some(ply), 30.0, 12.0, 0.75, 2),
        row("shelf", Some(birch), Some(ply), 24.0, 12.0, 0.75, 2),
    ];
    let list = materials_list(&model, &rows);
    assert_eq!(list.len(), 1, "{list:?}");
    let MaterialLine::Sheets {
        stock,
        sheets,
        area,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!((*stock, *sheets), (ply, 1));
    assert!(near(*area, 1296.0 * IN * IN), "{area}");
}

#[test]
fn one_line_per_sheet_item_whatever_the_rows_materials_and_thicknesses() {
    let mut model = Model::new();
    let red = add(&mut model, "Red");
    let blue = add(&mut model, "Blue");
    let ply = ply_4x8(&mut model);
    let rows = vec![
        row("a", Some(red), Some(ply), 48.0, 24.0, 0.75, 1),
        row("b", Some(blue), Some(ply), 48.0, 24.0, 0.75, 1),
        row("c", None, Some(ply), 48.0, 24.0, 0.75, 1),
        // A freeform part thinner than the sheet still counts in the item's sheets.
        row("d", Some(red), Some(ply), 48.0, 24.0, 0.5, 2),
    ];
    let list = materials_list(&model, &rows);
    assert_eq!(list.len(), 1, "{list:?}");
    let MaterialLine::Sheets {
        stock,
        thickness,
        sheets,
        area,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*stock, ply);
    assert!(near(*thickness, 0.75 * IN), "the item's thickness");
    // 5 x 1152 = 5760 in^2: 2 sheets.
    assert_eq!(*sheets, 2);
    assert!(near(*area, 5760.0 * IN * IN), "{area}");
}

#[test]
fn two_sheet_items_of_the_same_size_and_thickness_are_two_lines() {
    let mut model = Model::new();
    let birch = add_stock(
        &mut model,
        StockItem::sheet("Birch", 0.75 * IN, 96.0 * IN, 48.0 * IN),
    );
    let maple = add_stock(
        &mut model,
        StockItem::sheet("Maple", 0.75 * IN, 96.0 * IN, 48.0 * IN),
    );
    let rows = vec![
        row("m", None, Some(maple), 20.0, 10.0, 0.75, 1),
        row("b", None, Some(birch), 20.0, 10.0, 0.75, 1),
    ];
    let stocks: Vec<StockId> = materials_list(&model, &rows)
        .iter()
        .map(|line| match line {
            MaterialLine::Sheets { stock, sheets, .. } => {
                assert_eq!(*sheets, 1);
                *stock
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(birch < maple);
    assert_eq!(stocks, vec![birch, maple]);
}

#[test]
fn oversize_parts_are_flagged_and_left_out() {
    let mut model = Model::new();
    let ply = ply_4x8(&mut model);
    let rows = vec![
        row("too long", None, Some(ply), 100.0, 30.0, 0.75, 1),
        row("too wide", None, Some(ply), 50.0, 50.0, 0.75, 2),
        row("full sheet", None, Some(ply), 96.0, 48.0, 0.75, 1),
        row("too long", None, Some(ply), 100.0, 10.0, 0.75, 1),
    ];
    let list = materials_list(&model, &rows);
    let MaterialLine::Sheets {
        sheets,
        area,
        oversize_parts,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*sheets, 1);
    assert!(near(*area, 96.0 * 48.0 * IN * IN));
    assert_eq!(
        oversize_parts,
        &vec!["too long".to_string(), "too wide".to_string()]
    );
}

#[test]
fn only_oversize_parts_gives_zero_sheets() {
    let mut model = Model::new();
    let ply = ply_4x8(&mut model);
    let list = materials_list(
        &model,
        &[row("huge", None, Some(ply), 120.0, 60.0, 0.75, 1)],
    );
    let MaterialLine::Sheets {
        sheets,
        area,
        oversize_parts,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*sheets, 0);
    assert_eq!(*area, 0.0);
    assert_eq!(oversize_parts.len(), 1);
}

#[test]
fn a_sheet_fits_in_either_axis_order_and_lists_its_longer_side_first() {
    for (length, width) in [(0.5, 1.0), (1.0, 0.5)] {
        let mut model = Model::new();
        let s = add_stock(&mut model, StockItem::sheet("Custom", 0.01, length, width));
        // 0.9 x 0.45 m parts, three of them: 1.215 m^2 over 0.5 m^2 -> 3 sheets.
        let rows = vec![CutRow {
            name: "p".into(),
            material: None,
            size: DVec3::new(0.9, 0.45, 0.01),
            quantity: 3,
            stock: Some(s),
            oversize: false,
            ends: Default::default(),
        }];
        let list = materials_list(&model, &rows);
        let MaterialLine::Sheets {
            sheet_size,
            sheets,
            oversize_parts,
            ..
        } = &list[0]
        else {
            panic!("{:?}", list[0]);
        };
        assert_eq!(*sheet_size, DVec2::new(1.0, 0.5), "{length} x {width}");
        assert_eq!(*sheets, 3, "{length} x {width}");
        assert!(oversize_parts.is_empty());
    }
}

#[test]
fn a_row_naming_a_missing_stock_item_counts_board_feet_by_its_material() {
    let mut model = Model::new();
    let ply = add(&mut model, "Ply");
    let list = materials_list(
        &model,
        &[row("p", Some(ply), Some(StockId(42)), 12.0, 12.0, 1.0, 1)],
    );
    assert_eq!(list.len(), 1);
    let MaterialLine::Boards {
        material,
        board_feet,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, Some(ply));
    assert!(near(*board_feet, 1.0));
}

#[test]
fn boards_come_before_sheets_and_input_order_does_not_matter() {
    let mut model = Model::new();
    let oak = add(&mut model, "Oak");
    let thin = add_stock(
        &mut model,
        StockItem::sheet("1/2 ply", 0.5 * IN, 96.0 * IN, 48.0 * IN),
    );
    let thick = ply_4x8(&mut model);
    let mut rows = vec![
        row("a", None, Some(thick), 48.0, 30.0, 0.75, 4),
        row("b", Some(oak), None, 30.0, 5.5, 0.75, 4),
        row("c", None, None, 20.0, 3.0, 0.75, 1),
        row("d", Some(oak), Some(thin), 20.0, 10.0, 0.5, 2),
    ];
    let first = materials_list(&model, &rows);
    assert_eq!(first.len(), 4, "{first:?}");
    assert!(matches!(
        first[0],
        MaterialLine::Boards { material: None, .. }
    ));
    assert!(matches!(first[1], MaterialLine::Boards { material: Some(m), .. } if m == oak));
    assert!(matches!(first[2], MaterialLine::Sheets { stock, .. } if stock == thin));
    assert!(matches!(first[3], MaterialLine::Sheets { stock, .. } if stock == thick));
    rows.reverse();
    assert_eq!(materials_list(&model, &rows), first);
}
