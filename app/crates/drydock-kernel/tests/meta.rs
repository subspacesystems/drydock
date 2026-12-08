// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Sources and typed attributes in the model (`docs/specs/m14-format-source-attr.md`).

use drydock_kernel::explode::explode;
use drydock_kernel::meta::*;
use drydock_kernel::model::*;
use drydock_kernel::paint::purge_materials;
use glam::DMat4;
use proptest::prelude::*;

fn definition(model: &mut Model, name: &str, group: bool) -> DefinitionId {
    let mut log = ModelEdit::new();
    model.add_definition(
        DefinitionInfo {
            name: name.into(),
            group,
        },
        &mut log,
    )
}

fn material(model: &mut Model, name: &str) -> MaterialId {
    let mut log = ModelEdit::new();
    model.add_material(Material::new(name, [0.5, 0.25, 0.125, 1.0]), &mut log)
}

fn src(item: &str) -> Source {
    Source::new("official", item, "1")
}

fn text(s: &str) -> AttrValue {
    AttrValue::Text(s.into())
}

/// A model with one component definition and one material, both without sources.
fn base() -> (Model, DefinitionId, MaterialId) {
    let mut m = Model::new();
    let d = definition(&mut m, "Chair", false);
    let mat = material(&mut m, "Oak");
    (m, d, mat)
}

fn place(model: &mut Model, d: DefinitionId) -> InstanceId {
    let mut log = ModelEdit::new();
    model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: d,
                transform: DMat4::IDENTITY,
                name: String::new(),
                material: None,
            },
            &mut log,
        )
        .unwrap()
}

// ---- validity ----

#[test]
fn attribute_keys_follow_the_grammar() {
    let long_good = "a".repeat(MAX_ATTR_KEY);
    for key in [
        "a",
        "width",
        "shop.finish",
        "board.rip-width_2",
        "a1.b2.c3",
        "a-",
        "a_",
        "x.y-z_0",
        long_good.as_str(),
    ] {
        assert!(attr_key_is_good(key), "{key:?} should be good");
    }
    let long_bad = "a".repeat(MAX_ATTR_KEY + 1);
    for key in [
        "",
        "Width",
        "wIdth",
        "1a",
        "_a",
        "-a",
        ".a",
        "a.",
        "a..b",
        "a.1b",
        "a._b",
        "a b",
        "a/b",
        "a:b",
        "é",
        "a\n",
        long_bad.as_str(),
    ] {
        assert!(!attr_key_is_good(key), "{key:?} should be bad");
    }
}

#[test]
fn source_fields_must_be_short_printable_and_not_empty() {
    assert!(source_is_good(&Source::new("official", "oak-chair", "3")));
    assert!(source_is_good(&Source::new(
        "lib",
        "Eiche ü \"x\" \\",
        "2026-12-01"
    )));
    let at_limit = "ü".repeat(MAX_SOURCE_FIELD / 2);
    assert_eq!(at_limit.len(), MAX_SOURCE_FIELD);
    assert!(source_is_good(&Source::new(
        &at_limit, &at_limit, &at_limit
    )));
    let over = "a".repeat(MAX_SOURCE_FIELD + 1);
    for bad in [
        Source::new("", "a", "1"),
        Source::new("a", "", "1"),
        Source::new("a", "b", ""),
        Source::new(&over, "a", "1"),
        Source::new("a", &over, "1"),
        Source::new("a", "b", &over),
        Source::new("a\nb", "c", "1"),
        Source::new("a", "b\tc", "1"),
        Source::new("a", "b", "1\u{7f}"),
        Source::new("a", "b\u{0}", "1"),
        Source::new("a", "b\u{85}", "1"),
    ] {
        assert!(!source_is_good(&bad), "{bad:?} should be bad");
    }
}

