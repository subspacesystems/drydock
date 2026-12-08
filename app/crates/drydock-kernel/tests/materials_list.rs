// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Materials list (`docs/specs/m14-materials-list.md`).

use drydock_kernel::cutlist::{CutRow, MaterialLine, materials_list};
use drydock_kernel::model::*;
use glam::{DVec2, DVec3};

const IN: f64 = 0.0254;

fn row(name: &str, material: Option<MaterialId>, l: f64, w: f64, t: f64, q: usize) -> CutRow {
    CutRow {
        name: name.to_string(),
        material,
        size: DVec3::new(l * IN, w * IN, t * IN),
        quantity: q,
        stock: None,
        oversize: false,
        ends: Default::default(),
    }
}

fn add(model: &mut Model, name: &str, stock: Stock) -> MaterialId {
    let mut m = Material::new(name, [0.5, 0.5, 0.5, 1.0]);
    m.stock = stock;
    model.add_material(m, &mut ModelEdit::new())
}

fn sheet_4x8() -> Stock {
    Stock::Sheet {
        size: DEFAULT_SHEET_SIZE,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn no_rows_gives_no_lines() {
    assert!(materials_list(&Model::new(), &[]).is_empty());
}

#[test]
fn boards_board_feet_and_linear_length() {
    let mut model = Model::new();
    let oak = add(&mut model, "Oak", Stock::Board);
    let rows: Vec<CutRow> = ["a", "b", "c", "d"]
        .iter()
        .map(|n| row(n, Some(oak), 30.0, 5.5, 0.75, 4))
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
    let list = materials_list(&model, &[row("rail", None, 48.0, 6.0, 1.0, 2)]);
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
        &[row("x", Some(MaterialId(99)), 12.0, 12.0, 1.0, 1)],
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
    let oak = add(&mut model, "Oak", Stock::Board);
    let rows = vec![
        row("thick", Some(oak), 24.0, 4.0, 1.5, 2),
        row("thin a", Some(oak), 30.0, 5.0, 0.75, 1),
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
    let a = add(&mut model, "A", Stock::Board);
    let b = add(&mut model, "B", Stock::Board);
    assert!(a < b);
    let rows = vec![
        row("p", Some(b), 12.0, 12.0, 1.0, 1),
        row("q", Some(a), 12.0, 12.0, 1.0, 1),
        row("r", None, 12.0, 12.0, 1.0, 1),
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
fn sheets_are_counted_by_area_rounded_up() {
    let mut model = Model::new();
    let ply = add(&mut model, "Ply", sheet_4x8());
    // 4 panels of 48 x 30 in = 5760 in^2 over 4608 in^2 per sheet: 2 sheets.
    let list = materials_list(&model, &[row("side", Some(ply), 48.0, 30.0, 0.75, 4)]);
    assert_eq!(list.len(), 1);
    let MaterialLine::Sheets {
        material,
        sheet_size,
        thickness,
        sheets,
        area,
        oversize_parts,
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    assert_eq!(*material, Some(ply));
    assert_eq!(*sheet_size, DVec2::new(2.4384, 1.2192));
    assert!(near(*thickness, 0.75 * IN));
    assert_eq!(*sheets, 2);
    assert!(near(*area, 5760.0 * IN * IN), "{area}");
    assert!(oversize_parts.is_empty());
}

#[test]
fn an_exact_multiple_of_the_sheet_area_does_not_round_up() {
    let mut model = Model::new();
    let ply = add(&mut model, "Ply", sheet_4x8());
    // 4 x (48 x 24 in) = 4608 in^2 = exactly one sheet.
    let list = materials_list(&model, &[row("shelf", Some(ply), 48.0, 24.0, 0.75, 4)]);
    let MaterialLine::Sheets { sheets, .. } = &list[0] else {
        panic!("{:?}", list[0])
    };
    assert_eq!(*sheets, 1);
}

#[test]
fn sheets_group_by_thickness_ascending() {
    let mut model = Model::new();
    let ply = add(&mut model, "Ply", sheet_4x8());
    let rows = vec![
        row("top", Some(ply), 48.0, 30.0, 0.75, 4),
        row("back", Some(ply), 48.0, 30.0, 0.25, 1),
        row("back 2", Some(ply), 40.0, 20.0, 0.25 + 1e-8 / IN, 1),
    ];
    let list = materials_list(&model, &rows);
    assert_eq!(list.len(), 2);
    let MaterialLine::Sheets {
        thickness: t0,
        sheets: s0,
        area: a0,
        ..
    } = &list[0]
    else {
        panic!("{:?}", list[0]);
    };
    let MaterialLine::Sheets {
        thickness: t1,
        sheets: s1,
        ..
    } = &list[1]
    else {
        panic!("{:?}", list[1]);
    };
    assert!(near(*t0, 0.25 * IN) && near(*t1, 0.75 * IN));
    assert_eq!((*s0, *s1), (1, 2));
    assert!(near(*a0, (1440.0 + 800.0) * IN * IN));
}

#[test]
fn oversize_parts_are_flagged_and_left_out() {
    let mut model = Model::new();
    let ply = add(&mut model, "Ply", sheet_4x8());
    let rows = vec![
        row("too long", Some(ply), 100.0, 30.0, 0.75, 1),
        row("too wide", Some(ply), 50.0, 50.0, 0.75, 2),
        row("full sheet", Some(ply), 96.0, 48.0, 0.75, 1),
        row("too long", Some(ply), 100.0, 10.0, 0.75, 1),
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
    let ply = add(&mut model, "Ply", sheet_4x8());
    let list = materials_list(&model, &[row("huge", Some(ply), 120.0, 60.0, 0.75, 1)]);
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
fn a_custom_sheet_size_fits_in_either_axis_order() {
    for size in [DVec2::new(0.5, 1.0), DVec2::new(1.0, 0.5)] {
        let mut model = Model::new();
        let m = add(&mut model, "Custom", Stock::Sheet { size });
        // 0.9 x 0.45 m parts, three of them: 1.215 m^2 over 0.5 m^2 -> 3 sheets.
        let rows = vec![CutRow {
            name: "p".into(),
            material: Some(m),
            size: DVec3::new(0.9, 0.45, 0.01),
            quantity: 3,
            stock: None,
            oversize: false,
            ends: Default::default(),
        }];
        let list = materials_list(&model, &rows);
        let MaterialLine::Sheets {
            sheets,
            oversize_parts,
            ..
        } = &list[0]
        else {
            panic!("{:?}", list[0]);
        };
        assert_eq!(*sheets, 3, "{size:?}");
        assert!(oversize_parts.is_empty());
    }
}

#[test]
fn boards_come_before_sheets_and_input_order_does_not_matter() {
    let mut model = Model::new();
    let ply = add(&mut model, "Ply", sheet_4x8());
    let oak = add(&mut model, "Oak", Stock::Board);
    let mut rows = vec![
        row("a", Some(ply), 48.0, 30.0, 0.75, 4),
        row("b", Some(oak), 30.0, 5.5, 0.75, 4),
        row("c", None, 20.0, 3.0, 0.75, 1),
        row("d", Some(ply), 20.0, 10.0, 0.5, 2),
    ];
    let first = materials_list(&model, &rows);
    assert!(matches!(
        first[0],
        MaterialLine::Boards { material: None, .. }
    ));
    assert!(matches!(first[1], MaterialLine::Boards { material: Some(m), .. } if m == oak));
    assert!(matches!(first[2], MaterialLine::Sheets { .. }));
    assert!(matches!(first[3], MaterialLine::Sheets { .. }));
    rows.reverse();
    assert_eq!(materials_list(&model, &rows), first);
}
