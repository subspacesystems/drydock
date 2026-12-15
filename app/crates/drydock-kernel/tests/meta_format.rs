// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The `source` and `attr` records of native format version 10
//! (`docs/specs/m14-format-source-attr.md`, `docs/format.md`).

use drydock_kernel::format::*;
use drydock_kernel::meta::*;
use drydock_kernel::model::*;
use glam::DVec2;
use proptest::prelude::*;

const V10: &str = "drydock-model 10
material 0 0.5 0.25 0.125 1 \"Oak\" -
source material 0 \"official\" \"oak-red\" \"3\"
material 1 0.5 0.25 0.125 1 \"Ply\" -
stock 1 sheet 1.2192 2.4384
source material 1 \"official\" \"ply-18\" \"2026-12-01\"
material 2 0.5 0.25 0.125 1 \"Paint\" -
definition 0 component \"Chair\"
source definition 0 \"official\" \"chair \\\"A\\\"\" \"2026.12\"
attr 0 \"count\" number 4
attr 0 \"finished\" bool on
attr 0 \"note\" text \"line1\\nline2\"
attr 0 \"seat.height\" length 0.45
definition 1 group \"Shelf\"
attr 1 \"empty\" text \"\"
attr 1 \"glued\" bool off
attr 1 \"offset\" length -0.0125
definition 2 component \"Plain\"
body root
body 0
body 1
body 2
end
";

fn read_err(text: &str) -> ReadError {
    match from_text(text) {
        Ok(_) => panic!("read should fail: {text:?}"),
        Err(e) => e,
    }
}

fn err_at(text: &str, line: usize, kind: ReadErrorKind) {
    assert_eq!(read_err(text), ReadError { line, kind }, "{text:?}");
}

/// A version 10 file with material 0 and definition 0, then `line`, then the end.
fn with_line(line: &str) -> String {
    format!(
        "drydock-model 10\nmaterial 0 1 1 1 1 \"Oak\" -\ndefinition 0 component \"Chair\"\n{line}\nbody root\nbody 0\nend\n"
    )
}

fn v10_model() -> Model {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let oak = m.add_material(Material::new("Oak", [0.5, 0.25, 0.125, 1.0]), &mut log);
    let mut ply = Material::new("Ply", [0.5, 0.25, 0.125, 1.0]);
    ply.stock = Stock::Sheet {
        size: DVec2::new(1.2192, 2.4384),
    };
    let ply = m.add_material(ply, &mut log);
    m.add_material(Material::new("Paint", [0.5, 0.25, 0.125, 1.0]), &mut log);
    let chair = m.add_definition(
        DefinitionInfo {
            name: "Chair".into(),
            group: false,
        },
        &mut log,
    );
    let shelf = m.add_definition(
        DefinitionInfo {
            name: "Shelf".into(),
            group: true,
        },
        &mut log,
    );
    m.add_definition(
        DefinitionInfo {
            name: "Plain".into(),
            group: false,
        },
        &mut log,
    );
    m.set_source(
        SourceTarget::Material(oak),
        Some(Source::new("official", "oak-red", "3")),
        &mut log,
    )
    .unwrap();
    m.set_source(
        SourceTarget::Material(ply),
        Some(Source::new("official", "ply-18", "2026-12-01")),
        &mut log,
    )
    .unwrap();
    m.set_source(
        SourceTarget::Definition(chair),
        Some(Source::new("official", "chair \"A\"", "2026.12")),
        &mut log,
    )
    .unwrap();
    m.set_attr(chair, "seat.height", AttrValue::Length(0.45), &mut log)
        .unwrap();
    m.set_attr(
        chair,
        "note",
        AttrValue::Text("line1\nline2".into()),
        &mut log,
    )
    .unwrap();
    m.set_attr(chair, "finished", AttrValue::Bool(true), &mut log)
        .unwrap();
    m.set_attr(chair, "count", AttrValue::Number(4.0), &mut log)
        .unwrap();
    m.set_attr(shelf, "offset", AttrValue::Length(-0.0125), &mut log)
        .unwrap();
    m.set_attr(shelf, "glued", AttrValue::Bool(false), &mut log)
        .unwrap();
    m.set_attr(shelf, "empty", AttrValue::Text(String::new()), &mut log)
        .unwrap();
    m
}

#[test]
fn the_format_version_is_at_least_ten() {
    const { assert!(FORMAT_VERSION >= 10) };
}

