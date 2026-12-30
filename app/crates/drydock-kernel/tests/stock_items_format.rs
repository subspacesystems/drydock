// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The `stockitem`, `source stock` and `madefrom` records of native format version 10
//! (`docs/specs/m14-stock-items.md`, `docs/format.md`).

use drydock_kernel::format::*;
use drydock_kernel::meta::*;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use proptest::prelude::*;

const V10: &str = "drydock-model 10
material 0 0.5 0.25 0.125 1 \"SPF\" -
material 1 0.5 0.25 0.125 1 \"Ply\" -
stockitem 0 board 0.0381 0.0889 length 0 \"2x4 SPF\" \"2x4\" 2.4384 3.048
source stock 0 \"official\" \"stock/us/lumber/2x4-spf\" \"1\"
stockitem 1 sheet 0.01905 2.4384 1.2192 none 1 \"Birch ply\" \"3/4 \\\"ply\\\"\"
stockitem 2 board 0.01905 0.1397 width - \"1x6\" \"\"
definition 0 component \"Leg\"
attr 0 \"shop.finish\" text \"oil\"
madefrom 0 0
definition 1 group \"Top\"
madefrom 1 1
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

/// A version 10 file with material 0, board stock item 0 and definition 0, then `line` (line
/// 5), then the end.
fn with_line(line: &str) -> String {
    format!(
        "drydock-model 10\nmaterial 0 1 1 1 1 \"Oak\" -\nstockitem 0 board 0.02 0.1 length - \"1x4\" \"\"\ndefinition 0 component \"Leg\"\n{line}\nbody root\nbody 0\nend\n"
    )
}

fn definition(m: &mut Model, name: &str, group: bool) -> DefinitionId {
    m.add_definition(
        DefinitionInfo {
            name: name.into(),
            group,
        },
        &mut ModelEdit::new(),
    )
}

fn v10_model() -> Model {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let spf = m.add_material(Material::new("SPF", [0.5, 0.25, 0.125, 1.0]), &mut log);
    let ply = m.add_material(Material::new("Ply", [0.5, 0.25, 0.125, 1.0]), &mut log);
    let leg = definition(&mut m, "Leg", false);
    let top = definition(&mut m, "Top", true);
    definition(&mut m, "Plain", false);

    let mut lumber = StockItem::board("2x4 SPF", 0.0381, 0.0889);
    lumber.nominal = "2x4".into();
    lumber.kind = StockKind::Board {
        width: 0.0889,
        lengths: vec![2.4384, 3.048],
    };
    lumber.material = Some(spf);
    lumber.source = Some(Source::new("official", "stock/us/lumber/2x4-spf", "1"));
    let lumber = m.add_stock_item(lumber, &mut log).unwrap();

    let mut sheet = StockItem::sheet("Birch ply", 0.01905, 2.4384, 1.2192);
    sheet.nominal = "3/4 \"ply\"".into();
    sheet.grain = Grain::None;
    sheet.material = Some(ply);
    let sheet = m.add_stock_item(sheet, &mut log).unwrap();

    let mut one_by_six = StockItem::board("1x6", 0.01905, 0.1397);
    one_by_six.nominal = String::new();
    one_by_six.grain = Grain::Width;
    m.add_stock_item(one_by_six, &mut log).unwrap();

    m.set_made_from(top, Some(sheet), &mut log).unwrap();
    m.set_made_from(leg, Some(lumber), &mut log).unwrap();
    m.set_attr(leg, "shop.finish", AttrValue::Text("oil".into()), &mut log)
        .unwrap();
    m
}

#[test]
fn writes_stock_records_exactly() {
    assert_eq!(to_text(&v10_model()).unwrap(), V10);
}