#[test]
fn attribute_values_must_be_finite_and_texts_short() {
    for good in [
        text(""),
        text("any \"text\"\nwith\tcontrols\u{1}"),
        AttrValue::Text("x".repeat(MAX_ATTR_TEXT)),
        AttrValue::Number(0.0),
        AttrValue::Number(-1e300),
        AttrValue::Length(-0.5),
        AttrValue::Length(-0.0),
        AttrValue::Bool(true),
        AttrValue::Bool(false),
    ] {
        assert!(attr_value_is_good(&good), "{good:?} should be good");
    }
    for bad in [
        AttrValue::Text("x".repeat(MAX_ATTR_TEXT + 1)),
        AttrValue::Number(f64::NAN),
        AttrValue::Number(f64::INFINITY),
        AttrValue::Length(f64::NEG_INFINITY),
        AttrValue::Length(f64::NAN),
    ] {
        assert!(!attr_value_is_good(&bad), "{bad:?} should be bad");
    }
}

// ---- sources ----

#[test]
fn a_new_model_has_no_sources_or_attributes() {
    let (m, d, mat) = base();
    assert!(m.meta().is_empty());
    assert_eq!(m.source(SourceTarget::Definition(d)), None);
    assert_eq!(m.source(SourceTarget::Material(mat)), None);
    assert_eq!(m.sources().count(), 0);
    assert_eq!(m.attrs(d).count(), 0);
    assert_eq!(m.attr(d, "width"), None);
    assert_eq!(m.source(SourceTarget::Definition(DefinitionId(99))), None);
    assert_eq!(m.attrs(DefinitionId(99)).count(), 0);
}

#[test]
fn set_source_records_one_change_per_call() {
    let (mut m, d, mat) = base();
    let target = SourceTarget::Definition(d);
    let mut log = ModelEdit::new();
    m.set_source(target, Some(src("chair")), &mut log).unwrap();
    assert_eq!(m.source(target), Some(&src("chair")));
    assert_eq!(
        log.records,
        vec![ModelRecord::Meta(MetaRecord::SetSource {
            target,
            from: None,
            to: Some(src("chair")),
        })]
    );

    let mut log = ModelEdit::new();
    m.set_source(target, Some(src("chair-2")), &mut log)
        .unwrap();
    assert_eq!(
        log.records,
        vec![ModelRecord::Meta(MetaRecord::SetSource {
            target,
            from: Some(src("chair")),
            to: Some(src("chair-2")),
        })]
    );

    let mat_target = SourceTarget::Material(mat);
    let mut log = ModelEdit::new();
    m.set_source(mat_target, Some(src("oak")), &mut log)
        .unwrap();
    assert_eq!(m.source(mat_target), Some(&src("oak")));
    assert_eq!(log.records.len(), 1);
    assert!(!m.meta().is_empty());
}

#[test]
fn an_unchanged_source_records_nothing() {
    let (mut m, d, _) = base();
    let target = SourceTarget::Definition(d);
    let mut log = ModelEdit::new();
    m.set_source(target, None, &mut log).unwrap();
    assert!(log.is_empty());
    m.set_source(target, Some(src("chair")), &mut log).unwrap();
    let mut log = ModelEdit::new();
    m.set_source(target, Some(src("chair")), &mut log).unwrap();
    assert!(log.is_empty());
}

#[test]
fn setting_none_removes_the_source() {
    let (mut m, d, mat) = base();
    let fresh = m.clone();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    m.set_source(SourceTarget::Material(mat), Some(src("oak")), &mut log)
        .unwrap();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), None, &mut log)
        .unwrap();
    m.set_source(SourceTarget::Material(mat), None, &mut log)
        .unwrap();
    assert_eq!(
        log.records[0],
        ModelRecord::Meta(MetaRecord::SetSource {
            target: SourceTarget::Definition(d),
            from: Some(src("chair")),
            to: None,
        })
    );
    assert_eq!(m.source(SourceTarget::Definition(d)), None);
    assert!(m.meta().is_empty());
    assert_eq!(m, fresh);
}