#[test]
fn writes_version_ten_exactly() {
    assert_eq!(to_text(&v10_model()).unwrap(), V10);
}

#[test]
fn reads_version_ten() {
    let m = from_text(V10).unwrap();
    assert_eq!(m, v10_model());
    assert_eq!(
        m.source(SourceTarget::Definition(DefinitionId(0))),
        Some(&Source::new("official", "chair \"A\"", "2026.12"))
    );
    assert_eq!(
        m.attr(DefinitionId(0), "note"),
        Some(&AttrValue::Text("line1\nline2".into()))
    );
    assert_eq!(
        m.attr(DefinitionId(1), "offset"),
        Some(&AttrValue::Length(-0.0125))
    );
    assert_eq!(m.source(SourceTarget::Material(MaterialId(2))), None);
    assert_eq!(m.attrs(DefinitionId(2)).count(), 0);
    assert_eq!(to_text(&m).unwrap(), V10);
}

#[test]
fn a_model_without_meta_keeps_its_lowest_version() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    m.add_material(Material::new("Oak", [1.0; 4]), &mut log);
    m.add_definition(
        DefinitionInfo {
            name: "Chair".into(),
            group: false,
        },
        &mut log,
    );
    let text = to_text(&m).unwrap();
    assert!(text.starts_with("drydock-model 1\n"), "{text}");
    assert!(!text.contains("source") && !text.contains("attr"));
}

#[test]
fn one_attribute_or_one_source_makes_it_version_ten() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let mat = m.add_material(Material::new("Oak", [1.0; 4]), &mut log);
    let d = m.add_definition(
        DefinitionInfo {
            name: "Chair".into(),
            group: false,
        },
        &mut log,
    );
    let mut a = m.clone();
    a.set_attr(d, "width", AttrValue::Length(1.0), &mut log)
        .unwrap();
    let text = to_text(&a).unwrap();
    assert!(text.starts_with("drydock-model 10\n"), "{text}");
    assert!(text.contains("definition 0 component \"Chair\"\nattr 0 \"width\" length 1\n"));

    let mut b = m.clone();
    b.set_source(
        SourceTarget::Material(mat),
        Some(Source::new("official", "oak", "1")),
        &mut log,
    )
    .unwrap();
    let text = to_text(&b).unwrap();
    assert!(text.starts_with("drydock-model 10\n"), "{text}");
    assert!(
        text.contains(
            "material 0 1 1 1 1 \"Oak\" -\nsource material 0 \"official\" \"oak\" \"1\"\n"
        )
    );
}

#[test]
fn texts_are_escaped_like_names() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let d = m.add_definition(
        DefinitionInfo {
            name: "D".into(),
            group: false,
        },
        &mut log,
    );
    m.set_attr(
        d,
        "note",
        AttrValue::Text("a\\b\"c\td\re\u{1}f\u{7f}g é".into()),
        &mut log,
    )
    .unwrap();
    m.set_source(
        SourceTarget::Definition(d),
        Some(Source::new("lib \\ one", "item \"x\"", "v é")),
        &mut log,
    )
    .unwrap();
    let text = to_text(&m).unwrap();
    assert!(
        text.contains("attr 0 \"note\" text \"a\\\\b\\\"c\\td\\re\\u{1}f\\u{7f}g é\"\n"),
        "{text}"
    );
    assert!(
        text.contains("source definition 0 \"lib \\\\ one\" \"item \\\"x\\\"\" \"v é\"\n"),
        "{text}"
    );
    assert_eq!(from_text(&text).unwrap(), m);
}

#[test]
fn files_of_version_nine_and_older_have_no_meta_records() {
    for v in 1..=9 {
        for (line, record) in [
            ("source definition 0 \"official\" \"a\" \"1\"", "source"),
            ("attr 0 \"width\" length 1", "attr"),
        ] {
            let text = format!(
                "drydock-model {v}\ndefinition 0 component \"Chair\"\n{line}\nbody root\nbody 0\nend\n"
            );
            assert_eq!(
                read_err(&text),
                ReadError {
                    line: 3,
                    kind: ReadErrorKind::UnknownRecord
                },
                "{record} in version {v}"
            );
        }
    }
}

#[test]
fn older_files_load_without_meta() {
    let m =
        from_text("drydock-model 9\ndefinition 0 component \"Chair\"\nbody root\nbody 0\nend\n")
            .unwrap();
    assert!(m.meta().is_empty());
    let m = from_text("drydock-model 10\nbody root\nend\n").unwrap();
    assert!(m.meta().is_empty());
}