#[test]
fn reads_stock_records() {
    let mut m = from_text(V10).unwrap();
    assert_eq!(m, v10_model());
    let lumber = m.stock_item(StockId(0)).unwrap();
    assert_eq!(lumber.name, "2x4 SPF");
    assert_eq!(lumber.nominal, "2x4");
    assert_eq!(
        lumber.kind,
        StockKind::Board {
            width: 0.0889,
            lengths: vec![2.4384, 3.048]
        }
    );
    assert_eq!(lumber.material, Some(MaterialId(0)));
    assert_eq!(
        lumber.source,
        Some(Source::new("official", "stock/us/lumber/2x4-spf", "1"))
    );
    let sheet = m.stock_item(StockId(1)).unwrap();
    assert_eq!(sheet.nominal, "3/4 \"ply\"");
    assert_eq!(sheet.grain, Grain::None);
    assert_eq!(sheet.source, None);
    assert_eq!(
        m.made_from_entries().collect::<Vec<_>>(),
        vec![(DefinitionId(0), StockId(0)), (DefinitionId(1), StockId(1))]
    );
    assert_eq!(to_text(&m).unwrap(), V10);
    // The id counter moves past the ids read.
    let next = m
        .add_stock_item(StockItem::board("x", 0.01, 0.01), &mut ModelEdit::new())
        .unwrap();
    assert_eq!(next, StockId(3));
}

#[test]
fn one_stock_item_makes_it_version_ten() {
    let mut m = Model::new();
    let text = to_text(&m).unwrap();
    assert!(text.starts_with("drydock-model 1\n"), "{text}");
    let id = m
        .add_stock_item(
            StockItem::board("2x4", 0.0381, 0.0889),
            &mut ModelEdit::new(),
        )
        .unwrap();
    assert_eq!(
        to_text(&m).unwrap(),
        "drydock-model 10\nstockitem 0 board 0.0381 0.0889 length - \"2x4\" \"2x4\"\nbody root\nend\n"
    );
    m.remove_stock_item(id, &mut ModelEdit::new()).unwrap();
    assert!(to_text(&m).unwrap().starts_with("drydock-model 1\n"));
}

#[test]
fn names_and_sources_are_escaped() {
    let mut m = Model::new();
    let mut item = StockItem::sheet("a\\b\"c\td\u{1}é", 0.1, 1.0, 2.0);
    item.nominal = "line1\nline2".into();
    item.source = Some(Source::new("lib \\ one", "item \"x\"", "v é"));
    m.add_stock_item(item, &mut ModelEdit::new()).unwrap();
    let text = to_text(&m).unwrap();
    assert!(
        text.contains(
            "stockitem 0 sheet 0.1 1 2 length - \"a\\\\b\\\"c\\td\\u{1}é\" \"line1\\nline2\"\n\
             source stock 0 \"lib \\\\ one\" \"item \\\"x\\\"\" \"v é\"\n"
        ),
        "{text}"
    );
    assert_eq!(from_text(&text).unwrap(), m);
}

#[test]
fn files_of_version_nine_and_older_have_no_stock_records() {
    for v in 1..=9 {
        for line in [
            "stockitem 0 board 0.02 0.1 length - \"1x4\" \"\"",
            "madefrom 0 0",
            "source stock 0 \"official\" \"a\" \"1\"",
        ] {
            let text = format!(
                "drydock-model {v}\ndefinition 0 component \"Leg\"\n{line}\nbody root\nbody 0\nend\n"
            );
            assert_eq!(
                read_err(&text),
                ReadError {
                    line: 3,
                    kind: ReadErrorKind::UnknownRecord
                },
                "{line} in version {v}"
            );
        }
    }
}

#[test]
fn older_files_load_without_stock() {
    let m = from_text("drydock-model 9\ndefinition 0 component \"Leg\"\nbody root\nbody 0\nend\n")
        .unwrap();
    assert_eq!(m.stock_items().count(), 0);
    assert_eq!(m.made_from_entries().count(), 0);
}

#[test]
fn stock_records_may_stand_anywhere_before_end() {
    let text = "drydock-model 10
material 0 1 1 1 1 \"Oak\" -
definition 0 component \"Leg\"
body root
stockitem 4 sheet 0.018 2.44 1.22 length 0 \"Ply\" \"\"
body 0
madefrom 0 4
source stock 4 \"official\" \"ply\" \"1\"
end
";
    let m = from_text(text).unwrap();
    assert_eq!(m.made_from(DefinitionId(0)), Some(StockId(4)));
    assert_eq!(
        m.stock_item(StockId(4)).unwrap().material,
        Some(MaterialId(0))
    );
    assert!(m.stock_item(StockId(4)).unwrap().source.is_some());
}

