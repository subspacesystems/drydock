// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! End cuts in the native file (`docs/specs/m14-end-cuts.md`, `docs/format.md`): the four
//! angles after a `board` record's planed value, written only when some end is cut.

use drydock_kernel::board::*;
use drydock_kernel::format::*;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec3};
use proptest::prelude::*;

fn read_err(text: &str) -> ReadError {
    match from_text(text) {
        Ok(_) => panic!("read should fail: {text:?}"),
        Err(e) => e,
    }
}

fn err_at(text: &str, line: usize, kind: ReadErrorKind) {
    assert_eq!(read_err(text), ReadError { line, kind }, "{text:?}");
}

/// A version 10 file with board item 0 (0.02 x 0.1), definition 0 made from it, then `line`
/// (line 5), then the bodies and the end.
fn with_line(line: &str) -> String {
    format!(
        "drydock-model 10\nstockitem 0 board 0.02 0.1 length - \"1x4\" \"1x4\"\ndefinition 0 component \"A\"\nmadefrom 0 0\n{line}\nbody root\nbody 0\nend\n"
    )
}

fn params_of(text: &str) -> PartParams {
    from_text(text)
        .unwrap()
        .board_params(DefinitionId(0))
        .cloned()
        .unwrap()
}

fn cut(stock: StockId, length: f64, ends: [(f64, f64); 2]) -> BoardParams {
    let mut p = BoardParams::new(stock, length);
    p.ends = [
        EndCut::new(ends[0].0, ends[0].1),
        EndCut::new(ends[1].0, ends[1].1),
    ];
    p
}

/// One definition made from item 0 with these values (empty body).
fn model_with(p: BoardParams) -> Model {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let b = m
        .add_stock_item(StockItem::board("1x4", 0.02, 0.1), &mut log)
        .unwrap();
    let d = m.add_definition(
        DefinitionInfo {
            name: "A".into(),
            group: false,
        },
        &mut log,
    );
    m.set_made_from(d, Some(b), &mut log).unwrap();
    m.apply(&ModelRecord::Stock(StockRecord::SetBoard {
        definition: d,
        from: None,
        to: Some(p.into()),
    }))
    .unwrap();
    m
}

#[test]
fn a_cut_board_writes_its_four_angles() {
    let m = model_with(cut(StockId(0), 1.2, [(45.0, 0.0), (-22.5, 10.25)]));
    assert_eq!(
        to_text(&m).unwrap(),
        with_line("board 0 0 1.2 - - 45 0 -22.5 10.25")
    );
    let mut p = cut(StockId(0), 0.8, [(0.0, 0.0), (0.0, -5.0)]);
    p.rip = Some(0.05);
    p.planed = Some(0.015);
    assert_eq!(
        to_text(&model_with(p)).unwrap(),
        with_line("board 0 0 0.8 0.05 0.015 0 0 0 -5")
    );
}

#[test]
fn square_ends_write_the_record_as_before() {
    let m = model_with(BoardParams::new(StockId(0), 1.2));
    assert_eq!(to_text(&m).unwrap(), with_line("board 0 0 1.2 - -"));
}

#[test]
fn reads_the_angles_end_by_end() {
    let text = with_line("board 0 0 1.2 - - 45 0 -22.5 10.25");
    assert_eq!(
        params_of(&text),
        cut(StockId(0), 1.2, [(45.0, 0.0), (-22.5, 10.25)]).into()
    );
    let m = from_text(&text).unwrap();
    assert_eq!(
        m,
        model_with(cut(StockId(0), 1.2, [(45.0, 0.0), (-22.5, 10.25)]))
    );
    assert_eq!(to_text(&m).unwrap(), text);
}

#[test]
fn a_record_without_angles_has_square_ends() {
    let p = params_of(&with_line("board 0 0 1.2 0.05 -"));
    let PartParams::Board(board) = p else {
        panic!("{p:?}")
    };
    assert_eq!(board.ends, [EndCut::SQUARE; 2]);
    assert_eq!(board.rip, Some(0.05));
}

#[test]
fn four_zero_angles_read_as_square_and_write_without_them() {
    let text = with_line("board 0 0 1.2 - - 0 0 0 0");
    let m = from_text(&text).unwrap();
    assert_eq!(
        m.board_params(DefinitionId(0)),
        Some(&BoardParams::new(StockId(0), 1.2).into())
    );
    assert_eq!(to_text(&m).unwrap(), with_line("board 0 0 1.2 - -"));
}

#[test]
fn malformed_angles_are_bad_fields() {
    for line in [
        "board 0 0 1 - - 45",
        "board 0 0 1 - - 45 0",
        "board 0 0 1 - - 45 0 0",
        "board 0 0 1 - - 45 0 0 0 0",
        "board 0 0 1 - - x 0 0 0",
        "board 0 0 1 - - 0 0 0 x",
        "board 0 0 1 - - - 0 0 0",
        "board 0 0 1 - - 0 - 0 0",
        "board 0 0 1 - - NaN 0 0 0",
        "board 0 0 1 - - 0 0 inf 0",
        "board 0 0 1 - - \"45\" 0 0 0",
    ] {
        err_at(&with_line(line), 5, ReadErrorKind::BadField);
    }
}

#[test]
fn angles_the_model_refuses_are_rejected() {
    for line in [
        "board 0 0 1 - - 81 0 0 0",
        "board 0 0 1 - - 0 -90 0 0",
        "board 0 0 1 - - 0 0 0 80.5",
        // 45° miters at both ends of a 0.1 m wide board need more than 0.2 m.
        "board 0 0 0.15 - - 45 0 45 0",
        // Ripped narrower, they fit.
    ] {
        err_at(
            &with_line(line),
            5,
            ReadErrorKind::Rejected(ModelError::BadBoard),
        );
    }
    assert!(from_text(&with_line("board 0 0 0.15 0.05 - 45 0 45 0")).is_ok());
}

#[test]
fn cut_boards_made_by_the_model_round_trip_with_their_geometry() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let b = m
        .add_stock_item(StockItem::board("2x4", 0.0381, 0.0889), &mut log)
        .unwrap();
    for (k, ends) in [
        [(45.0, 0.0), (45.0, 0.0)],
        [(45.0, 0.0), (-45.0, 0.0)],
        [(0.0, 30.0), (22.5, -15.0)],
        [(0.0, 0.0), (0.0, 0.0)],
    ]
    .into_iter()
    .enumerate()
    {
        let at = DMat4::from_translation(DVec3::new(0.0, k as f64, 0.0));
        m.add_board(BodyId::Root, &cut(b, 1.0, ends).into(), at, &mut log)
            .unwrap();
    }
    let text = to_text(&m).unwrap();
    let back = from_text(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(to_text(&back).unwrap(), text);
}

fn angle() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.0),
        (-160i32..=160).prop_map(|n| f64::from(n) / 2.0),
        -80.0..=80.0f64,
    ]
}

proptest! {
    #[test]
    fn any_end_cuts_round_trip_exactly(
        a in proptest::collection::vec(angle(), 4),
        rip in proptest::option::of(0.01..=0.1f64),
    ) {
        let mut p = cut(StockId(0), 100.0, [(a[0], a[1]), (a[2], a[3])]);
        p.rip = rip;
        let m = model_with(p);
        let text = to_text(&m).unwrap();
        let back = from_text(&text).unwrap();
        prop_assert_eq!(&back, &m);
        prop_assert_eq!(to_text(&back).unwrap(), text);
    }
}
