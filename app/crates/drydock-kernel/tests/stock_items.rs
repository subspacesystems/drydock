// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Stock items and "made from" in the model (`docs/specs/m14-stock-items.md`).

use drydock_kernel::explode::explode;
use drydock_kernel::meta::*;
use drydock_kernel::model::*;
use drydock_kernel::paint::{purge_materials, unused_materials};
use drydock_kernel::stock_items::*;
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

/// A 2x4: 1.5 x 3.5 in, sold in 8 and 10 ft lengths.
fn two_by_four() -> StockItem {
    let mut item = StockItem::board("2x4 SPF", 0.0381, 0.0889);
    item.nominal = "2x4".into();
    item.kind = StockKind::Board {
        width: 0.0889,
        lengths: vec![2.4384, 3.048],
    };
    item
}

/// 3/4 in plywood in 4 x 8 ft sheets.
fn plywood() -> StockItem {
    StockItem::sheet("3/4 plywood", 0.01905, 2.4384, 1.2192)
}

fn add(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

fn made_from(model: &mut Model, d: DefinitionId, s: Option<StockId>) {
    model.set_made_from(d, s, &mut ModelEdit::new()).unwrap();
}

fn stock_record(record: StockRecord) -> ModelRecord {
    ModelRecord::Stock(record)
}

/// Apply `record`, expect `error`, and check that nothing changed.
fn refused(model: &mut Model, record: StockRecord, error: ModelError) {
    let before = model.clone();
    let revision = model.revision();
    assert_eq!(
        model.apply(&stock_record(record.clone())),
        Err(error),
        "{record:?}"
    );
    assert_eq!(*model, before, "{record:?}");
    assert_eq!(model.revision(), revision, "{record:?}");
}

// ---- validity ----

#[test]
fn the_constructors_fill_in_defaults() {
    let b = StockItem::board("2x4", 0.0381, 0.0889);
    assert_eq!(b.name, "2x4");
    assert_eq!(b.nominal, "2x4");
    assert_eq!(b.thickness, 0.0381);
    assert_eq!(
        b.kind,
        StockKind::Board {
            width: 0.0889,
            lengths: vec![]
        }
    );
    assert_eq!(b.grain, Grain::Length);
    assert_eq!(b.material, None);
    assert_eq!(b.source, None);
    let s = StockItem::sheet("Ply", 0.018, 2.44, 1.22);
    assert_eq!(s.nominal, "Ply");
    assert_eq!(
        s.kind,
        StockKind::Sheet {
            length: 2.44,
            width: 1.22
        }
    );
    assert_eq!(s.grain, Grain::Length);
    assert_eq!((s.material, s.source), (None, None));
}

#[test]
fn good_items_need_a_name_and_positive_finite_sizes() {
    assert!(stock_item_is_good(&two_by_four()));
    assert!(stock_item_is_good(&plywood()));
    assert!(stock_item_is_good(&StockItem::board("x", 1e-9, 1e-9)));

    let with = |f: &dyn Fn(&mut StockItem)| {
        let mut item = two_by_four();
        f(&mut item);
        stock_item_is_good(&item)
    };
    assert!(!with(&|i| i.name = String::new()));
    assert!(!with(&|i| i.name = " \t\n".into()));
    assert!(
        !with(&|i| i.name = "\u{2003}".into()),
        "an em space is whitespace"
    );
    assert!(with(&|i| i.name = " a ".into()));
    assert!(
        with(&|i| i.nominal = String::new()),
        "the nominal may be empty"
    );
    assert!(with(&|i| i.grain = Grain::None));
    assert!(with(&|i| i.grain = Grain::Width));
    assert!(
        with(&|i| i.material = Some(MaterialId(99))),
        "the material is the model's business"
    );
    assert!(
        with(&|i| i.source = Some(Source::new("", "", ""))),
        "the source is checked on its own"
    );
    for bad in [0.0, -0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(!with(&|i| i.thickness = bad), "thickness {bad}");
        assert!(
            !with(&|i| i.kind = StockKind::Board {
                width: bad,
                lengths: vec![]
            }),
            "width {bad}"
        );
        assert!(
            !with(&|i| i.kind = StockKind::Board {
                width: 0.1,
                lengths: vec![2.0, bad]
            }),
            "length {bad}"
        );
        assert!(
            !with(&|i| i.kind = StockKind::Sheet {
                length: bad,
                width: 1.0
            }),
            "sheet length {bad}"
        );
        assert!(
            !with(&|i| i.kind = StockKind::Sheet {
                length: 1.0,
                width: bad
            }),
            "sheet width {bad}"
        );
    }
}

#[test]
fn a_board_lists_at_most_64_lengths() {
    assert_eq!(MAX_STOCK_LENGTHS, 64);
    let lengths = |n: usize| {
        let mut item = two_by_four();
        item.kind = StockKind::Board {
            width: 0.0889,
            lengths: (1..=n).map(|k| k as f64 * 0.3).collect(),
        };
        item
    };
    assert!(stock_item_is_good(&lengths(64)));
    assert!(!stock_item_is_good(&lengths(65)));
    // Repeats and any order are fine.
    let mut item = two_by_four();
    item.kind = StockKind::Board {
        width: 0.0889,
        lengths: vec![3.0, 2.0, 3.0],
    };
    assert!(stock_item_is_good(&item));
}

// ---- adding, reading, editing ----

#[test]
fn a_new_model_has_no_stock() {
    let mut m = Model::new();
    assert_eq!(m.stock_items().count(), 0);
    assert_eq!(m.stock_item(StockId(0)), None);
    let d = definition(&mut m, "Leg", false);
    assert_eq!(m.made_from(d), None);
    assert_eq!(m.made_from_entries().count(), 0);
    assert!(m.made_from_stock(StockId(0)).is_empty());
}

#[test]
fn add_stock_item_logs_one_record_and_hands_out_ids_in_order() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let a = m.add_stock_item(two_by_four(), &mut log).unwrap();
    let b = m.add_stock_item(plywood(), &mut log).unwrap();
    assert_eq!((a, b), (StockId(0), StockId(1)));
    assert_eq!(
        log.records,
        vec![
            stock_record(StockRecord::AddStock(a, two_by_four())),
            stock_record(StockRecord::AddStock(b, plywood())),
        ]
    );
    assert_eq!(m.stock_item(a), Some(&two_by_four()));
    assert_eq!(m.stock_item(b), Some(&plywood()));
    let listed: Vec<(StockId, StockItem)> =
        m.stock_items().map(|(id, i)| (id, i.clone())).collect();
    assert_eq!(listed, vec![(a, two_by_four()), (b, plywood())]);
}

