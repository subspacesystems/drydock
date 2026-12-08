// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The `board` and `panel` records of native format version 10
//! (`docs/specs/m14-board-kernel.md`, `docs/format.md`).

use drydock_kernel::board::*;
use drydock_kernel::format::*;
use drydock_kernel::meta::AttrValue;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec3};
use proptest::prelude::*;

const TEXT: &str = "drydock-model 10
stockitem 0 board 0.0381 0.0889 length - \"2x4\" \"2x4\"
stockitem 1 sheet 0.018 2.4384 1.2192 length - \"Ply\" \"Ply\"
definition 0 component \"Rail\"
madefrom 0 0
board 0 0 1.2 - -
definition 1 component \"Stile\"
attr 1 \"shop.note\" bool on
madefrom 1 0
board 1 0 0.75 0.06 0.03
definition 2 component \"Top\"
madefrom 2 1
panel 2 1 0.6 0.4
definition 3 component \"Freeform\"
madefrom 3 0
definition 4 component \"Planed\"
madefrom 4 0
board 4 0 2 - 0.035
body root
body 0
body 1
body 2
body 3
body 4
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

fn definition(m: &mut Model, name: &str) -> DefinitionId {
    m.add_definition(
        DefinitionInfo {
            name: name.into(),
            group: false,
        },
        &mut ModelEdit::new(),
    )
}

fn set_board(m: &mut Model, d: DefinitionId, p: PartParams) {
    m.apply(&ModelRecord::Stock(StockRecord::SetBoard {
        definition: d,
        from: None,
        to: Some(p),
    }))
    .unwrap();
}

/// `TEXT` built through the model (empty bodies: the records don't look at geometry).
fn text_model() -> Model {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let b = m
        .add_stock_item(StockItem::board("2x4", 0.0381, 0.0889), &mut log)
        .unwrap();
    let s = m
        .add_stock_item(StockItem::sheet("Ply", 0.018, 2.4384, 1.2192), &mut log)
        .unwrap();
    let rail = definition(&mut m, "Rail");
    let stile = definition(&mut m, "Stile");
    let top = definition(&mut m, "Top");
    let free = definition(&mut m, "Freeform");
    let planed = definition(&mut m, "Planed");
    for (d, stock) in [(rail, b), (stile, b), (top, s), (free, b), (planed, b)] {
        m.set_made_from(d, Some(stock), &mut log).unwrap();
    }
    m.set_attr(stile, "shop.note", AttrValue::Bool(true), &mut log)
        .unwrap();
    set_board(&mut m, rail, BoardParams::new(b, 1.2).into());
    let mut p = BoardParams::new(b, 0.75);
    p.rip = Some(0.06);
    p.planed = Some(0.03);
    set_board(&mut m, stile, p.into());
    set_board(&mut m, top, PanelParams::new(s, 0.6, 0.4).into());
    let mut p = BoardParams::new(b, 2.0);
    p.planed = Some(0.035);
    set_board(&mut m, planed, p.into());
    m
}

/// A version 10 file with board item 0, sheet item 1, definition 0 made from item 0 and
/// definition 1 made from item 1, then `line` (line 8), then the bodies and the end.
fn with_line(line: &str) -> String {
    format!(
        "drydock-model 10\nstockitem 0 board 0.02 0.1 length - \"1x4\" \"\"\nstockitem 1 sheet 0.01 2 1 none - \"Ply\" \"\"\ndefinition 0 component \"A\"\nmadefrom 0 0\ndefinition 1 component \"B\"\nmadefrom 1 1\n{line}\nbody root\nbody 0\nbody 1\nend\n"
    )
}

#[test]
fn writes_board_and_panel_records_exactly() {
    assert_eq!(to_text(&text_model()).unwrap(), TEXT);
}

#[test]
fn reads_board_and_panel_records() {
    let m = from_text(TEXT).unwrap();
    assert_eq!(m, text_model());
    assert_eq!(
        m.board_params(DefinitionId(0)),
        Some(&PartParams::from(BoardParams::new(StockId(0), 1.2)))
    );
    assert_eq!(
        m.board_params(DefinitionId(2)),
        Some(&PartParams::from(PanelParams::new(StockId(1), 0.6, 0.4)))
    );
    assert_eq!(m.board_params(DefinitionId(3)), None);
    assert_eq!(to_text(&m).unwrap(), TEXT);
}