#[test]
fn sources_list_definitions_then_materials_in_id_order() {
    let mut m = Model::new();
    let d0 = definition(&mut m, "A", false);
    let d1 = definition(&mut m, "B", false);
    let m0 = material(&mut m, "Oak");
    let m1 = material(&mut m, "Ash");
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Material(m1), Some(src("ash")), &mut log)
        .unwrap();
    m.set_source(SourceTarget::Definition(d1), Some(src("b")), &mut log)
        .unwrap();
    m.set_source(SourceTarget::Material(m0), Some(src("oak")), &mut log)
        .unwrap();
    m.set_source(SourceTarget::Definition(d0), Some(src("a")), &mut log)
        .unwrap();
    let listed: Vec<(SourceTarget, String)> =
        m.sources().map(|(t, s)| (t, s.item.clone())).collect();
    assert_eq!(
        listed,
        vec![
            (SourceTarget::Definition(d0), "a".to_string()),
            (SourceTarget::Definition(d1), "b".to_string()),
            (SourceTarget::Material(m0), "oak".to_string()),
            (SourceTarget::Material(m1), "ash".to_string()),
        ]
    );
}

#[test]
fn set_source_errors_change_nothing() {
    let (mut m, d, _) = base();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.set_source(
            SourceTarget::Definition(DefinitionId(9)),
            Some(src("x")),
            &mut log
        ),
        Err(ModelError::MissingDefinition(DefinitionId(9)))
    );
    assert_eq!(
        m.set_source(
            SourceTarget::Material(MaterialId(9)),
            Some(src("x")),
            &mut log
        ),
        Err(ModelError::MissingMaterial(MaterialId(9)))
    );
    assert_eq!(
        m.set_source(
            SourceTarget::Definition(d),
            Some(Source::new("official", "", "1")),
            &mut log
        ),
        Err(ModelError::BadSource)
    );
    assert_eq!(
        m.set_source(
            SourceTarget::Definition(d),
            Some(Source::new("official", "a\nb", "1")),
            &mut log
        ),
        Err(ModelError::BadSource)
    );
    assert!(log.is_empty());
    assert_eq!(m, before);
    assert_eq!(m.source(SourceTarget::Definition(d)), Some(&src("chair")));
}

// ---- attributes ----

#[test]
fn set_attr_adds_and_replaces_with_one_record_each() {
    let (mut m, d, _) = base();
    let mut log = ModelEdit::new();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    assert_eq!(m.attr(d, "width"), Some(&AttrValue::Length(0.5)));
    assert_eq!(
        log.records,
        vec![ModelRecord::Meta(MetaRecord::SetAttr {
            definition: d,
            key: "width".into(),
            from: None,
            to: Some(AttrValue::Length(0.5)),
        })]
    );
    let mut log = ModelEdit::new();
    m.set_attr(d, "width", text("wide"), &mut log).unwrap();
    assert_eq!(m.attr(d, "width"), Some(&text("wide")));
    assert_eq!(
        log.records,
        vec![ModelRecord::Meta(MetaRecord::SetAttr {
            definition: d,
            key: "width".into(),
            from: Some(AttrValue::Length(0.5)),
            to: Some(text("wide")),
        })]
    );
}

#[test]
fn an_unchanged_attribute_records_nothing() {
    let (mut m, d, _) = base();
    let mut log = ModelEdit::new();
    m.set_attr(d, "count", AttrValue::Number(4.0), &mut log)
        .unwrap();
    let mut log = ModelEdit::new();
    m.set_attr(d, "count", AttrValue::Number(4.0), &mut log)
        .unwrap();
    assert!(log.is_empty());
    // A different type with the same number is a change.
    m.set_attr(d, "count", AttrValue::Length(4.0), &mut log)
        .unwrap();
    assert_eq!(log.records.len(), 1);
}