#[test]
fn an_item_can_carry_a_material_and_a_source() {
    let mut m = Model::new();
    let spf = material(&mut m, "SPF");
    let mut item = two_by_four();
    item.material = Some(spf);
    item.source = Some(Source::new("official", "stock/us/lumber/2x4-spf", "1"));
    let id = add(&mut m, item.clone());
    assert_eq!(m.stock_item(id), Some(&item));
}

#[test]
fn ids_are_never_reused() {
    let mut m = Model::new();
    let a = add(&mut m, two_by_four());
    let mut log = ModelEdit::new();
    assert_eq!(m.remove_stock_item(a, &mut log), Ok(two_by_four()));
    let b = add(&mut m, plywood());
    assert_eq!(b, StockId(1));
    // A raw record may use any free id; the next handed out goes past it.
    m.apply(&stock_record(StockRecord::AddStock(StockId(7), plywood())))
        .unwrap();
    assert_eq!(add(&mut m, plywood()), StockId(8));
}

#[test]
fn add_errors_change_nothing() {
    let mut m = Model::new();
    let before = m.clone();
    let mut log = ModelEdit::new();
    let mut blank = two_by_four();
    blank.name = "  ".into();
    assert_eq!(
        m.add_stock_item(blank, &mut log),
        Err(ModelError::BadStockItem)
    );
    let mut bad_source = two_by_four();
    bad_source.source = Some(Source::new("official", "", "1"));
    assert_eq!(
        m.add_stock_item(bad_source, &mut log),
        Err(ModelError::BadSource)
    );
    let mut no_material = two_by_four();
    no_material.material = Some(MaterialId(4));
    assert_eq!(
        m.add_stock_item(no_material, &mut log),
        Err(ModelError::MissingMaterial(MaterialId(4)))
    );
    assert!(log.is_empty());
    assert_eq!(m, before);
    assert_eq!(add(&mut m, two_by_four()), StockId(0));
}