#[test]
fn boards_made_by_the_model_round_trip_with_their_geometry() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let b = m
        .add_stock_item(StockItem::board("2x4", 0.0381, 0.0889), &mut log)
        .unwrap();
    let s = m
        .add_stock_item(StockItem::sheet("Ply", 0.018, 2.4384, 1.2192), &mut log)
        .unwrap();
    let at = DMat4::from_translation(DVec3::new(0.25, 0.5, 0.0));
    m.add_board(BodyId::Root, &BoardParams::new(b, 1.2).into(), at, &mut log)
        .unwrap();
    m.add_board(
        BodyId::Root,
        &BoardParams::new(b, 1.2).into(),
        DMat4::IDENTITY,
        &mut log,
    )
    .unwrap();
    m.add_board(
        BodyId::Root,
        &PanelParams::new(s, 0.6, 0.4).into(),
        DMat4::IDENTITY,
        &mut log,
    )
    .unwrap();
    let text = to_text(&m).unwrap();
    let back = from_text(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(to_text(&back).unwrap(), text);
    // The records come right after each definition's `madefrom`.
    assert!(
        text.contains(
            "definition 0 component \"2x4\"\nmadefrom 0 0\nboard 0 0 1.2 - -\n\
             definition 1 component \"Ply\"\nmadefrom 1 1\npanel 1 1 0.6 0.4\n"
        ),
        "{text}"
    );
}