#[test]
fn attributes_list_in_key_byte_order_per_definition() {
    let mut m = Model::new();
    let a = definition(&mut m, "A", false);
    let b = definition(&mut m, "B", false);
    let mut log = ModelEdit::new();
    for key in ["shop.finish", "a-b", "a.b", "zeta", "a_b", "a"] {
        m.set_attr(a, key, AttrValue::Bool(true), &mut log).unwrap();
    }
    m.set_attr(b, "only", AttrValue::Number(1.0), &mut log)
        .unwrap();
    let keys: Vec<&str> = m.attrs(a).map(|(k, _)| k).collect();
    assert_eq!(keys, vec!["a", "a-b", "a.b", "a_b", "shop.finish", "zeta"]);
    let b_attrs: Vec<(&str, &AttrValue)> = m.attrs(b).collect();
    assert_eq!(b_attrs, vec![("only", &AttrValue::Number(1.0))]);
    assert_eq!(m.attr(b, "a"), None);
}

#[test]
fn set_attr_errors_change_nothing() {
    let (mut m, d, _) = base();
    let mut log = ModelEdit::new();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.set_attr(DefinitionId(9), "width", AttrValue::Length(1.0), &mut log),
        Err(ModelError::MissingDefinition(DefinitionId(9)))
    );
    assert_eq!(
        m.set_attr(d, "Width", AttrValue::Length(1.0), &mut log),
        Err(ModelError::BadAttrKey)
    );
    assert_eq!(
        m.set_attr(d, "", AttrValue::Length(1.0), &mut log),
        Err(ModelError::BadAttrKey)
    );
    assert_eq!(
        m.set_attr(d, "width", AttrValue::Length(f64::NAN), &mut log),
        Err(ModelError::BadAttrValue)
    );
    assert_eq!(
        m.set_attr(d, "height", AttrValue::Number(f64::INFINITY), &mut log),
        Err(ModelError::BadAttrValue)
    );
    assert_eq!(
        m.set_attr(
            d,
            "note",
            AttrValue::Text("x".repeat(MAX_ATTR_TEXT + 1)),
            &mut log
        ),
        Err(ModelError::BadAttrValue)
    );
    assert!(log.is_empty());
    assert_eq!(m, before);
}

#[test]
fn remove_attr_returns_the_old_value() {
    let (mut m, d, _) = base();
    let fresh = m.clone();
    let mut log = ModelEdit::new();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.remove_attr(d, "width", &mut log),
        Ok(Some(AttrValue::Length(0.5)))
    );
    assert_eq!(
        log.records,
        vec![ModelRecord::Meta(MetaRecord::SetAttr {
            definition: d,
            key: "width".into(),
            from: Some(AttrValue::Length(0.5)),
            to: None,
        })]
    );
    assert_eq!(m.attr(d, "width"), None);
    assert_eq!(m.attrs(d).count(), 0);
    // No empty attribute map is left behind.
    assert!(m.meta().is_empty());
    assert_eq!(m, fresh);

    let mut log = ModelEdit::new();
    assert_eq!(m.remove_attr(d, "width", &mut log), Ok(None));
    assert_eq!(m.remove_attr(d, "Not A Key", &mut log), Ok(None));
    assert!(log.is_empty());
    assert_eq!(
        m.remove_attr(DefinitionId(9), "width", &mut log),
        Err(ModelError::MissingDefinition(DefinitionId(9)))
    );
}

#[test]
fn models_differing_only_in_sources_or_attributes_are_not_equal() {
    let (mut a, d, mat) = base();
    let b = a.clone();
    let mut log = ModelEdit::new();
    a.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    assert_ne!(a, b);
    let (mut c, _, _) = base();
    c.set_source(SourceTarget::Material(mat), Some(src("oak")), &mut log)
        .unwrap();
    assert_ne!(c, b);
}

#[test]
fn meta_changes_bump_the_revision() {
    let (mut m, d, _) = base();
    let mut log = ModelEdit::new();
    let r0 = m.revision();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    let r1 = m.revision();
    assert_ne!(r0, r1);
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    assert_ne!(m.revision(), r1);
}