#[test]
fn set_stock_item_replaces_the_whole_item_in_one_record() {
    let mut m = Model::new();
    let oak = material(&mut m, "Oak");
    let id = add(&mut m, two_by_four());
    let mut to = plywood();
    to.grain = Grain::None;
    to.material = Some(oak);
    to.source = Some(Source::new("official", "ply", "2"));
    let mut log = ModelEdit::new();
    m.set_stock_item(id, to.clone(), &mut log).unwrap();
    assert_eq!(
        log.records,
        vec![stock_record(StockRecord::SetStock {
            id,
            from: two_by_four(),
            to: to.clone(),
        })]
    );
    assert_eq!(m.stock_item(id), Some(&to));

    let mut again = ModelEdit::new();
    m.set_stock_item(id, to.clone(), &mut again).unwrap();
    assert!(again.is_empty(), "an unchanged item records nothing");
}

#[test]
fn set_stock_item_errors_change_nothing() {
    let mut m = Model::new();
    let id = add(&mut m, two_by_four());
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.set_stock_item(StockId(5), plywood(), &mut log),
        Err(ModelError::MissingStock(StockId(5)))
    );
    let mut bad = plywood();
    bad.thickness = 0.0;
    assert_eq!(
        m.set_stock_item(id, bad, &mut log),
        Err(ModelError::BadStockItem)
    );
    let mut bad_source = plywood();
    bad_source.source = Some(Source::new("official", "ply\n", "1"));
    assert_eq!(
        m.set_stock_item(id, bad_source, &mut log),
        Err(ModelError::BadSource)
    );
    let mut no_material = plywood();
    no_material.material = Some(MaterialId(3));
    assert_eq!(
        m.set_stock_item(id, no_material, &mut log),
        Err(ModelError::MissingMaterial(MaterialId(3)))
    );
    assert!(log.is_empty());
    assert_eq!(m, before);
}

// ---- made from ----

#[test]
fn made_from_is_set_listed_and_cleared_one_record_at_a_time() {
    let mut m = Model::new();
    let legs = definition(&mut m, "Leg", false);
    let top = definition(&mut m, "Top", true);
    let rail = definition(&mut m, "Rail", false);
    let lumber = add(&mut m, two_by_four());
    let ply = add(&mut m, plywood());

    let mut log = ModelEdit::new();
    m.set_made_from(rail, Some(lumber), &mut log).unwrap();
    m.set_made_from(legs, Some(lumber), &mut log).unwrap();
    m.set_made_from(top, Some(ply), &mut log).unwrap();
    assert_eq!(
        log.records,
        vec![
            stock_record(StockRecord::SetMadeFrom {
                definition: rail,
                from: None,
                to: Some(lumber)
            }),
            stock_record(StockRecord::SetMadeFrom {
                definition: legs,
                from: None,
                to: Some(lumber)
            }),
            stock_record(StockRecord::SetMadeFrom {
                definition: top,
                from: None,
                to: Some(ply)
            }),
        ]
    );
    assert_eq!(m.made_from(legs), Some(lumber));
    assert_eq!(m.made_from(top), Some(ply));
    assert_eq!(
        m.made_from_entries().collect::<Vec<_>>(),
        vec![(legs, lumber), (top, ply), (rail, lumber)]
    );
    assert_eq!(m.made_from_stock(lumber), vec![legs, rail]);
    assert_eq!(m.made_from_stock(ply), vec![top]);
    assert!(m.made_from_stock(StockId(9)).is_empty());

    let mut same = ModelEdit::new();
    m.set_made_from(legs, Some(lumber), &mut same).unwrap();
    assert!(same.is_empty(), "unchanged records nothing");

    let mut change = ModelEdit::new();
    m.set_made_from(legs, Some(ply), &mut change).unwrap();
    m.set_made_from(top, None, &mut change).unwrap();
    assert_eq!(
        change.records,
        vec![
            stock_record(StockRecord::SetMadeFrom {
                definition: legs,
                from: Some(lumber),
                to: Some(ply)
            }),
            stock_record(StockRecord::SetMadeFrom {
                definition: top,
                from: Some(ply),
                to: None
            }),
        ]
    );
    assert_eq!(m.made_from(top), None);
    assert_eq!(m.made_from_stock(ply), vec![legs]);

    let mut none = ModelEdit::new();
    m.set_made_from(top, None, &mut none).unwrap();
    assert!(none.is_empty(), "clearing what isn't set records nothing");
}

