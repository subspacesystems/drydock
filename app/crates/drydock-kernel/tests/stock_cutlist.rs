// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The cut list and materials list with stock items (`docs/specs/m14-stock-items.md`).

mod cutlist_common;
use cutlist_common::*;

use drydock_kernel::cutlist::{
    CutRow, MaterialLine, Part, Scope, cut_list, materials_list, oversize, parts,
};
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec2, DVec3};

const IN: f64 = 0.0254;

fn rows(model: &Model) -> Vec<CutRow> {
    cut_list(model, &Scope::Model)
}

fn all_parts(model: &Model) -> Vec<Part> {
    parts(model, &Scope::Model)
}

fn add(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

fn made_from(model: &mut Model, d: DefinitionId, s: Option<StockId>) {
    model.set_made_from(d, s, &mut ModelEdit::new()).unwrap();
}

/// 1.5 x 3.5 in, sold in 8 and 10 ft lengths.
fn two_by_four() -> StockItem {
    let mut item = StockItem::board("2x4", 1.5 * IN, 3.5 * IN);
    item.kind = StockKind::Board {
        width: 3.5 * IN,
        lengths: vec![96.0 * IN, 120.0 * IN],
    };
    item
}

/// 3/4 in plywood in 4 x 8 ft sheets.
fn plywood() -> StockItem {
    StockItem::sheet("3/4 ply", 0.75 * IN, 96.0 * IN, 48.0 * IN)
}

fn sheet(name: &str, length: f64, width: f64) -> StockItem {
    StockItem::sheet(name, 0.01, length, width)
}

fn inches(l: f64, w: f64, t: f64) -> DVec3 {
    v(l * IN, w * IN, t * IN)
}

fn row(
    name: &str,
    material: Option<MaterialId>,
    stock: Option<StockId>,
    size: DVec3,
    q: usize,
) -> CutRow {
    CutRow {
        name: name.to_string(),
        material,
        size,
        quantity: q,
        stock,
        oversize: false,
        ends: Default::default(),
    }
}

fn material_with(model: &mut Model, name: &str, stock: Stock) -> MaterialId {
    let mut m = Material::new(name, [0.5, 0.5, 0.5, 1.0]);
    m.stock = stock;
    model.add_material(m, &mut ModelEdit::new())
}

// ---- oversize ----

#[test]
fn a_part_within_a_board_is_not_oversize() {
    let s = two_by_four();
    assert!(!oversize(inches(120.0, 3.5, 1.5), &s), "exactly the stock");
    assert!(!oversize(inches(30.0, 3.0, 0.75), &s), "ripped and planed");
    assert!(!oversize(inches(3.5, 3.0, 1.5), &s), "a short block");
    assert!(!oversize(inches(3.5, 3.5, 1.5), &s), "a square block");
    let tol = 0.5e-5;
    assert!(
        !oversize(inches(120.0, 3.5, 1.5) + DVec3::splat(tol), &s),
        "within LINEAR_TOL"
    );
}

#[test]
fn a_part_bigger_than_a_board_is_oversize() {
    let s = two_by_four();
    assert!(oversize(inches(121.0, 3.5, 1.5), &s), "longer than 10 ft");
    assert!(oversize(inches(30.0, 4.0, 1.5), &s), "wider");
    assert!(oversize(inches(30.0, 3.5, 1.75), &s), "thicker");
    assert!(
        oversize(inches(30.0, 2.0, 2.0), &s),
        "2 x 2 doesn't fit 3.5 x 1.5"
    );
    assert!(
        oversize(inches(120.0, 3.5, 1.5) + v(0.0, 0.0, 2e-5), &s),
        "beyond LINEAR_TOL"
    );
}

#[test]
fn a_board_without_lengths_has_any_length() {
    let s = StockItem::board("1x6", 0.75 * IN, 5.5 * IN);
    assert!(!oversize(inches(1000.0, 5.5, 0.75), &s));
    assert!(oversize(inches(1000.0, 5.6, 0.75), &s));
}

#[test]
fn a_board_compares_sorted_extents() {
    // Thickness and width given the other way round: same cross-section.
    let mut s = StockItem::board("4x2", 3.5 * IN, 1.5 * IN);
    s.kind = StockKind::Board {
        width: 1.5 * IN,
        lengths: vec![96.0 * IN],
    };
    assert!(!oversize(inches(96.0, 3.5, 1.5), &s));
    assert!(oversize(inches(96.0, 3.6, 1.5), &s));
    // A board sold only very short: its longest length is shorter than its width.
    let mut short = StockItem::board("Block", 1.5 * IN, 3.5 * IN);
    short.kind = StockKind::Board {
        width: 3.5 * IN,
        lengths: vec![1.0 * IN, 2.0 * IN],
    };
    // Extents sorted: 3.5, 2, 1.5.
    assert!(!oversize(inches(3.5, 2.0, 1.5), &short));
    assert!(oversize(inches(3.5, 2.1, 1.5), &short));
    assert!(oversize(inches(3.5, 2.0, 1.6), &short));
}

#[test]
fn a_part_bigger_than_a_sheet_is_oversize() {
    let s = plywood();
    assert!(!oversize(inches(96.0, 48.0, 0.75), &s), "a full sheet");
    assert!(!oversize(inches(30.0, 20.0, 0.5), &s));
    assert!(oversize(inches(97.0, 20.0, 0.75), &s), "too long");
    assert!(oversize(inches(60.0, 49.0, 0.75), &s), "too wide");
    assert!(oversize(inches(30.0, 20.0, 0.8), &s), "too thick");
    // A sheet given width first is the same sheet.
    let turned = StockItem::sheet("turned", 0.75 * IN, 48.0 * IN, 96.0 * IN);
    assert!(!oversize(inches(96.0, 48.0, 0.75), &turned));
    assert!(oversize(inches(97.0, 20.0, 0.75), &turned));
}

// ---- parts and rows ----

#[test]
fn parts_name_their_definitions_stock() {
    let mut model = Model::new();
    let s = add(&mut model, two_by_four());
    let (leg, _) = board(&mut model, "Leg", inches(30.0, 3.5, 1.5));
    let (shelf, _) = board(&mut model, "Shelf", inches(30.0, 10.0, 0.75));
    made_from(&mut model, leg, Some(s));
    place_root(&mut model, leg, DMat4::IDENTITY);
    place_root(&mut model, shelf, DMat4::IDENTITY);
    let got = all_parts(&model);
    assert_eq!(got.len(), 2);
    assert_eq!((got[0].stock, got[0].oversize), (Some(s), false));
    assert_eq!((got[1].stock, got[1].oversize), (None, false));
    let r = rows(&model);
    let leg_row = r.iter().find(|r| r.name == "Leg").unwrap();
    assert_eq!((leg_row.stock, leg_row.oversize), (Some(s), false));
    let shelf_row = r.iter().find(|r| r.name == "Shelf").unwrap();
    assert_eq!((shelf_row.stock, shelf_row.oversize), (None, false));
}

#[test]
fn a_part_bigger_than_its_stock_is_flagged() {
    let mut model = Model::new();
    let s = add(&mut model, two_by_four());
    let (rail, _) = board(&mut model, "Rail", inches(60.0, 3.5, 1.5));
    made_from(&mut model, rail, Some(s));
    place_root(&mut model, rail, DMat4::IDENTITY);
    // Stretched to 130 in, longer than the longest 2x4.
    place_root(
        &mut model,
        rail,
        DMat4::from_scale(v(130.0 / 60.0, 1.0, 1.0)),
    );
    let got = all_parts(&model);
    assert_eq!(got.len(), 2);
    assert!(!got[0].oversize);
    assert!(got[1].oversize);
    let r = rows(&model);
    assert_eq!(r.len(), 2);
    let long = r.iter().find(|r| r.size.x > 100.0 * IN).unwrap();
    assert!(long.oversize);
    let short = r.iter().find(|r| r.size.x < 100.0 * IN).unwrap();
    assert!(!short.oversize);
}

#[test]
fn stock_belongs_to_the_part_not_to_what_contains_it() {
    let mut model = Model::new();
    let lumber = add(&mut model, two_by_four());
    let ply = add(&mut model, plywood());
    // An assembly made from stock holds a part made from nothing and one made from ply.
    let frame = definition(&mut model, "Frame", false);
    let (rail, _) = board(&mut model, "Rail", inches(20.0, 3.5, 1.5));
    let (panel, _) = board(&mut model, "Panel", inches(20.0, 10.0, 0.75));
    made_from(&mut model, frame, Some(lumber));
    made_from(&mut model, panel, Some(ply));
    place(
        &mut model,
        BodyId::Definition(frame),
        rail,
        DMat4::IDENTITY,
        "",
        None,
    );
    place(
        &mut model,
        BodyId::Definition(frame),
        panel,
        DMat4::IDENTITY,
        "",
        None,
    );
    place_root(&mut model, frame, DMat4::IDENTITY);
    let got = all_parts(&model);
    assert_eq!(got.len(), 2, "the assembly is not a part");
    let rail_part = got.iter().find(|p| p.name == "Rail").unwrap();
    assert_eq!(rail_part.stock, None);
    let panel_part = got.iter().find(|p| p.name == "Panel").unwrap();
    assert_eq!(panel_part.stock, Some(ply));
}

#[test]
fn rows_group_by_stock_too() {
    let mut model = Model::new();
    let a = add(&mut model, StockItem::board("A stock", 1.5 * IN, 3.5 * IN));
    let b = add(&mut model, StockItem::board("B stock", 1.5 * IN, 3.5 * IN));
    let size = inches(30.0, 3.5, 1.5);
    let mut defs = Vec::new();
    for stock in [Some(b), None, Some(a), Some(b)] {
        let (d, _) = board(&mut model, "Leg", size);
        made_from(&mut model, d, stock);
        place_root(&mut model, d, DMat4::IDENTITY);
        defs.push(d);
    }
    let r = rows(&model);
    let summary: Vec<(Option<StockId>, usize)> = r.iter().map(|r| (r.stock, r.quantity)).collect();
    // Same name, material and size: rows with a stock first, by the stock's name, then none.
    assert_eq!(summary, vec![(Some(a), 1), (Some(b), 2), (None, 1)]);
}

#[test]
fn stock_orders_rows_after_material_and_before_size() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let zed = add(&mut model, StockItem::board("Zed", 1.0 * IN, 6.0 * IN));
    let abc = add(&mut model, StockItem::board("Abc", 1.0 * IN, 6.0 * IN));
    let (thin, _) = board(&mut model, "Thin", inches(30.0, 3.0, 0.5));
    let (thick, _) = board(&mut model, "Thick", inches(30.0, 3.0, 0.9));
    let (painted, _) = board(&mut model, "Painted", inches(30.0, 3.0, 0.5));
    made_from(&mut model, thin, Some(abc));
    made_from(&mut model, thick, Some(zed));
    made_from(&mut model, painted, Some(zed));
    place_root(&mut model, thin, DMat4::IDENTITY);
    place_root(&mut model, thick, DMat4::IDENTITY);
    place(
        &mut model,
        BodyId::Root,
        painted,
        DMat4::IDENTITY,
        "",
        Some(oak),
    );
    let names: Vec<String> = rows(&model).into_iter().map(|r| r.name).collect();
    // Oak (a material) first; then, without material, stock Abc before stock Zed even
    // though Zed's part is thicker.
    assert_eq!(names, vec!["Painted", "Thin", "Thick"]);
}

