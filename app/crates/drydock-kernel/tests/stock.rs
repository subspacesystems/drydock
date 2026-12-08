// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A material's stock type (`docs/specs/m14-material-stock.md`, `docs/format.md`, version 9).

use drydock_kernel::format::*;
use drydock_kernel::model::*;
use drydock_kernel::paint::{PaintError, create_material, edit_material};
use glam::DVec2;
use proptest::prelude::*;

fn sheet(w: f64, h: f64) -> Stock {
    Stock::Sheet {
        size: DVec2::new(w, h),
    }
}

fn with_stock(name: &str, stock: Stock) -> Material {
    let mut m = Material::new(name, [0.5, 0.25, 0.125, 1.0]);
    m.stock = stock;
    m
}

fn read_err(text: &str) -> ReadError {
    match from_text(text) {
        Ok(_) => panic!("read should fail: {text:?}"),
        Err(e) => e,
    }
}

const V9: &str = "drydock-model 9\n\
material 0 0.5 0.25 0.125 1 \"Oak\" -\n\
material 1 1 1 1 1 \"Ply\" \"ply.png\" 0.5 2\n\
stock 1 sheet 1.2192 2.4384\n\
material 2 0 0 0 1 \"Pine\" -\n\
body root\n\
end\n";

// ---- the type ----

#[test]
fn the_default_stock_is_a_board() {
    assert_eq!(Stock::default(), Stock::Board);
    assert_eq!(Material::new("A", [1.0; 4]).stock, Stock::Board);
}

#[test]
fn the_default_sheet_is_four_by_eight_feet() {
    assert_eq!(DEFAULT_SHEET_SIZE, DVec2::new(1.2192, 2.4384));
}

// ---- the model refuses bad sheet sizes ----

#[test]
fn the_model_refuses_bad_sheet_sizes() {
    let bad = [
        (0.0, 1.0),
        (1.0, 0.0),
        (-1.0, 1.0),
        (1.0, -2.0),
        (f64::NAN, 1.0),
        (1.0, f64::INFINITY),
    ];
    for (w, h) in bad {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        assert_eq!(
            model.apply(&ModelRecord::AddMaterial(
                MaterialId(0),
                with_stock("S", sheet(w, h))
            )),
            Err(ModelError::BadStock),
            "{w} x {h}"
        );
        let id = model.add_material(Material::new("S", [1.0; 4]), &mut log);
        assert_eq!(
            model.apply(&ModelRecord::SetMaterial {
                id,
                from: Material::new("S", [1.0; 4]),
                to: with_stock("S", sheet(w, h)),
            }),
            Err(ModelError::BadStock),
            "{w} x {h}"
        );
        assert_eq!(model.material(id).unwrap().stock, Stock::Board);
    }
}

#[test]
fn a_good_sheet_is_accepted() {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    let id = model.add_material(with_stock("S", sheet(0.5, 1e-3)), &mut log);
    assert_eq!(model.material(id).unwrap().stock, sheet(0.5, 1e-3));
}

// ---- paint: create and edit carry the stock, one undo step ----

#[test]
fn create_material_keeps_the_stock_and_refuses_bad_sizes() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let id = create_material(
        &mut model,
        with_stock("Ply", sheet(1.2192, 2.4384)),
        &mut undo,
        "New",
    )
    .unwrap();
    assert_eq!(model.material(id).unwrap().stock, sheet(1.2192, 2.4384));
    let err = create_material(
        &mut model,
        with_stock("Bad", sheet(0.0, 1.0)),
        &mut undo,
        "New",
    );
    assert_eq!(err, Err(PaintError::Model(ModelError::BadStock)));
    assert_eq!(model.materials().count(), 1);
}

#[test]
fn edit_material_changes_the_stock_and_undo_restores_it() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let id = create_material(
        &mut model,
        with_stock("Ply", Stock::Board),
        &mut undo,
        "New",
    )
    .unwrap();
    edit_material(
        &mut model,
        id,
        with_stock("Ply", sheet(1.0, 2.0)),
        &mut undo,
        "Edit",
    )
    .unwrap();
    assert_eq!(model.material(id).unwrap().stock, sheet(1.0, 2.0));
    undo.undo(&mut model).unwrap();
    assert_eq!(model.material(id).unwrap().stock, Stock::Board);
    undo.redo(&mut model).unwrap();
    assert_eq!(model.material(id).unwrap().stock, sheet(1.0, 2.0));
}

#[test]
fn editing_only_the_stock_is_a_change_and_nothing_else_is_not() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let id = create_material(&mut model, with_stock("A", Stock::Board), &mut undo, "New").unwrap();
    let steps = |undo: &UndoStack| undo.undo_label().map(str::to_string);
    edit_material(
        &mut model,
        id,
        with_stock("A", Stock::Board),
        &mut undo,
        "Same",
    )
    .unwrap();
    assert_eq!(steps(&undo).as_deref(), Some("New"));
    edit_material(
        &mut model,
        id,
        with_stock("A", sheet(1.0, 2.0)),
        &mut undo,
        "Stock",
    )
    .unwrap();
    assert_eq!(steps(&undo).as_deref(), Some("Stock"));
    let err = edit_material(
        &mut model,
        id,
        with_stock("A", sheet(f64::NAN, 2.0)),
        &mut undo,
        "Bad",
    );
    assert_eq!(err, Err(PaintError::Model(ModelError::BadStock)));
    assert_eq!(model.material(id).unwrap().stock, sheet(1.0, 2.0));
}

// ---- the native file ----