#[test]
fn the_next_version_is_not_known() {
    err_at(
        &format!("drydock-model {}\nbody root\nend\n", FORMAT_VERSION + 1),
        1,
        ReadErrorKind::UnsupportedVersion(FORMAT_VERSION + 1),
    );
}

#[test]
fn meta_records_may_stand_anywhere_before_end() {
    let text = "drydock-model 10
definition 0 component \"Chair\"
body root
attr 0 \"a\" bool on
body 0
source definition 0 \"official\" \"chair\" \"1\"
attr 0 \"b\" number 2
end
";
    let m = from_text(text).unwrap();
    assert_eq!(m.attr(DefinitionId(0), "a"), Some(&AttrValue::Bool(true)));
    assert_eq!(m.attr(DefinitionId(0), "b"), Some(&AttrValue::Number(2.0)));
    assert!(
        m.source(SourceTarget::Definition(DefinitionId(0)))
            .is_some()
    );
}

#[test]
fn malformed_source_records_are_bad_fields() {
    for line in [
        "source",
        "source definition 0 \"official\" \"a\"",
        "source definition 0 \"official\" \"a\" \"1\" \"x\"",
        "source component 0 \"official\" \"a\" \"1\"",
        "source \"definition\" 0 \"official\" \"a\" \"1\"",
        "source definition x \"official\" \"a\" \"1\"",
        "source definition -1 \"official\" \"a\" \"1\"",
        "source definition 0 official \"a\" \"1\"",
        "source definition 0 \"official\" a \"1\"",
        "source definition 0 \"official\" \"a\" 1",
        "source material 0 \"official\" \"a\" -",
    ] {
        err_at(&with_line(line), 4, ReadErrorKind::BadField);
    }
}

#[test]
fn source_records_the_model_refuses_are_rejected() {
    let long = "a".repeat(MAX_SOURCE_FIELD + 1);
    for (line, error) in [
        (
            "source definition 7 \"official\" \"a\" \"1\"".to_string(),
            ModelError::MissingDefinition(DefinitionId(7)),
        ),
        (
            "source material 7 \"official\" \"a\" \"1\"".to_string(),
            ModelError::MissingMaterial(MaterialId(7)),
        ),
        (
            "source definition 0 \"\" \"a\" \"1\"".to_string(),
            ModelError::BadSource,
        ),
        (
            "source material 0 \"official\" \"a\\u{1}\" \"1\"".to_string(),
            ModelError::BadSource,
        ),
        (
            "source material 0 \"official\" \"a\\nb\" \"1\"".to_string(),
            ModelError::BadSource,
        ),
        (
            format!("source definition 0 \"official\" \"{long}\" \"1\""),
            ModelError::BadSource,
        ),
    ] {
        err_at(&with_line(&line), 4, ReadErrorKind::Rejected(error));
    }
}

#[test]
fn a_second_source_for_one_entity_is_refused() {
    let text = with_line(
        "source definition 0 \"official\" \"a\" \"1\"\nsource material 0 \"official\" \"a\" \"1\"\nsource definition 0 \"official\" \"a\" \"1\"",
    );
    err_at(&text, 6, ReadErrorKind::BadField);
    // One for the definition and one for the material with the same id are fine.
    let m = from_text(&with_line(
        "source definition 0 \"official\" \"a\" \"1\"\nsource material 0 \"official\" \"b\" \"2\"",
    ))
    .unwrap();
    assert_eq!(m.sources().count(), 2);
}

#[test]
fn malformed_attr_records_are_bad_fields() {
    for line in [
        "attr",
        "attr 0 \"width\" length",
        "attr 0 \"width\" length 1 2",
        "attr x \"width\" length 1",
        "attr 0 width length 1",
        "attr 0 \"width\" \"length\" 1",
        "attr 0 \"width\" int 1",
        "attr 0 \"width\" Length 1",
        "attr 0 \"width\" length \"1\"",
        "attr 0 \"width\" length one",
        "attr 0 \"width\" length inf",
        "attr 0 \"width\" number NaN",
        "attr 0 \"width\" number -",
        "attr 0 \"width\" text wide",
        "attr 0 \"width\" text -",
        "attr 0 \"width\" bool yes",
        "attr 0 \"width\" bool \"on\"",
        "attr 0 \"width\" bool true",
    ] {
        err_at(&with_line(line), 4, ReadErrorKind::BadField);
    }
}