// ---- records and undo ----

#[test]
fn undo_and_redo_restore_sources_and_attributes() {
    let (mut m, d, mat) = base();
    let before = m.clone();
    let mut undo = UndoStack::new();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    m.set_source(SourceTarget::Material(mat), Some(src("oak")), &mut log)
        .unwrap();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    m.set_attr(d, "finished", AttrValue::Bool(true), &mut log)
        .unwrap();
    undo.push("Insert", log);
    let after = m.clone();

    let mut log = ModelEdit::new();
    m.set_attr(d, "width", AttrValue::Length(0.75), &mut log)
        .unwrap();
    m.remove_attr(d, "finished", &mut log).unwrap();
    m.set_source(SourceTarget::Material(mat), None, &mut log)
        .unwrap();
    undo.push("Edit", log);
    let edited = m.clone();

    undo.undo(&mut m).unwrap();
    assert_eq!(m, after);
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
    assert!(m.meta().is_empty());
    undo.redo(&mut m).unwrap();
    assert_eq!(m, after);
    undo.redo(&mut m).unwrap();
    assert_eq!(m, edited);
    assert_eq!(m.attr(d, "width"), Some(&AttrValue::Length(0.75)));
    assert_eq!(m.attr(d, "finished"), None);
}

#[test]
fn records_that_do_not_match_or_name_nothing_are_refused() {
    let (mut m, d, mat) = base();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    let before = m.clone();

    let cases = [
        (
            MetaRecord::SetSource {
                target: SourceTarget::Definition(d),
                from: None,
                to: Some(src("x")),
            },
            ModelError::Mismatch,
        ),
        (
            MetaRecord::SetSource {
                target: SourceTarget::Material(mat),
                from: Some(src("oak")),
                to: None,
            },
            ModelError::Mismatch,
        ),
        (
            MetaRecord::SetSource {
                target: SourceTarget::Material(MaterialId(9)),
                from: None,
                to: Some(src("x")),
            },
            ModelError::MissingMaterial(MaterialId(9)),
        ),
        (
            MetaRecord::SetSource {
                target: SourceTarget::Material(mat),
                from: None,
                to: Some(Source::new("", "x", "1")),
            },
            ModelError::BadSource,
        ),
        (
            MetaRecord::SetAttr {
                definition: d,
                key: "width".into(),
                from: Some(AttrValue::Length(0.25)),
                to: None,
            },
            ModelError::Mismatch,
        ),
        (
            MetaRecord::SetAttr {
                definition: d,
                key: "height".into(),
                from: Some(AttrValue::Length(0.5)),
                to: Some(AttrValue::Length(1.0)),
            },
            ModelError::Mismatch,
        ),
        (
            MetaRecord::SetAttr {
                definition: DefinitionId(9),
                key: "width".into(),
                from: None,
                to: Some(AttrValue::Length(1.0)),
            },
            ModelError::MissingDefinition(DefinitionId(9)),
        ),
        (
            MetaRecord::SetAttr {
                definition: d,
                key: "Height".into(),
                from: None,
                to: Some(AttrValue::Length(1.0)),
            },
            ModelError::BadAttrKey,
        ),
        (
            MetaRecord::SetAttr {
                definition: d,
                key: "height".into(),
                from: None,
                to: Some(AttrValue::Number(f64::NAN)),
            },
            ModelError::BadAttrValue,
        ),
    ];
    for (record, error) in cases {
        assert_eq!(
            m.apply(&ModelRecord::Meta(record.clone())),
            Err(error),
            "{record:?}"
        );
        assert_eq!(m, before, "{record:?}");
    }
}

#[test]
fn applying_a_record_and_its_inverse_returns_to_the_start() {
    let (mut m, d, mat) = base();
    let start = m.clone();
    let records = [
        MetaRecord::SetSource {
            target: SourceTarget::Material(mat),
            from: None,
            to: Some(src("oak")),
        },
        MetaRecord::SetAttr {
            definition: d,
            key: "shop.finish".into(),
            from: None,
            to: Some(text("oil")),
        },
    ];
    for record in records {
        let record = ModelRecord::Meta(record);
        m.apply(&record).unwrap();
        assert_ne!(m, start);
        m.apply(&record.inverse()).unwrap();
        assert_eq!(m, start);
    }
}