#[test]
fn files_of_version_nine_and_older_have_no_board_records() {
    for v in 1..=9 {
        for line in ["board 0 0 1 - -", "panel 0 0 1 1"] {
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
fn good_records_read() {
    for line in [
        "board 0 0 1 - -",
        "board 0 0 1 0.05 -",
        "board 0 0 1 - 0.01",
        "board 0 0 3 0.1 0.02",
        "panel 1 1 2 1",
        "panel 1 1 0.5 0.25",
    ] {
        let m = from_text(&with_line(line)).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        assert_eq!(m.board_definitions().count(), 1, "{line}");
    }
}

#[test]
fn board_records_may_stand_anywhere_before_end() {
    let text = "drydock-model 10\nstockitem 0 board 0.02 0.1 length - \"1x4\" \"\"\ndefinition 0 component \"A\"\nbody root\nbody 0\nmadefrom 0 0\nboard 0 0 1 - -\nend\n";
    let m = from_text(text).unwrap();
    assert!(m.is_parametric(DefinitionId(0)));
}

#[test]
fn malformed_records_are_bad_fields() {
    for line in [
        "board",
        "board 0 0 1 -",
        "board 0 0 1 - - -",
        "board 0 0 1 - - 0 0 0",
        "board 0 0 1 - - 0 0 0 0 0",
        "board x 0 1 - -",
        "board 0 x 1 - -",
        "board -1 0 1 - -",
        "board 0 0 one - -",
        "board 0 0 - - -",
        "board 0 0 NaN - -",
        "board 0 0 inf - -",
        "board 0 0 1 x -",
        "board 0 0 1 - x",
        "board 0 0 1 \"-\" -",
        "board 0 0 1 - \"0.01\"",
        "board \"0\" 0 1 - -",
        "panel 1 1 1",
        "panel 1 1 1 1 1",
        "panel x 1 1 1",
        "panel 1 x 1 1",
        "panel 1 1 - 1",
        "panel 1 1 1 -",
        "panel 1 1 1 NaN",
    ] {
        err_at(&with_line(line), 8, ReadErrorKind::BadField);
    }
}

#[test]
fn a_second_record_for_a_definition_is_a_bad_field() {
    for second in ["board 0 0 2 - -", "panel 0 0 1 1"] {
        let text = with_line(&format!("board 0 0 1 - -\n{second}"));
        err_at(&text, 9, ReadErrorKind::BadField);
    }
    let text = with_line("panel 1 1 1 1\npanel 1 1 1 0.5");
    err_at(&text, 9, ReadErrorKind::BadField);
}

#[test]
fn records_the_model_refuses_are_rejected() {
    let cases = [
        (
            "board 7 0 1 - -",
            ModelError::MissingDefinition(DefinitionId(7)),
        ),
        (
            "panel 7 1 1 1",
            ModelError::MissingDefinition(DefinitionId(7)),
        ),
        ("board 0 5 1 - -", ModelError::MissingStock(StockId(5))),
        ("panel 1 5 1 1", ModelError::MissingStock(StockId(5))),
        // Not made from the record's stock item.
        ("board 1 0 1 - -", ModelError::BadBoard),
        ("panel 0 1 1 1", ModelError::BadBoard),
        // The wrong kind of item.
        ("board 1 1 1 - -", ModelError::BadBoard),
        ("panel 0 0 0.5 0.05", ModelError::BadBoard),
        // Values that don't fit.
        ("board 0 0 0 - -", ModelError::BadBoard),
        ("board 0 0 -1 - -", ModelError::BadBoard),
        ("board 0 0 1 0.2 -", ModelError::BadBoard),
        ("board 0 0 1 0 -", ModelError::BadBoard),
        ("board 0 0 1 - 0.03", ModelError::BadBoard),
        ("panel 1 1 3 1", ModelError::BadBoard),
        ("panel 1 1 2 1.5", ModelError::BadBoard),
        ("panel 1 1 1 0", ModelError::BadBoard),
    ];
    for (line, error) in cases {
        err_at(&with_line(line), 8, ReadErrorKind::Rejected(error));
    }
    // A definition with no "made from" yet.
    let text = "drydock-model 10\nstockitem 0 board 0.02 0.1 length - \"1x4\" \"\"\ndefinition 0 component \"A\"\nboard 0 0 1 - -\nbody root\nbody 0\nend\n";
    err_at(text, 4, ReadErrorKind::Rejected(ModelError::BadBoard));
}

#[test]
fn a_madefrom_after_the_board_record_is_refused() {
    // The board record needs "made from" first, and "made from" can't move away from it.
    let text = "drydock-model 10\nstockitem 0 board 0.02 0.1 length - \"1x4\" \"\"\nstockitem 1 board 0.02 0.1 length - \"1x4b\" \"\"\ndefinition 0 component \"A\"\nmadefrom 0 0\nboard 0 0 1 - -\nmadefrom 0 1\nbody root\nbody 0\nend\n";
    err_at(text, 7, ReadErrorKind::BadField);
}

// ---- property: any boards and panels round trip exactly ----

#[derive(Clone, Debug)]
enum Part {
    Board(f64, Option<f64>, Option<f64>),
    Panel(f64, f64),
}

/// A positive real at most `max`, often a short decimal, sometimes anything.
fn real(max: f64) -> impl Strategy<Value = f64> {
    prop_oneof![
        (1u32..=1000).prop_map(move |n| max * f64::from(n) / 1000.0),
        (1e-6..=1.0f64).prop_map(move |f| max * f),
    ]
}

fn part() -> impl Strategy<Value = Part> {
    prop_oneof![
        (
            real(5.0),
            proptest::option::of(real(0.0889)),
            proptest::option::of(real(0.0381))
        )
            .prop_map(|(l, r, p)| Part::Board(l, r, p)),
        (real(2.4384), real(1.2192)).prop_map(|(l, w)| Part::Panel(l, w)),
    ]
}

proptest! {
    #[test]
    fn boards_and_panels_round_trip_exactly(
        parts in proptest::collection::vec(part(), 1..6),
        freeform in proptest::collection::vec(any::<bool>(), 6),
    ) {
        let mut m = Model::new();
        let mut log = ModelEdit::new();
        let b = m
            .add_stock_item(StockItem::board("2x4", 0.0381, 0.0889), &mut log)
            .unwrap();
        let s = m
            .add_stock_item(StockItem::sheet("Ply", 0.018, 2.4384, 1.2192), &mut log)
            .unwrap();
        for (k, part) in parts.iter().enumerate() {
            let p: PartParams = match *part {
                Part::Board(length, rip, planed) => {
                    let mut p = BoardParams::new(b, length);
                    p.rip = rip;
                    p.planed = planed;
                    p.into()
                }
                Part::Panel(length, width) => PanelParams::new(s, length, width).into(),
            };
            let at = DMat4::from_translation(DVec3::new(k as f64, 0.0, 0.0));
            let i = m.add_board(BodyId::Root, &p, at, &mut log).unwrap();
            if freeform[k] {
                let d = m.root().instance(i).unwrap().definition;
                m.turn_freeform(d, &mut log).unwrap();
            }
        }
        let text = to_text(&m).unwrap();
        let back = from_text(&text).unwrap();
        prop_assert_eq!(&back, &m);
        prop_assert_eq!(to_text(&back).unwrap(), text);
    }
}
