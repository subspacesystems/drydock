// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Materials have no stock type (`docs/specs/m14-material-no-stock-type.md`): the `stock`
//! records of version 9 and 10 files are read and ignored, and writers never produce one
//! (`docs/format.md`).

use drydock_kernel::format::*;
use drydock_kernel::model::*;
use glam::DVec2;
use proptest::prelude::*;

fn read_err(text: &str) -> ReadError {
    match from_text(text) {
        Ok(_) => panic!("read should fail: {text:?}"),
        Err(e) => e,
    }
}

/// A version 9 file as Drydock 0.14 wrote it: material 1 had sheet stock.
const V9: &str = "drydock-model 9\n\
material 0 0.5 0.25 0.125 1 \"Oak\" -\n\
material 1 1 1 1 1 \"Ply\" \"ply.png\" 0.5 2\n\
stock 1 sheet 1.2192 2.4384\n\
material 2 0 0 0 1 \"Pine\" -\n\
body root\n\
end\n";

/// The same model written today: no `stock` record, and the lowest version that holds it
/// (3, for the texture size).
const V9_REWRITTEN: &str = "drydock-model 3\n\
material 0 0.5 0.25 0.125 1 \"Oak\" -\n\
material 1 1 1 1 1 \"Ply\" \"ply.png\" 0.5 2\n\
material 2 0 0 0 1 \"Pine\" -\n\
body root\n\
end\n";

fn has_stock_line(text: &str) -> bool {
    text.lines().any(|line| line.starts_with("stock "))
}

#[test]
fn the_default_sheet_is_four_by_eight_feet() {
    // Still the size a new sheet stock item starts at (`stock_ui`).
    assert_eq!(DEFAULT_SHEET_SIZE, DVec2::new(1.2192, 2.4384));
}

// ---- reading older files ----

#[test]
fn a_version_nine_file_reads_and_its_stock_record_is_ignored() {
    let m = from_text(V9).unwrap();
    assert_eq!(m.materials().count(), 3);
    assert_eq!(
        m.material(MaterialId(0)).unwrap(),
        &Material::new("Oak", [0.5, 0.25, 0.125, 1.0])
    );
    assert_eq!(
        m.material(MaterialId(1)).unwrap(),
        &Material {
            name: "Ply".into(),
            texture: Some(Texture::new("ply.png", DVec2::new(0.5, 2.0))),
            ..Material::new("", [1.0, 1.0, 1.0, 1.0])
        }
    );
    assert_eq!(
        m.material(MaterialId(2)).unwrap(),
        &Material::new("Pine", [0.0, 0.0, 0.0, 1.0])
    );
}

#[test]
fn a_version_nine_file_reads_like_the_same_file_without_its_stock_record() {
    let without = V9.replace("stock 1 sheet 1.2192 2.4384\n", "");
    assert_eq!(from_text(V9).unwrap(), from_text(&without).unwrap());
}

#[test]
fn a_version_nine_file_is_saved_without_the_stock_record() {
    let m = from_text(V9).unwrap();
    assert_eq!(to_text(&m).unwrap(), V9_REWRITTEN);
}

#[test]
fn a_version_ten_file_with_a_stock_record_reads_and_drops_it() {
    let v10 = "drydock-model 10\n\
material 0 0.5 0.25 0.125 1 \"Ply\" -\n\
stock 0 sheet 1.2192 2.4384\n\
source material 0 \"official\" \"ply-18\" \"2026-12-01\"\n\
stockitem 0 sheet 0.01905 2.4384 1.2192 length 0 \"3/4 ply\" \"3/4 plywood\"\n\
body root\n\
end\n";
    let m = from_text(v10).unwrap();
    assert_eq!(
        m.material(MaterialId(0)).unwrap(),
        &Material::new("Ply", [0.5, 0.25, 0.125, 1.0])
    );
    assert_eq!(m.stock_items().count(), 1);
    let text = to_text(&m).unwrap();
    assert!(text.starts_with("drydock-model 10\n"), "{text}");
    assert!(!has_stock_line(&text), "{text}");
    assert_eq!(text, v10.replace("stock 0 sheet 1.2192 2.4384\n", ""));
}