#[test]
fn a_board_may_list_no_lengths_or_many() {
    let line = "stockitem 1 board 0.02 0.1 length - \"a\" \"\" 1 2 3 2";
    let m = from_text(&with_line(line)).unwrap();
    assert_eq!(
        m.stock_item(StockId(1)).unwrap().kind,
        StockKind::Board {
            width: 0.1,
            lengths: vec![1.0, 2.0, 3.0, 2.0]
        }
    );
    let sixty_four = (1..=64).map(|k| format!(" {k}")).collect::<String>();
    let line = format!("stockitem 1 board 0.02 0.1 length - \"a\" \"\"{sixty_four}");
    assert!(from_text(&with_line(&line)).is_ok());
}

#[test]
fn malformed_stockitem_records_are_bad_fields() {
    for line in [
        "stockitem",
        "stockitem 1",
        "stockitem 1 board 0.02 0.1 length - \"a\"",
        "stockitem 1 sheet 0.02 2 1 length - \"a\"",
        "stockitem 1 sheet 0.02 2 1 length - \"a\" \"\" 3",
        "stockitem 1 plank 0.02 0.1 length - \"a\" \"\"",
        "stockitem 1 \"board\" 0.02 0.1 length - \"a\" \"\"",
        "stockitem x board 0.02 0.1 length - \"a\" \"\"",
        "stockitem -1 board 0.02 0.1 length - \"a\" \"\"",
        "stockitem 1 board thick 0.1 length - \"a\" \"\"",
        "stockitem 1 board 0.02 inf length - \"a\" \"\"",
        "stockitem 1 board NaN 0.1 length - \"a\" \"\"",
        "stockitem 1 board 0.02 0.1 across - \"a\" \"\"",
        "stockitem 1 board 0.02 0.1 Length - \"a\" \"\"",
        "stockitem 1 board 0.02 0.1 length x \"a\" \"\"",
        "stockitem 1 board 0.02 0.1 length \"0\" \"a\" \"\"",
        "stockitem 1 board 0.02 0.1 length - a \"\"",
        "stockitem 1 board 0.02 0.1 length - \"a\" -",
        "stockitem 1 board 0.02 0.1 length - \"a\" \"\" 2 x",
        "stockitem 1 board 0.02 0.1 length - \"a\" \"\" \"2\"",
        "stockitem 1 sheet 0.02 2 inf none - \"a\" \"\"",
    ] {
        err_at(&with_line(line), 5, ReadErrorKind::BadField);
    }
}

#[test]
fn stockitem_records_the_model_refuses_are_rejected() {
    let sixty_five = (1..=65).map(|k| format!(" {k}")).collect::<String>();
    for (line, error) in [
        (
            "stockitem 0 sheet 0.02 2 1 length - \"a\" \"\"".to_string(),
            ModelError::IdInUse,
        ),
        (
            "stockitem 1 board 0.02 0.1 length 3 \"a\" \"\"".to_string(),
            ModelError::MissingMaterial(MaterialId(3)),
        ),
        (
            "stockitem 1 board 0 0.1 length - \"a\" \"\"".to_string(),
            ModelError::BadStockItem,
        ),
        (
            "stockitem 1 board 0.02 -0.1 length - \"a\" \"\"".to_string(),
            ModelError::BadStockItem,
        ),
        (
            "stockitem 1 board 0.02 0.1 length - \"a\" \"\" 2 0".to_string(),
            ModelError::BadStockItem,
        ),
        (
            "stockitem 1 sheet 0.02 0 1 length - \"a\" \"\"".to_string(),
            ModelError::BadStockItem,
        ),
        (
            "stockitem 1 board 0.02 0.1 length - \" \\t\" \"\"".to_string(),
            ModelError::BadStockItem,
        ),
        (
            format!("stockitem 1 board 0.02 0.1 length - \"a\" \"\"{sixty_five}"),
            ModelError::BadStockItem,
        ),
    ] {
        err_at(&with_line(&line), 5, ReadErrorKind::Rejected(error));
    }
}