#[test]
fn set_made_from_errors_change_nothing() {
    let mut m = Model::new();
    let d = definition(&mut m, "Leg", false);
    let s = add(&mut m, two_by_four());
    made_from(&mut m, d, Some(s));
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.set_made_from(DefinitionId(8), Some(s), &mut log),
        Err(ModelError::MissingDefinition(DefinitionId(8)))
    );
    assert_eq!(
        m.set_made_from(DefinitionId(8), None, &mut log),
        Err(ModelError::MissingDefinition(DefinitionId(8)))
    );
    assert_eq!(
        m.set_made_from(d, Some(StockId(3)), &mut log),
        Err(ModelError::MissingStock(StockId(3)))
    );
    assert!(log.is_empty());
    assert_eq!(m, before);
}

#[test]
fn removing_an_item_first_clears_made_from_and_undo_brings_it_back() {
    let mut m = Model::new();
    let a = definition(&mut m, "A", false);
    let b = definition(&mut m, "B", false);
    let c = definition(&mut m, "C", false);
    let lumber = add(&mut m, two_by_four());
    let ply = add(&mut m, plywood());
    made_from(&mut m, b, Some(lumber));
    made_from(&mut m, a, Some(lumber));
    made_from(&mut m, c, Some(ply));
    let before = m.clone();

    let mut log = ModelEdit::new();
    assert_eq!(m.remove_stock_item(lumber, &mut log), Ok(two_by_four()));
    assert_eq!(
        log.records,
        vec![
            stock_record(StockRecord::SetMadeFrom {
                definition: a,
                from: Some(lumber),
                to: None
            }),
            stock_record(StockRecord::SetMadeFrom {
                definition: b,
                from: Some(lumber),
                to: None
            }),
            stock_record(StockRecord::RemoveStock(lumber, two_by_four())),
        ]
    );
    assert_eq!(m.stock_item(lumber), None);
    assert_eq!((m.made_from(a), m.made_from(b)), (None, None));
    assert_eq!(m.made_from(c), Some(ply));

    let mut undo = UndoStack::new();
    undo.push("Remove Stock", log);
    assert_eq!(undo.undo(&mut m).unwrap().as_deref(), Some("Remove Stock"));
    assert_eq!(m, before);
    undo.redo(&mut m).unwrap();
    assert_eq!(m.stock_item(lumber), None);
    assert_eq!(m.made_from(a), None);
}

#[test]
fn removing_a_missing_item_is_an_error() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.remove_stock_item(StockId(0), &mut log),
        Err(ModelError::MissingStock(StockId(0)))
    );
    assert!(log.is_empty());
}

// ---- raw records ----