#[test]
fn the_format_version_is_nine_or_later() {
    const { assert!(FORMAT_VERSION >= 9) };
}

#[test]
fn reads_version_nine() {
    let m = from_text(V9).unwrap();
    assert_eq!(m.material(MaterialId(0)).unwrap().stock, Stock::Board);
    assert_eq!(
        m.material(MaterialId(1)).unwrap().stock,
        sheet(1.2192, 2.4384)
    );
    assert_eq!(
        m.material(MaterialId(1)).unwrap().texture,
        Some(Texture::new("ply.png", DVec2::new(0.5, 2.0)))
    );
    assert_eq!(m.material(MaterialId(2)).unwrap().stock, Stock::Board);
}

#[test]
fn writes_version_nine_exactly() {
    let m = from_text(V9).unwrap();
    assert_eq!(to_text(&m).unwrap(), V9);
}

#[test]
fn a_model_without_sheets_keeps_its_lowest_version() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    m.add_material(Material::new("Oak", [1.0; 4]), &mut log);
    assert!(to_text(&m).unwrap().starts_with("drydock-model 1\n"));
    assert!(!to_text(&m).unwrap().contains("stock"));
}

#[test]
fn one_sheet_makes_it_version_nine_even_with_other_features() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    m.add_material(with_stock("Ply", sheet(1.0, 2.0)), &mut log);
    let text = to_text(&m).unwrap();
    assert!(text.starts_with("drydock-model 9\n"));
    assert!(text.contains("material 0 0.5 0.25 0.125 1 \"Ply\" -\nstock 0 sheet 1 2\n"));
}

#[test]
fn older_files_load_every_material_as_a_board() {
    let v8 =
        "drydock-model 8\nmaterial 0 1 1 1 1 \"A\" -\nmaterial 1 0 0 0 1 \"B\" -\nbody root\nend\n";
    let m = from_text(v8).unwrap();
    assert!(m.materials().all(|(_, mat)| mat.stock == Stock::Board));
}

#[test]
fn a_stock_record_needs_version_nine() {
    let text = "drydock-model 8\nmaterial 0 1 1 1 1 \"A\" -\nstock 0 sheet 1 2\nbody root\nend\n";
    assert_eq!(
        read_err(text),
        ReadError {
            line: 3,
            kind: ReadErrorKind::UnknownRecord
        }
    );
}

#[test]
fn a_bad_sheet_size_is_rejected_at_its_line() {
    for size in ["0 1", "1 0", "-1 2", "1 -2", "NaN 1", "1 inf"] {
        let text = format!(
            "drydock-model 9\nmaterial 0 1 1 1 1 \"A\" -\nstock 0 sheet {size}\nbody root\nend\n"
        );
        let e = from_text(&text).err().unwrap_or_else(|| panic!("{size}"));
        assert_eq!(e.line, 3, "{size}");
        assert!(
            matches!(
                e.kind,
                ReadErrorKind::Rejected(ModelError::BadStock) | ReadErrorKind::BadField
            ),
            "{size}: {:?}",
            e.kind
        );
    }
    // A finite size that is not positive is the model's refusal.
    let text = "drydock-model 9\nmaterial 0 1 1 1 1 \"A\" -\nstock 0 sheet 0 1\nbody root\nend\n";
    assert_eq!(
        read_err(text),
        ReadError {
            line: 3,
            kind: ReadErrorKind::Rejected(ModelError::BadStock)
        }
    );
}

#[test]
fn malformed_stock_records_are_refused() {
    let head = "drydock-model 9\nmaterial 0 1 1 1 1 \"A\" -\n";
    let cases: [(&str, ReadErrorKind); 6] = [
        ("stock 0 sheet 1\n", ReadErrorKind::BadField),
        ("stock 0 sheet 1 2 3\n", ReadErrorKind::BadField),
        ("stock 0 plank 1 2\n", ReadErrorKind::BadField),
        ("stock 0 sheet x 2\n", ReadErrorKind::BadField),
        ("stock x sheet 1 2\n", ReadErrorKind::BadField),
        (
            "stock 5 sheet 1 2\n",
            ReadErrorKind::Rejected(ModelError::MissingMaterial(MaterialId(5))),
        ),
    ];
    for (line, kind) in cases {
        let text = format!("{head}{line}body root\nend\n");
        assert_eq!(read_err(&text), ReadError { line: 3, kind }, "{line}");
    }
}

#[test]
fn a_second_stock_record_for_one_material_is_refused() {
    let text = "drydock-model 9\nmaterial 0 1 1 1 1 \"A\" -\nstock 0 sheet 1 2\nstock 0 sheet 3 4\nbody root\nend\n";
    assert_eq!(
        read_err(text),
        ReadError {
            line: 4,
            kind: ReadErrorKind::BadField
        }
    );
}

proptest! {
    #[test]
    fn stock_round_trips_exactly(
        sizes in proptest::collection::vec(
            proptest::option::of((1e-6f64..1e3, 1e-6f64..1e3)),
            1..6,
        )
    ) {
        let mut m = Model::new();
        let mut log = ModelEdit::new();
        for (i, size) in sizes.iter().enumerate() {
            let stock = size.map_or(Stock::Board, |(w, h)| sheet(w, h));
            m.add_material(with_stock(&format!("M{i}"), stock), &mut log);
        }
        let text = to_text(&m).unwrap();
        let back = from_text(&text).unwrap();
        prop_assert_eq!(to_text(&back).unwrap(), text);
        for (id, material) in m.materials() {
            prop_assert_eq!(back.material(id).unwrap(), material);
        }
    }
}