#[test]
fn a_part_without_material_takes_its_stocks_material() {
    let mut model = Model::new();
    let spf = material(&mut model, "SPF");
    let paint = material(&mut model, "Paint");
    let mut item = two_by_four();
    item.material = Some(spf);
    let s = add(&mut model, item);
    let bare = add(&mut model, two_by_four());

    let (plain, _) = board(&mut model, "Plain", inches(30.0, 3.5, 1.5));
    let (painted, faces) = board(&mut model, "Painted", inches(30.0, 3.5, 1.5));
    let (dyed, _) = board(&mut model, "Dyed", inches(30.0, 3.5, 1.5));
    let (nothing, _) = board(&mut model, "Nothing", inches(30.0, 3.5, 1.5));
    for d in [plain, painted, dyed] {
        made_from(&mut model, d, Some(s));
    }
    made_from(&mut model, nothing, Some(bare));
    for f in faces {
        paint_front(&mut model, BodyId::Definition(painted), f, Some(paint));
    }
    place_root(&mut model, plain, DMat4::IDENTITY);
    place_root(&mut model, painted, DMat4::IDENTITY);
    place(
        &mut model,
        BodyId::Root,
        dyed,
        DMat4::IDENTITY,
        "",
        Some(paint),
    );
    place_root(&mut model, nothing, DMat4::IDENTITY);

    let got = all_parts(&model);
    let material_of = |name: &str| got.iter().find(|p| p.name == name).unwrap().material;
    assert_eq!(material_of("Plain"), Some(spf));
    assert_eq!(material_of("Painted"), Some(paint));
    assert_eq!(
        material_of("Dyed"),
        Some(paint),
        "the instance's material comes first"
    );
    assert_eq!(material_of("Nothing"), None);
}