#[test]
fn records_that_do_not_match_or_name_nothing_are_refused() {
    let mut m = Model::new();
    let d = definition(&mut m, "Leg", false);
    let e = definition(&mut m, "Rail", false);
    let s = add(&mut m, two_by_four());
    made_from(&mut m, d, Some(s));

    refused(
        &mut m,
        StockRecord::AddStock(s, plywood()),
        ModelError::IdInUse,
    );
    let mut blank = plywood();
    blank.name = String::new();
    refused(
        &mut m,
        StockRecord::AddStock(StockId(4), blank.clone()),
        ModelError::BadStockItem,
    );
    let mut bad_source = plywood();
    bad_source.source = Some(Source::new("a", "b", ""));
    refused(
        &mut m,
        StockRecord::AddStock(StockId(4), bad_source.clone()),
        ModelError::BadSource,
    );
    let mut no_material = plywood();
    no_material.material = Some(MaterialId(2));
    refused(
        &mut m,
        StockRecord::AddStock(StockId(4), no_material.clone()),
        ModelError::MissingMaterial(MaterialId(2)),
    );

    refused(
        &mut m,
        StockRecord::RemoveStock(StockId(4), plywood()),
        ModelError::MissingStock(StockId(4)),
    );
    refused(
        &mut m,
        StockRecord::RemoveStock(s, plywood()),
        ModelError::Mismatch,
    );
    refused(
        &mut m,
        StockRecord::RemoveStock(s, two_by_four()),
        ModelError::StockInUse(s),
    );

    refused(
        &mut m,
        StockRecord::SetStock {
            id: StockId(4),
            from: two_by_four(),
            to: plywood(),
        },
        ModelError::MissingStock(StockId(4)),
    );
    refused(
        &mut m,
        StockRecord::SetStock {
            id: s,
            from: plywood(),
            to: plywood(),
        },
        ModelError::Mismatch,
    );
    refused(
        &mut m,
        StockRecord::SetStock {
            id: s,
            from: two_by_four(),
            to: blank,
        },
        ModelError::BadStockItem,
    );
    refused(
        &mut m,
        StockRecord::SetStock {
            id: s,
            from: two_by_four(),
            to: bad_source,
        },
        ModelError::BadSource,
    );
    refused(
        &mut m,
        StockRecord::SetStock {
            id: s,
            from: two_by_four(),
            to: no_material,
        },
        ModelError::MissingMaterial(MaterialId(2)),
    );

    refused(
        &mut m,
        StockRecord::SetMadeFrom {
            definition: DefinitionId(9),
            from: None,
            to: Some(s),
        },
        ModelError::MissingDefinition(DefinitionId(9)),
    );
    refused(
        &mut m,
        StockRecord::SetMadeFrom {
            definition: e,
            from: None,
            to: Some(StockId(4)),
        },
        ModelError::MissingStock(StockId(4)),
    );
    refused(
        &mut m,
        StockRecord::SetMadeFrom {
            definition: e,
            from: Some(s),
            to: None,
        },
        ModelError::Mismatch,
    );
    refused(
        &mut m,
        StockRecord::SetMadeFrom {
            definition: d,
            from: None,
            to: Some(s),
        },
        ModelError::Mismatch,
    );
}

#[test]
fn a_raw_remove_record_works_once_nothing_is_made_from_the_item() {
    let mut m = Model::new();
    let s = add(&mut m, two_by_four());
    m.apply(&stock_record(StockRecord::RemoveStock(s, two_by_four())))
        .unwrap();
    assert_eq!(m.stock_item(s), None);
}

#[test]
fn applying_a_record_and_its_inverse_returns_to_the_start() {
    let mut m = Model::new();
    let d = definition(&mut m, "Leg", false);
    let s = add(&mut m, two_by_four());
    let records = [
        StockRecord::AddStock(StockId(3), plywood()),
        StockRecord::SetStock {
            id: s,
            from: two_by_four(),
            to: plywood(),
        },
        StockRecord::SetMadeFrom {
            definition: d,
            from: None,
            to: Some(s),
        },
        StockRecord::RemoveStock(s, two_by_four()),
    ];
    for record in records {
        let start = m.clone();
        m.apply(&stock_record(record.clone())).unwrap();
        assert_ne!(m, start, "{record:?}");
        assert_eq!(
            stock_record(record.clone()).inverse(),
            stock_record(record.inverse())
        );
        m.apply(&stock_record(record.inverse())).unwrap();
        assert_eq!(m, start, "{record:?}");
    }
}

#[test]
fn stock_changes_bump_the_revision() {
    let mut m = Model::new();
    let d = definition(&mut m, "Leg", false);
    let r0 = m.revision();
    let s = add(&mut m, two_by_four());
    let r1 = m.revision();
    assert_ne!(r1, r0);
    made_from(&mut m, d, Some(s));
    let r2 = m.revision();
    assert_ne!(r2, r1);
    m.set_stock_item(s, plywood(), &mut ModelEdit::new())
        .unwrap();
    assert_ne!(m.revision(), r2);
}

#[test]
fn equality_compares_items_and_made_from_but_not_the_id_counter() {
    let mut a = Model::new();
    let da = definition(&mut a, "Leg", false);
    let mut b = a.clone();
    assert_eq!(a, b);

    let s = add(&mut a, two_by_four());
    assert_ne!(a, b);
    add(&mut b, two_by_four());
    assert_eq!(a, b);
    made_from(&mut a, da, Some(s));
    assert_ne!(a, b);

    // Added and removed again: equal to a model that never had it.
    let mut c = Model::new();
    let fresh = c.clone();
    let id = add(&mut c, plywood());
    c.remove_stock_item(id, &mut ModelEdit::new()).unwrap();
    assert_eq!(c, fresh);
}

// ---- materials and definitions that stock refers to ----