#[test]
fn attr_records_the_model_refuses_are_rejected() {
    let long = "x".repeat(MAX_ATTR_TEXT + 1);
    for (line, error) in [
        (
            "attr 7 \"width\" length 1".to_string(),
            ModelError::MissingDefinition(DefinitionId(7)),
        ),
        (
            "attr 0 \"Width\" length 1".to_string(),
            ModelError::BadAttrKey,
        ),
        ("attr 0 \"\" length 1".to_string(), ModelError::BadAttrKey),
        (
            "attr 0 \"a..b\" bool on".to_string(),
            ModelError::BadAttrKey,
        ),
        (
            format!("attr 0 \"note\" text \"{long}\""),
            ModelError::BadAttrValue,
        ),
    ] {
        err_at(&with_line(&line), 4, ReadErrorKind::Rejected(error));
    }
}

#[test]
fn a_second_attr_with_one_key_on_one_definition_is_refused() {
    let text = "drydock-model 10\ndefinition 0 component \"A\"\ndefinition 1 component \"B\"\nattr 0 \"width\" length 1\nattr 1 \"width\" length 2\nattr 0 \"width\" length 1\nbody root\nend\n";
    err_at(text, 6, ReadErrorKind::BadField);
    let m = from_text(
        "drydock-model 10\ndefinition 0 component \"A\"\ndefinition 1 component \"B\"\nattr 0 \"width\" length 1\nattr 1 \"width\" length 2\nbody root\nend\n",
    )
    .unwrap();
    assert_eq!(
        m.attr(DefinitionId(1), "width"),
        Some(&AttrValue::Length(2.0))
    );
}

// ---- property: exact round trips ----

fn key() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_-]{0,6}(\\.[a-z][a-z0-9_-]{0,6}){0,2}"
}

fn field() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9 .\"\\\\/é-]{1,12}"
}

fn value() -> impl Strategy<Value = AttrValue> {
    prop_oneof![
        any::<String>().prop_map(|s| AttrValue::Text(s.chars().take(64).collect())),
        any::<f64>()
            .prop_filter("finite", |v| v.is_finite())
            .prop_map(AttrValue::Number),
        prop_oneof![Just(-0.0), Just(0.1), -100f64..100.0].prop_map(AttrValue::Length),
        any::<bool>().prop_map(AttrValue::Bool),
    ]
}

proptest! {
    #[test]
    fn sources_and_attributes_round_trip_exactly(
        def_sources in proptest::collection::vec(proptest::option::of((field(), field(), field())), 3),
        mat_sources in proptest::collection::vec(proptest::option::of((field(), field(), field())), 2),
        attrs in proptest::collection::vec((0usize..3, key(), value()), 0..12),
    ) {
        let mut m = Model::new();
        let mut log = ModelEdit::new();
        let defs: Vec<DefinitionId> = (0..3)
            .map(|i| {
                m.add_definition(
                    DefinitionInfo { name: format!("D{i}"), group: false },
                    &mut log,
                )
            })
            .collect();
        let mats: Vec<MaterialId> = (0..2)
            .map(|i| m.add_material(Material::new(&format!("M{i}"), [1.0; 4]), &mut log))
            .collect();
        for (d, s) in defs.iter().zip(&def_sources) {
            if let Some((l, i, v)) = s {
                m.set_source(SourceTarget::Definition(*d), Some(Source::new(l, i, v)), &mut log)
                    .unwrap();
            }
        }
        for (mat, s) in mats.iter().zip(&mat_sources) {
            if let Some((l, i, v)) = s {
                m.set_source(SourceTarget::Material(*mat), Some(Source::new(l, i, v)), &mut log)
                    .unwrap();
            }
        }
        for (d, k, v) in &attrs {
            m.set_attr(defs[*d], k, v.clone(), &mut log).unwrap();
        }
        let text = to_text(&m).unwrap();
        let back = from_text(&text).unwrap();
        prop_assert_eq!(&back, &m);
        prop_assert_eq!(to_text(&back).unwrap(), text);
        for d in &defs {
            for ((k1, v1), (k2, v2)) in m.attrs(*d).zip(back.attrs(*d)) {
                prop_assert_eq!(k1, k2);
                match (v1, v2) {
                    (AttrValue::Number(a), AttrValue::Number(b))
                    | (AttrValue::Length(a), AttrValue::Length(b)) => {
                        prop_assert_eq!(a.to_bits(), b.to_bits());
                    }
                    _ => prop_assert_eq!(v1, v2),
                }
            }
        }
    }
}