#[test]
fn removing_a_stock_item_leaves_its_parts_without_stock() {
    let mut model = Model::new();
    let s = add(&mut model, two_by_four());
    let (leg, _) = board(&mut model, "Leg", inches(130.0, 3.5, 1.5));
    made_from(&mut model, leg, Some(s));
    place_root(&mut model, leg, DMat4::IDENTITY);
    assert!(all_parts(&model)[0].oversize);
    model.remove_stock_item(s, &mut ModelEdit::new()).unwrap();
    let got = all_parts(&model);
    assert_eq!((got[0].stock, got[0].oversize), (None, false));
}

// ---- materials list ----

#[test]
fn board_stock_counts_board_feet_even_when_the_material_says_sheet() {
    let mut model = Model::new();
    let ply = material_with(
        &mut model,
        "Ply",
        Stock::Sheet {
            size: DEFAULT_SHEET_SIZE,
        },
    );
    let s = add(&mut model, two_by_four());
    // 4 x (30 x 3.5 x 1.5 in) = 630 in^3 = 4.375 board feet.
    let list = materials_list(
        &model,
        &[row("leg", Some(ply), Some(s), inches(30.0, 3.5, 1.5), 4)],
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
    assert!((board_feet - 4.375).abs() < 1e-9, "{board_feet}");
}

#[test]
fn sheet_stock_counts_sheets_even_when_the_material_says_board() {
    let mut model = Model::new();
    let oak = material_with(&mut model, "Oak", Stock::Board);
    let s = add(&mut model, sheet("Small", 0.5, 1.0));
    // 3 x (0.9 x 0.45 m) = 1.215 m^2 over 0.5 m^2: 3 sheets.
    let list = materials_list(
        &model,
        &[row("p", Some(oak), Some(s), v(0.9, 0.45, 0.01), 3)],
    );
    assert_eq!(list.len(), 1);
    let MaterialLine::Sheets {
        material,
        sheet_size,
        thickness,
        sheets,
        oversize_parts,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, Some(oak));
    assert_eq!(*sheet_size, DVec2::new(1.0, 0.5), "longer side first");
    assert_eq!(*thickness, 0.01);
    assert_eq!(*sheets, 3);
    assert!(oversize_parts.is_empty());
}

#[test]
fn sheet_stock_without_a_material_still_counts_sheets() {
    let mut model = Model::new();
    let s = add(&mut model, plywood());
    let list = materials_list(
        &model,
        &[row("side", None, Some(s), inches(48.0, 30.0, 0.75), 4)],
    );
    assert_eq!(list.len(), 1);
    let MaterialLine::Sheets {
        material,
        sheet_size,
        sheets,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, None);
    assert_eq!(*sheet_size, DVec2::new(96.0 * IN, 48.0 * IN));
    assert_eq!(*sheets, 2);
}

#[test]
fn sheet_lines_split_by_sheet_size_and_merge_equal_sizes() {
    let mut model = Model::new();
    // The material's own sheet is 4 x 8 ft given width first.
    let ply = material_with(
        &mut model,
        "Ply",
        Stock::Sheet {
            size: DEFAULT_SHEET_SIZE,
        },
    );
    let full = add(&mut model, sheet("Full", 2.4384, 1.2192));
    let square = add(&mut model, sheet("Square", 1.524, 1.524));
    let list = materials_list(
        &model,
        &[
            row("a", Some(ply), Some(full), v(1.0, 0.5, 0.01), 1),
            row("b", Some(ply), None, v(1.0, 0.5, 0.01), 1),
            row("c", Some(ply), Some(square), v(1.0, 0.5, 0.01), 1),
        ],
    );
    let sizes: Vec<(DVec2, f64)> = list
        .iter()
        .map(|line| match line {
            MaterialLine::Sheets {
                sheet_size, area, ..
            } => (*sheet_size, *area),
            other => panic!("{other:?}"),
        })
        .collect();
    // Ascending sheet size, longer side first: 1.524 x 1.524 before 2.4384 x 1.2192, and
    // the material's sheet joins the stock item of the same size.
    assert_eq!(
        sizes,
        vec![
            (DVec2::new(1.524, 1.524), 0.5),
            (DVec2::new(2.4384, 1.2192), 1.0),
        ]
    );
}

#[test]
fn sheet_lines_order_by_material_then_size_then_thickness() {
    let mut model = Model::new();
    let oak = material_with(&mut model, "Oak", Stock::Board);
    let big = add(&mut model, sheet("Big", 2.0, 1.0));
    let small = add(&mut model, sheet("Small", 1.0, 1.0));
    let rows = vec![
        row("a", Some(oak), Some(big), v(0.5, 0.5, 0.02), 1),
        row("b", Some(oak), Some(small), v(0.5, 0.5, 0.02), 1),
        row("c", Some(oak), Some(small), v(0.5, 0.5, 0.01), 1),
        row("d", None, Some(big), v(0.5, 0.5, 0.01), 1),
        row("e", Some(oak), None, v(0.5, 0.5, 0.01), 1),
    ];
    let mut reversed = rows.clone();
    reversed.reverse();
    let list = materials_list(&model, &rows);
    assert_eq!(materials_list(&model, &reversed), list);
    assert!(matches!(list[0], MaterialLine::Boards { material: Some(m), .. } if m == oak));
    let sheets: Vec<(Option<MaterialId>, DVec2, f64)> = list[1..]
        .iter()
        .map(|line| match line {
            MaterialLine::Sheets {
                material,
                sheet_size,
                thickness,
                ..
            } => (*material, *sheet_size, *thickness),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        sheets,
        vec![
            (None, DVec2::new(2.0, 1.0), 0.01),
            (Some(oak), DVec2::new(1.0, 1.0), 0.01),
            (Some(oak), DVec2::new(1.0, 1.0), 0.02),
            (Some(oak), DVec2::new(2.0, 1.0), 0.02),
        ]
    );
}

#[test]
fn sheet_oversize_uses_the_stocks_sheet() {
    let mut model = Model::new();
    let s = add(&mut model, sheet("Small", 1.0, 0.5));
    let list = materials_list(
        &model,
        &[
            row("fits", None, Some(s), v(1.0, 0.5, 0.01), 1),
            row("wide", None, Some(s), v(0.9, 0.6, 0.01), 1),
        ],
    );
    let MaterialLine::Sheets {
        sheets,
        oversize_parts,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*sheets, 1);
    assert_eq!(oversize_parts, &vec!["wide".to_string()]);
}

#[test]
fn a_row_naming_a_missing_stock_item_uses_its_material() {
    let mut model = Model::new();
    let ply = material_with(
        &mut model,
        "Ply",
        Stock::Sheet {
            size: DVec2::new(1.0, 2.0),
        },
    );
    let list = materials_list(
        &model,
        &[row("p", Some(ply), Some(StockId(42)), v(1.0, 1.0, 0.01), 1)],
    );
    let MaterialLine::Sheets {
        material,
        sheet_size,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!((*material, *sheet_size), (Some(ply), DVec2::new(2.0, 1.0)));
}

#[test]
fn a_cabinet_from_stock_end_to_end() {
    let mut model = Model::new();
    let pine = material(&mut model, "Pine");
    let birch = material(&mut model, "Birch");
    let mut lumber = two_by_four();
    lumber.material = Some(pine);
    let lumber = add(&mut model, lumber);
    let mut ply = plywood();
    ply.material = Some(birch);
    let ply = add(&mut model, ply);

    let (leg, _) = board(&mut model, "Leg", inches(1.5, 1.5, 34.0));
    let (side, _) = board(&mut model, "Side", inches(24.0, 0.75, 30.0));
    made_from(&mut model, leg, Some(lumber));
    made_from(&mut model, side, Some(ply));
    for k in 0..4 {
        place_root(
            &mut model,
            leg,
            DMat4::from_translation(v(k as f64, 0.0, 0.0)),
        );
    }
    for k in 0..2 {
        place_root(
            &mut model,
            side,
            DMat4::from_translation(v(0.0, k as f64, 0.0)),
        );
    }
    let r = rows(&model);
    assert_eq!(r.len(), 2);
    let legs = r.iter().find(|r| r.name == "Leg").unwrap();
    assert_eq!(
        (legs.quantity, legs.material, legs.stock, legs.oversize),
        (4, Some(pine), Some(lumber), false)
    );
    let sides = r.iter().find(|r| r.name == "Side").unwrap();
    assert_eq!(
        (sides.quantity, sides.material, sides.stock, sides.oversize),
        (2, Some(birch), Some(ply), false)
    );

    let list = materials_list(&model, &r);
    assert_eq!(list.len(), 2);
    let MaterialLine::Boards {
        material,
        board_feet,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    // 4 x 34 x 1.5 x 1.5 in = 306 in^3 = 2.125 board feet.
    assert_eq!(*material, Some(pine));
    assert!((board_feet - 2.125).abs() < 1e-9, "{board_feet}");
    let MaterialLine::Sheets {
        material, sheets, ..
    } = &list[1]
    else {
        panic!("{:?}", list[1]);
    };
    assert_eq!((*material, *sheets), (Some(birch), 1));
}