#[test]
fn a_material_used_by_a_stock_item_is_in_use() {
    let mut m = Model::new();
    let spf = material(&mut m, "SPF");
    let spare = material(&mut m, "Spare");
    let mut item = two_by_four();
    item.material = Some(spf);
    let s = add(&mut m, item.clone());
    let before = m.clone();

    let mut log = ModelEdit::new();
    assert_eq!(
        m.remove_material(spf, &mut log),
        Err(ModelError::MaterialInUse(spf))
    );
    assert!(log.is_empty());
    let data = m.material(spf).unwrap().clone();
    assert_eq!(
        m.apply(&ModelRecord::RemoveMaterial(spf, data)),
        Err(ModelError::MaterialInUse(spf))
    );
    assert_eq!(m, before);

    assert_eq!(unused_materials(&m), vec![spare]);
    let mut undo = UndoStack::new();
    assert_eq!(
        purge_materials(&mut m, &mut undo, "Purge").unwrap(),
        vec![spare]
    );
    assert!(m.material(spf).is_some());

    // Once the item lets go of it, it can go.
    let mut plain = item;
    plain.material = None;
    m.set_stock_item(s, plain, &mut ModelEdit::new()).unwrap();
    assert_eq!(unused_materials(&m), vec![spf]);
    m.remove_material(spf, &mut ModelEdit::new()).unwrap();
}

#[test]
fn a_raw_remove_record_refuses_a_definition_made_from_stock() {
    let mut m = Model::new();
    let d = definition(&mut m, "Leg", false);
    let s = add(&mut m, two_by_four());
    made_from(&mut m, d, Some(s));
    let before = m.clone();
    let info = m.definition(d).unwrap().clone();
    assert_eq!(
        m.apply(&ModelRecord::RemoveDefinition(d, info)),
        Err(ModelError::DefinitionHasMeta(d))
    );
    assert_eq!(m, before);
}

#[test]
fn remove_definition_clears_made_from_after_meta_and_undo_brings_it_back() {
    let mut m = Model::new();
    let d = definition(&mut m, "Leg", false);
    let s = add(&mut m, two_by_four());
    let mut log = ModelEdit::new();
    m.set_source(
        SourceTarget::Definition(d),
        Some(Source::new("official", "leg", "1")),
        &mut log,
    )
    .unwrap();
    m.set_attr(d, "shop.finish", AttrValue::Text("oil".into()), &mut log)
        .unwrap();
    made_from(&mut m, d, Some(s));
    let before = m.clone();

    let mut log = ModelEdit::new();
    m.remove_definition(d, &mut log).unwrap();
    assert_eq!(m.definition(d), None);
    assert_eq!(m.made_from(d), None);
    assert!(m.made_from_stock(s).is_empty());
    assert_eq!(m.stock_item(s), Some(&two_by_four()), "the item stays");
    let n = log.records.len();
    assert_eq!(n, 4);
    assert!(matches!(
        log.records[0],
        ModelRecord::Meta(MetaRecord::SetSource { .. })
    ));
    assert!(matches!(
        log.records[1],
        ModelRecord::Meta(MetaRecord::SetAttr { .. })
    ));
    assert_eq!(
        log.records[2],
        stock_record(StockRecord::SetMadeFrom {
            definition: d,
            from: Some(s),
            to: None
        })
    );
    assert!(matches!(log.records[3], ModelRecord::RemoveDefinition(..)));
    m.apply_edit(&log.inverse()).unwrap();
    assert_eq!(m, before);
}