#[test]
fn stock_source_records_follow_the_source_rules() {
    err_at(
        &with_line("source stock 3 \"official\" \"a\" \"1\""),
        5,
        ReadErrorKind::Rejected(ModelError::MissingStock(StockId(3))),
    );
    err_at(
        &with_line("source stock 0 \"official\" \"\" \"1\""),
        5,
        ReadErrorKind::Rejected(ModelError::BadSource),
    );
    err_at(
        &with_line("source stock x \"official\" \"a\" \"1\""),
        5,
        ReadErrorKind::BadField,
    );
    err_at(
        &with_line("source stock 0 \"official\" \"a\""),
        5,
        ReadErrorKind::BadField,
    );
    let twice = with_line(
        "source stock 0 \"official\" \"a\" \"1\"\nsource stock 0 \"official\" \"a\" \"1\"",
    );
    err_at(&twice, 6, ReadErrorKind::BadField);
    let m = from_text(&with_line("source stock 0 \"official\" \"a\" \"1\"")).unwrap();
    assert_eq!(
        m.stock_item(StockId(0)).unwrap().source,
        Some(Source::new("official", "a", "1"))
    );
}

#[test]
fn madefrom_records_are_checked() {
    for line in [
        "madefrom",
        "madefrom 0",
        "madefrom 0 0 0",
        "madefrom x 0",
        "madefrom 0 -",
        "madefrom \"0\" 0",
    ] {
        err_at(&with_line(line), 5, ReadErrorKind::BadField);
    }
    err_at(
        &with_line("madefrom 5 0"),
        5,
        ReadErrorKind::Rejected(ModelError::MissingDefinition(DefinitionId(5))),
    );
    err_at(
        &with_line("madefrom 0 5"),
        5,
        ReadErrorKind::Rejected(ModelError::MissingStock(StockId(5))),
    );
    err_at(
        &with_line("madefrom 0 0\nmadefrom 0 0"),
        6,
        ReadErrorKind::BadField,
    );
    let m = from_text(&with_line("madefrom 0 0")).unwrap();
    assert_eq!(m.made_from(DefinitionId(0)), Some(StockId(0)));
}

// ---- property: exact round trips ----

fn real() -> impl Strategy<Value = f64> {
    prop_oneof![
        1e-9f64..10.0,
        (1u32..10_000).prop_map(|n| n as f64 / 3.0),
        Just(0.1 + 0.2),
        Just(f64::MIN_POSITIVE),
        Just(1e300),
    ]
}

fn item() -> impl Strategy<Value = StockItem> {
    let grain = prop_oneof![Just(Grain::Length), Just(Grain::Width), Just(Grain::None)];
    let kind = prop_oneof![
        (real(), proptest::collection::vec(real(), 0..5))
            .prop_map(|(width, lengths)| StockKind::Board { width, lengths }),
        (real(), real()).prop_map(|(length, width)| StockKind::Sheet { length, width }),
    ];
    (
        "[A-Za-z0-9 /\"\\\\\n\t]{0,6}[A-Za-z]",
        "[a-z0-9 /\"\\\\\n]{0,6}",
        real(),
        kind,
        grain,
        any::<bool>(),
        proptest::option::of("[a-z/\"]{1,6}"),
    )
        .prop_map(
            |(name, nominal, thickness, kind, grain, painted, source)| StockItem {
                name,
                nominal,
                thickness,
                kind,
                grain,
                material: painted.then_some(MaterialId(0)),
                source: source.map(|s| Source::new("official", &s, "1")),
                profile: None,
            },
        )
}

proptest! {
    #[test]
    fn stock_items_and_made_from_round_trip_exactly(
        items in proptest::collection::vec(item(), 1..5),
        links in proptest::collection::vec(proptest::option::of(0usize..5), 3),
    ) {
        let mut m = Model::new();
        let mut log = ModelEdit::new();
        m.add_material(Material::new("Oak", [1.0; 4]), &mut log);
        let defs = [
            definition(&mut m, "A", false),
            definition(&mut m, "B", false),
            definition(&mut m, "C", true),
        ];
        let ids: Vec<StockId> = items
            .iter()
            .map(|i| m.add_stock_item(i.clone(), &mut log).unwrap())
            .collect();
        for (d, link) in defs.iter().zip(&links) {
            let stock = link.and_then(|k| ids.get(k).copied());
            m.set_made_from(*d, stock, &mut log).unwrap();
        }
        let text = to_text(&m).unwrap();
        prop_assert!(text.starts_with("drydock-model 10\n"));
        let back = from_text(&text).unwrap();
        prop_assert_eq!(&back, &m);
        for (id, item) in m.stock_items() {
            let read = back.stock_item(id).unwrap();
            prop_assert_eq!(read.thickness.to_bits(), item.thickness.to_bits());
        }
        prop_assert_eq!(to_text(&back).unwrap(), text);
    }
}