#[test]
fn the_size_of_an_ignored_stock_record_is_not_checked() {
    // Any two finite numbers read: the size is never used.
    for size in ["0 1", "1 0", "-1 2", "1 -2", "0 0"] {
        let text = format!(
            "drydock-model 9\nmaterial 0 1 1 1 1 \"A\" -\nstock 0 sheet {size}\nbody root\nend\n"
        );
        let m = from_text(&text).unwrap_or_else(|e| panic!("{size}: {e:?}"));
        assert_eq!(
            m.material(MaterialId(0)).unwrap(),
            &Material::new("A", [1.0; 4])
        );
    }
}

#[test]
fn version_eight_and_older_have_no_stock_record() {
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
fn malformed_stock_records_are_still_refused() {
    let head = "drydock-model 9\nmaterial 0 1 1 1 1 \"A\" -\n";
    let cases: [(&str, ReadErrorKind); 8] = [
        ("stock 0 sheet 1\n", ReadErrorKind::BadField),
        ("stock 0 sheet 1 2 3\n", ReadErrorKind::BadField),
        ("stock 0 plank 1 2\n", ReadErrorKind::BadField),
        ("stock 0 sheet x 2\n", ReadErrorKind::BadField),
        ("stock 0 sheet NaN 2\n", ReadErrorKind::BadField),
        ("stock 0 sheet 1 inf\n", ReadErrorKind::BadField),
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
fn a_second_stock_record_for_one_material_is_still_refused() {
    let text = "drydock-model 9\nmaterial 0 1 1 1 1 \"A\" -\nstock 0 sheet 1 2\nstock 0 sheet 3 4\nbody root\nend\n";
    assert_eq!(
        read_err(text),
        ReadError {
            line: 4,
            kind: ReadErrorKind::BadField
        }
    );
}

// ---- writing ----

#[test]
fn a_model_with_only_materials_is_version_one_without_stock() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    m.add_material(Material::new("Oak", [1.0; 4]), &mut log);
    m.add_material(Material::new("Birch ply", [1.0; 4]), &mut log);
    let text = to_text(&m).unwrap();
    assert!(text.starts_with("drydock-model 1\n"), "{text}");
    assert!(!has_stock_line(&text), "{text}");
}

proptest! {
    #[test]
    fn writers_never_produce_a_stock_record_and_materials_round_trip(
        materials in proptest::collection::vec(
            (
                proptest::option::of((1e-6f64..1e3, 1e-6f64..1e3)),
                proptest::option::of((1e-6f64..1e3, 1e-6f64..1e3)),
            ),
            1..6,
        )
    ) {
        // Each material: an optional texture size, and an optional sheet size that an old
        // file's `stock` record gave it (now ignored).
        let mut text = String::from("drydock-model 9\n");
        for (i, (texture, sheet)) in materials.iter().enumerate() {
            match texture {
                Some((w, h)) => text.push_str(&format!("material {i} 1 1 1 1 \"M{i}\" \"t.png\" {w} {h}\n")),
                None => text.push_str(&format!("material {i} 1 1 1 1 \"M{i}\" -\n")),
            }
            if let Some((w, h)) = sheet {
                text.push_str(&format!("stock {i} sheet {w} {h}\n"));
            }
        }
        text.push_str("body root\nend\n");
        let m = from_text(&text).unwrap();
        let written = to_text(&m).unwrap();
        prop_assert!(!has_stock_line(&written), "{}", written);
        let back = from_text(&written).unwrap();
        prop_assert_eq!(&back, &m);
        prop_assert_eq!(to_text(&back).unwrap(), written);
    }
}