#[test]
fn a_failed_remove_definition_keeps_made_from_and_logs_nothing() {
    let mut m = Model::new();
    let d = definition(&mut m, "Leg", false);
    place(&mut m, d);
    let s = add(&mut m, two_by_four());
    made_from(&mut m, d, Some(s));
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
fn exploding_a_group_made_from_stock_works_and_undoes() {
    let mut m = Model::new();
    let g = definition(&mut m, "Shelf", true);
    let i = place(&mut m, g);
    let s = add(&mut m, plywood());
    made_from(&mut m, g, Some(s));
    let before = m.clone();
    let mut undo = UndoStack::new();
    explode(&mut m, BodyId::Root, i, &mut undo, "Explode").unwrap();
    assert_eq!(m.definition(g), None);
    assert_eq!(m.made_from_entries().count(), 0);
    assert_eq!(m.stock_item(s), Some(&plywood()));
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
}

// ---- property: any sequence of edits undoes and redoes exactly ----

#[derive(Clone, Debug)]
enum Op {
    Add(StockItem),
    Set(usize, StockItem),
    Remove(usize),
    MadeFrom(usize, Option<usize>),
}

fn item() -> impl Strategy<Value = StockItem> {
    let grain = prop_oneof![Just(Grain::Length), Just(Grain::Width), Just(Grain::None)];
    let kind = prop_oneof![
        (0.01f64..0.3, proptest::collection::vec(0.3f64..6.0, 0..4))
            .prop_map(|(width, lengths)| StockKind::Board { width, lengths }),
        (0.3f64..3.0, 0.3f64..3.0).prop_map(|(length, width)| StockKind::Sheet { length, width }),
    ];
    (
        "[A-Za-z0-9 /\"]{0,6}[A-Za-z]",
        "[a-z0-9 /]{0,6}",
        0.001f64..0.1,
        kind,
        grain,
        proptest::option::of(0usize..2),
        proptest::option::of(0u8..3),
    )
        .prop_map(
            |(name, nominal, thickness, kind, grain, material, source)| StockItem {
                name,
                nominal,
                thickness,
                kind,
                grain,
                // Materials 0 and 1 exist in the test model.
                material: material.map(|k| MaterialId(k as u64)),
                source: source.map(|n| Source::new("official", &format!("stock-{n}"), "1")),
                profile: None,
            },
        )
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        item().prop_map(Op::Add),
        (0usize..4, item()).prop_map(|(k, i)| Op::Set(k, i)),
        (0usize..4).prop_map(Op::Remove),
        (0usize..3, proptest::option::of(0usize..4)).prop_map(|(d, s)| Op::MadeFrom(d, s)),
    ]
}

proptest! {
    #[test]
    fn any_edit_sequence_undoes_to_the_start(ops in proptest::collection::vec(op(), 0..24)) {
        let mut m = Model::new();
        let defs = [
            definition(&mut m, "A", false),
            definition(&mut m, "B", true),
            definition(&mut m, "C", false),
        ];
        material(&mut m, "Oak");
        material(&mut m, "Ply");
        let start = m.clone();
        let mut undo = UndoStack::new();
        let mut ids: Vec<StockId> = Vec::new();
        for op in &ops {
            let mut log = ModelEdit::new();
            match op {
                Op::Add(item) => {
                    let id = m.add_stock_item(item.clone(), &mut log).unwrap();
                    prop_assert!(!ids.contains(&id));
                    ids.push(id);
                    prop_assert_eq!(m.stock_item(id), Some(item));
                }
                Op::Set(k, item) => {
                    let Some(&id) = ids.get(*k) else { continue };
                    if m.stock_item(id).is_none() {
                        prop_assert_eq!(
                            m.set_stock_item(id, item.clone(), &mut log),
                            Err(ModelError::MissingStock(id))
                        );
                        continue;
                    }
                    m.set_stock_item(id, item.clone(), &mut log).unwrap();
                    prop_assert_eq!(m.stock_item(id), Some(item));
                }
                Op::Remove(k) => {
                    let Some(&id) = ids.get(*k) else { continue };
                    let present = m.stock_item(id).cloned();
                    match present {
                        Some(item) => {
                            prop_assert_eq!(m.remove_stock_item(id, &mut log), Ok(item));
                            prop_assert!(m.made_from_stock(id).is_empty());
                        }
                        None => prop_assert_eq!(
                            m.remove_stock_item(id, &mut log),
                            Err(ModelError::MissingStock(id))
                        ),
                    }
                }
                Op::MadeFrom(d, s) => {
                    let stock = match s {
                        None => None,
                        Some(k) => match ids.get(*k) {
                            Some(&id) if m.stock_item(id).is_some() => Some(id),
                            _ => continue,
                        },
                    };
                    m.set_made_from(defs[*d], stock, &mut log).unwrap();
                    prop_assert_eq!(m.made_from(defs[*d]), stock);
                }
            }
            undo.push("Edit", log);
        }
        let end = m.clone();
        while undo.undo(&mut m).unwrap().is_some() {}
        prop_assert_eq!(&m, &start);
        while undo.redo(&mut m).unwrap().is_some() {}
        prop_assert_eq!(&m, &end);
    }
}