// ---- removing what carries sources or attributes ----

#[test]
fn a_raw_remove_record_refuses_a_definition_with_meta() {
    let (mut m, d, _) = base();
    let info = m.definition(d).unwrap().clone();
    let mut log = ModelEdit::new();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    let before = m.clone();
    assert_eq!(
        m.apply(&ModelRecord::RemoveDefinition(d, info.clone())),
        Err(ModelError::DefinitionHasMeta(d))
    );
    assert_eq!(m, before);

    let (mut m, d, _) = base();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    assert_eq!(
        m.apply(&ModelRecord::RemoveDefinition(d, info)),
        Err(ModelError::DefinitionHasMeta(d))
    );
}

#[test]
fn a_raw_remove_record_refuses_a_material_with_a_source() {
    let (mut m, _, mat) = base();
    let data = m.material(mat).unwrap().clone();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Material(mat), Some(src("oak")), &mut log)
        .unwrap();
    let before = m.clone();
    assert_eq!(
        m.apply(&ModelRecord::RemoveMaterial(mat, data)),
        Err(ModelError::MaterialHasSource(mat))
    );
    assert_eq!(m, before);
}

#[test]
fn remove_definition_clears_meta_first_and_undo_brings_it_back() {
    let (mut m, d, _) = base();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    m.set_attr(d, "count", AttrValue::Number(2.0), &mut log)
        .unwrap();
    let before = m.clone();

    let mut log = ModelEdit::new();
    m.remove_definition(d, &mut log).unwrap();
    assert_eq!(m.definition(d), None);
    assert!(m.meta().is_empty());
    assert_eq!(log.records.len(), 4);
    assert!(matches!(
        log.records.last(),
        Some(ModelRecord::RemoveDefinition(id, _)) if *id == d
    ));
    for record in &log.records[..3] {
        assert!(matches!(record, ModelRecord::Meta(_)), "{record:?}");
    }
    m.apply_edit(&log.inverse()).unwrap();
    assert_eq!(m, before);
}

#[test]
fn a_failed_remove_definition_keeps_its_meta_and_logs_nothing() {
    let (mut m, d, _) = base();
    place(&mut m, d);
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(d), Some(src("chair")), &mut log)
        .unwrap();
    m.set_attr(d, "width", AttrValue::Length(0.5), &mut log)
        .unwrap();
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.remove_definition(d, &mut log),
        Err(ModelError::DefinitionInUse(d))
    );
    assert!(log.is_empty());
    assert_eq!(m, before);
}

#[test]
fn remove_material_clears_its_source_first_and_undo_brings_it_back() {
    let (mut m, _, mat) = base();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Material(mat), Some(src("oak")), &mut log)
        .unwrap();
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.remove_material(mat, &mut log).unwrap();
    assert_eq!(m.material(mat), None);
    assert!(m.meta().is_empty());
    assert_eq!(log.records.len(), 2);
    m.apply_edit(&log.inverse()).unwrap();
    assert_eq!(m, before);
}

#[test]
fn a_failed_remove_material_keeps_its_source_and_logs_nothing() {
    let (mut m, d, mat) = base();
    let mut log = ModelEdit::new();
    let i = place(&mut m, d);
    let mut instance = m.root().instance(i).unwrap().clone();
    instance.material = Some(mat);
    m.set_instance(BodyId::Root, i, instance, &mut log).unwrap();
    m.set_source(SourceTarget::Material(mat), Some(src("oak")), &mut log)
        .unwrap();
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.remove_material(mat, &mut log),
        Err(ModelError::MaterialInUse(mat))
    );
    assert!(log.is_empty());
    assert_eq!(m, before);
}

#[test]
fn exploding_a_group_with_meta_works_and_undoes() {
    let mut m = Model::new();
    let g = definition(&mut m, "Group", true);
    let i = place(&mut m, g);
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Definition(g), Some(src("group")), &mut log)
        .unwrap();
    m.set_attr(g, "shop.finish", text("oil"), &mut log).unwrap();
    let before = m.clone();
    let mut undo = UndoStack::new();
    explode(&mut m, BodyId::Root, i, &mut undo, "Explode").unwrap();
    assert_eq!(m.definition(g), None);
    assert!(m.meta().is_empty());
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
}

#[test]
fn purging_a_material_with_a_source_works_and_undoes() {
    let (mut m, _, mat) = base();
    let mut log = ModelEdit::new();
    m.set_source(SourceTarget::Material(mat), Some(src("oak")), &mut log)
        .unwrap();
    let before = m.clone();
    let mut undo = UndoStack::new();
    assert_eq!(
        purge_materials(&mut m, &mut undo, "Purge").unwrap(),
        vec![mat]
    );
    assert_eq!(m.material(mat), None);
    assert!(m.meta().is_empty());
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
}

// ---- property: any sequence of edits undoes exactly ----

#[derive(Clone, Debug)]
enum Op {
    Source(usize, Option<u8>),
    Set(usize, usize, AttrValue),
    Remove(usize, usize),
}

const KEYS: [&str; 4] = ["width", "shop.finish", "a", "board.rip-width"];

fn value() -> impl Strategy<Value = AttrValue> {
    prop_oneof![
        "[a-z \"\\\\\n]{0,8}".prop_map(AttrValue::Text),
        (-1e6f64..1e6).prop_map(AttrValue::Number),
        (-10f64..10.0).prop_map(AttrValue::Length),
        any::<bool>().prop_map(AttrValue::Bool),
    ]
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0usize..4, proptest::option::of(0u8..3)).prop_map(|(t, s)| Op::Source(t, s)),
        (0usize..2, 0usize..KEYS.len(), value()).prop_map(|(d, k, v)| Op::Set(d, k, v)),
        (0usize..2, 0usize..KEYS.len()).prop_map(|(d, k)| Op::Remove(d, k)),
    ]
}

proptest! {
    #[test]
    fn any_edit_sequence_undoes_to_the_start(ops in proptest::collection::vec(op(), 0..24)) {
        let mut m = Model::new();
        let defs = [definition(&mut m, "A", false), definition(&mut m, "B", true)];
        let mats = [material(&mut m, "Oak"), material(&mut m, "Ash")];
        let targets = [
            SourceTarget::Definition(defs[0]),
            SourceTarget::Definition(defs[1]),
            SourceTarget::Material(mats[0]),
            SourceTarget::Material(mats[1]),
        ];
        let start = m.clone();
        let mut log = ModelEdit::new();
        for op in &ops {
            match op {
                Op::Source(t, s) => {
                    let source = s.map(|n| Source::new("official", &format!("item-{n}"), "1"));
                    m.set_source(targets[*t], source.clone(), &mut log).unwrap();
                    prop_assert_eq!(m.source(targets[*t]), source.as_ref());
                }
                Op::Set(d, k, v) => {
                    m.set_attr(defs[*d], KEYS[*k], v.clone(), &mut log).unwrap();
                    prop_assert_eq!(m.attr(defs[*d], KEYS[*k]), Some(v));
                }
                Op::Remove(d, k) => {
                    m.remove_attr(defs[*d], KEYS[*k], &mut log).unwrap();
                    prop_assert_eq!(m.attr(defs[*d], KEYS[*k]), None);
                }
            }
        }
        let end = m.clone();
        m.apply_edit(&log.inverse()).unwrap();
        prop_assert_eq!(&m, &start);
        m.apply_edit(&log).unwrap();
        prop_assert_eq!(&m, &end);
    }
}
