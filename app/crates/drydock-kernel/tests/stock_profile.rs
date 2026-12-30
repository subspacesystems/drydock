// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A board stock item's cross-section (`docs/specs/m19-profile-stock.md`): the checks, undo,
//! the native file and copy/paste.

use drydock_kernel::copy::{extract, insert};
use drydock_kernel::format::*;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec2};
use proptest::prelude::*;

const W: f64 = 0.089;
const T: f64 = 0.019;

/// Points from fractions of the width and thickness.
fn outline(fractions: &[(f64, f64)]) -> Vec<DVec2> {
    fractions
        .iter()
        .map(|&(x, y)| DVec2::new(x * W, y * T))
        .collect()
}

fn rectangle() -> Vec<DVec2> {
    outline(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)])
}

/// A casing: flat back, stepped face.
fn casing() -> Vec<DVec2> {
    outline(&[
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.75, 1.0),
        (0.6, 0.6),
        (0.2, 0.5),
        (0.0, 0.3),
    ])
}

/// A quarter round of radius 1 (in fractions) with `n` arc segments: `n + 2` points.
fn quarter_round(n: usize) -> Vec<DVec2> {
    let mut points = vec![(0.0, 0.0)];
    for k in 0..=n {
        let a = std::f64::consts::FRAC_PI_2 * k as f64 / n as f64;
        points.push(match k {
            0 => (1.0, 0.0),
            k if k == n => (0.0, 1.0),
            _ => (a.cos(), a.sin()),
        });
    }
    outline(&points)
}

fn good(points: &[DVec2]) -> bool {
    profile_is_good(points, W, T)
}

fn profiled(name: &str, points: Vec<DVec2>) -> StockItem {
    let mut item = StockItem::board(name, T, W);
    item.profile = Some(points);
    item
}

#[test]
fn the_limits_are_as_specified() {
    assert_eq!(MIN_PROFILE_POINTS, 3);
    assert_eq!(MAX_PROFILE_POINTS, 128);
    assert_eq!(PROFILE_TOLERANCE, 1e-6);
}

#[test]
fn ordinary_outlines_are_good() {
    assert!(good(&rectangle()));
    assert!(good(&casing()));
    assert!(good(&quarter_round(8)));
    // A triangle reaches all four sides too.
    assert!(good(&outline(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)])));
    // A point on a straight run is fine.
    let mut with_middle = rectangle();
    with_middle.insert(1, DVec2::new(W / 2.0, 0.0));
    assert!(good(&with_middle));
}

#[test]
fn the_point_count_is_limited() {
    assert!(!good(&[]));
    assert!(!good(&outline(&[(0.0, 0.0), (1.0, 1.0)])));
    assert!(good(&quarter_round(126)), "128 points");
    assert!(!good(&quarter_round(127)), "129 points");
}

#[test]
fn every_side_of_the_rectangle_must_be_reached() {
    for (sx, sy) in [(0.9, 1.0), (1.0, 0.9)] {
        let short: Vec<DVec2> = rectangle()
            .iter()
            .map(|&p| p * DVec2::new(sx, sy))
            .collect();
        assert!(!good(&short), "{short:?}");
    }
    for offset in [DVec2::new(0.001, 0.0), DVec2::new(0.0, 0.001)] {
        // Keeps the far side in place, so only the near one is missed.
        let mut moved = rectangle();
        for p in &mut moved {
            if p.dot(offset) == 0.0 {
                *p += offset;
            }
        }
        assert!(!good(&moved), "{moved:?}");
    }
}

#[test]
fn points_stay_inside_the_rectangle() {
    for offset in [
        DVec2::new(1e-3, 0.0),
        DVec2::new(-1e-3, 0.0),
        DVec2::new(0.0, 1e-3),
        DVec2::new(0.0, -1e-3),
    ] {
        for k in 0..rectangle().len() {
            let mut p = rectangle();
            p[k] += offset;
            let outside = p[k].x < 0.0 || p[k].x > W || p[k].y < 0.0 || p[k].y > T;
            if outside {
                assert!(!good(&p), "{p:?}");
            }
        }
    }
}

#[test]
fn the_sides_have_a_micrometer_of_tolerance() {
    let at = |x: f64| {
        let mut p = rectangle();
        p[1].x = x;
        p[2].x = x;
        p
    };
    assert!(good(&at(W + 5e-7)));
    assert!(good(&at(W - 5e-7)));
    assert!(!good(&at(W + 1e-5)));
    assert!(!good(&at(W - 1e-5)));
}

#[test]
fn numbers_must_be_finite() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut p = casing();
        p[4].x = bad;
        assert!(!good(&p));
        let mut p = casing();
        p[4].y = bad;
        assert!(!good(&p));
    }
}

#[test]
fn the_outline_runs_counter_clockwise() {
    for points in [rectangle(), casing(), quarter_round(8)] {
        let mut reversed = points;
        reversed.reverse();
        assert!(!good(&reversed), "{reversed:?}");
    }
}

#[test]
fn a_point_is_not_repeated() {
    let mut closed = casing();
    closed.push(closed[0]);
    assert!(!good(&closed), "closed explicitly");
    let mut twice = casing();
    twice.insert(3, twice[2]);
    assert!(!good(&twice));
    let mut nearly = casing();
    nearly.insert(3, nearly[2] - DVec2::new(5e-7, 0.0));
    assert!(!good(&nearly), "closer than the tolerance");
}

#[test]
fn the_outline_does_not_cross_or_touch_itself() {
    // A bow tie.
    assert!(!good(&outline(&[
        (0.0, 0.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0)
    ])));
    // Two edges cross, though the signed area is positive.
    assert!(!good(&outline(&[
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.25, 0.25),
        (0.75, 0.25),
        (0.0, 1.0),
    ])));
    // A vertex lies on an edge it isn't part of.
    assert!(!good(&outline(&[
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.5, 0.0),
        (0.0, 1.0),
    ])));
    // Two vertices coincide without being neighbours (a pinch).
    assert!(!good(&outline(&[
        (0.0, 0.0),
        (0.5, 0.5),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.5, 0.5),
        (0.0, 1.0),
    ])));
    // A spike: the next edge folds back along the one before.
    assert!(!good(&outline(&[
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.0, 1.0),
        (0.0, 0.25),
        (0.0, 0.5),
    ])));
}

#[test]
fn an_item_with_a_profile_is_checked() {
    assert!(stock_item_is_good(&profiled("Casing", casing())));
    let mut reversed = casing();
    reversed.reverse();
    assert!(!stock_item_is_good(&profiled("Casing", reversed)));
    // The profile must fit the item's own sizes.
    let mut narrow = profiled("Casing", casing());
    narrow.kind = StockKind::Board {
        width: W / 2.0,
        lengths: Vec::new(),
    };
    assert!(!stock_item_is_good(&narrow));
    let mut thick = profiled("Casing", casing());
    thick.thickness = T * 2.0;
    assert!(!stock_item_is_good(&thick));
    // Sheets have no profile.
    let mut sheet = StockItem::sheet("Ply", T, 2.4, W);
    sheet.profile = Some(rectangle());
    assert!(!stock_item_is_good(&sheet));
}

#[test]
fn constructors_give_no_profile() {
    assert_eq!(StockItem::board("a", T, W).profile, None);
    assert_eq!(StockItem::sheet("b", T, 2.4, 1.2).profile, None);
}

#[test]
fn a_bad_profile_is_refused_and_nothing_changes() {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let mut reversed = casing();
    reversed.reverse();
    assert_eq!(
        m.add_stock_item(profiled("Casing", reversed.clone()), &mut log),
        Err(ModelError::BadStockItem)
    );
    assert_eq!(m, Model::new());
    let id = m
        .add_stock_item(profiled("Casing", casing()), &mut log)
        .unwrap();
    let before = m.clone();
    assert_eq!(
        m.set_stock_item(id, profiled("Casing", reversed), &mut log),
        Err(ModelError::BadStockItem)
    );
    assert_eq!(m, before);
}

#[test]
fn undo_and_redo_bring_the_profile_back() {
    let mut m = Model::new();
    let mut undo = UndoStack::new();
    let mut states = vec![m.clone()];
    let mut log = ModelEdit::new();
    let id = m
        .add_stock_item(profiled("Casing", casing()), &mut log)
        .unwrap();
    undo.push("Add", log);
    states.push(m.clone());
    let mut log = ModelEdit::new();
    m.set_stock_item(id, profiled("Casing", quarter_round(6)), &mut log)
        .unwrap();
    undo.push("Set", log);
    states.push(m.clone());
    let mut log = ModelEdit::new();
    m.remove_stock_item(id, &mut log).unwrap();
    undo.push("Remove", log);
    states.push(m.clone());
    assert_ne!(states[1], states[2], "the profile is part of the item");
    for want in states.iter().rev().skip(1) {
        undo.undo(&mut m).unwrap();
        assert_eq!(&m, want);
    }
    for want in states.iter().skip(1) {
        undo.redo(&mut m).unwrap();
        assert_eq!(&m, want);
    }
}

// -- the native file ----------------------------------------------------------------------

const TRIANGLE: &str = "drydock-model 12\n\
    stockitem 0 board 0.02 0.1 length - \"Trim\" \"\"\n\
    source stock 0 \"official\" \"trim\" \"1\"\n\
    stockprofile 0 0 0 0.1 0 0 0.02\n\
    body root\n\
    end\n";

fn triangle_model() -> Model {
    let mut m = Model::new();
    let mut item = StockItem::board("Trim", 0.02, 0.1);
    item.nominal = String::new();
    item.source = Some(drydock_kernel::meta::Source::new("official", "trim", "1"));
    item.profile = Some(vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.1, 0.0),
        DVec2::new(0.0, 0.02),
    ]);
    m.add_stock_item(item, &mut ModelEdit::new()).unwrap();
    m
}

#[test]
fn a_profile_is_written_as_its_own_record_in_version_twelve() {
    assert_eq!(to_text(&triangle_model()).unwrap(), TRIANGLE);
    assert_eq!(from_text(TRIANGLE).unwrap(), triangle_model());
}

#[test]
fn only_a_profile_makes_it_version_twelve() {
    let mut m = Model::new();
    let id = m
        .add_stock_item(StockItem::board("2x4", T, W), &mut ModelEdit::new())
        .unwrap();
    let plain = to_text(&m).unwrap();
    assert!(plain.starts_with("drydock-model 10\n"), "{plain}");
    assert!(!plain.contains("stockprofile"), "{plain}");
    m.set_stock_item(id, profiled("2x4", casing()), &mut ModelEdit::new())
        .unwrap();
    assert!(to_text(&m).unwrap().starts_with("drydock-model 12\n"));
    m.remove_stock_item(id, &mut ModelEdit::new()).unwrap();
    assert!(to_text(&m).unwrap().starts_with("drydock-model 1\n"));
}

fn read_err(text: &str) -> (usize, ReadErrorKind) {
    let error = from_text(text).expect_err(text);
    (error.line, error.kind)
}

/// A file of `version` with board stock item 0 (0.02 x 0.1) and sheet stock item 1, then
/// `line` (line 4).
fn with_line(version: u32, line: &str) -> String {
    format!(
        "drydock-model {version}\n\
         stockitem 0 board 0.02 0.1 length - \"Trim\" \"\"\n\
         stockitem 1 sheet 0.02 2 0.1 length - \"Ply\" \"\"\n\
         {line}\nbody root\nend\n"
    )
}

#[test]
fn bad_profile_records_are_errors() {
    let ok = "stockprofile 0 0 0 0.1 0 0 0.02";
    assert!(from_text(&with_line(12, ok)).is_ok());
    for version in [10, 11] {
        assert_eq!(
            read_err(&with_line(version, ok)),
            (4, ReadErrorKind::UnknownRecord)
        );
    }
    for line in [
        "stockprofile",
        "stockprofile 0",
        "stockprofile 0 0 0 0.1 0",
        "stockprofile 0 0 0 0.1 0 0 0.02 0.05",
        "stockprofile x 0 0 0.1 0 0 0.02",
        "stockprofile 0 0 0 0.1 0 0 nan",
        "stockprofile 0 0 0 0.1 0 0 \"0.02\"",
    ] {
        assert_eq!(
            read_err(&with_line(12, line)),
            (4, ReadErrorKind::BadField),
            "{line}"
        );
    }
    assert_eq!(
        read_err(&with_line(12, "stockprofile 7 0 0 0.1 0 0 0.02")),
        (
            4,
            ReadErrorKind::Rejected(ModelError::MissingStock(StockId(7)))
        )
    );
    for line in [
        // Clockwise.
        "stockprofile 0 0 0 0 0.02 0.1 0",
        // Short of the width.
        "stockprofile 0 0 0 0.05 0 0 0.02",
        // A sheet.
        "stockprofile 1 0 0 0.1 0 0 0.02",
    ] {
        assert_eq!(
            read_err(&with_line(12, line)),
            (4, ReadErrorKind::Rejected(ModelError::BadStockItem)),
            "{line}"
        );
    }
    let twice = with_line(12, &format!("{ok}\n{ok}"));
    assert_eq!(read_err(&twice), (5, ReadErrorKind::BadField));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_stepped_moulding_is_good_however_it_starts_and_mirrored(
        heights in proptest::collection::vec(0.2f64..1.0, 2..40),
        tall in any::<prop::sample::Index>(),
        start in any::<prop::sample::Index>(),
    ) {
        let points = moulding(&heights, tall.index(heights.len()));
        prop_assert!(good(&points), "{points:?}");
        let mut rotated = points.clone();
        rotated.rotate_left(start.index(points.len()));
        prop_assert!(good(&rotated), "{rotated:?}");
        let mirrored: Vec<DVec2> =
            points.iter().rev().map(|p| DVec2::new(W - p.x, p.y)).collect();
        prop_assert!(good(&mirrored), "{mirrored:?}");
    }

    #[test]
    fn a_broken_moulding_is_refused(
        heights in proptest::collection::vec(0.2f64..1.0, 2..40),
        tall in any::<prop::sample::Index>(),
        at in any::<prop::sample::Index>(),
    ) {
        let points = moulding(&heights, tall.index(heights.len()));
        let k = at.index(points.len());
        let mut repeated = points.clone();
        repeated.insert(k, points[k]);
        prop_assert!(!good(&repeated));
        let mut reversed = points.clone();
        reversed.reverse();
        prop_assert!(!good(&reversed));
        let narrow: Vec<DVec2> = points.iter().map(|p| DVec2::new(p.x * 0.9, p.y)).collect();
        prop_assert!(!good(&narrow));
        let shifted: Vec<DVec2> = points.iter().map(|p| *p + DVec2::new(0.0, 0.001)).collect();
        prop_assert!(!good(&shifted));
        // A top point pushed below the back face crosses the bottom edge or leaves the box.
        let mut through = points.clone();
        let top = 2 + at.index(heights.len());
        through[top].y = -0.001;
        prop_assert!(!good(&through));
    }

    #[test]
    fn profiles_round_trip_exactly(
        heights in proptest::collection::vec(0.2f64..1.0, 2..20),
        tall in any::<prop::sample::Index>(),
    ) {
        let mut m = Model::new();
        let points = moulding(&heights, tall.index(heights.len()));
        m.add_stock_item(profiled("Trim", points), &mut ModelEdit::new()).unwrap();
        m.add_stock_item(StockItem::board("2x4", T, W), &mut ModelEdit::new()).unwrap();
        let text = to_text(&m).unwrap();
        let back = from_text(&text).unwrap();
        prop_assert_eq!(&back, &m);
        prop_assert_eq!(to_text(&back).unwrap(), text);
    }
}

/// Flat back from (0, 0) to (W, 0), then a face running right to left through `heights`
/// (fractions of the thickness), the one at `tall` raised to the full thickness.
fn moulding(heights: &[f64], tall: usize) -> Vec<DVec2> {
    let last = (heights.len() - 1) as f64;
    let mut fractions = vec![(0.0, 0.0), (1.0, 0.0)];
    for (i, &h) in heights.iter().enumerate() {
        let x = 1.0 - i as f64 / last;
        fractions.push((x, if i == tall { 1.0 } else { h }));
    }
    outline(&fractions)
}

// -- copy and paste -----------------------------------------------------------------------

/// A model with one empty component instance made from `item`.
fn made_from_model(item: StockItem) -> (Model, InstanceId) {
    let mut m = Model::new();
    let mut log = ModelEdit::new();
    let stock = m.add_stock_item(item, &mut log).unwrap();
    let d = m.add_definition(
        DefinitionInfo {
            name: "Part".into(),
            group: false,
        },
        &mut log,
    );
    m.set_made_from(d, Some(stock), &mut log).unwrap();
    let i = m
        .add_instance(
            BodyId::Root,
            Instance {
                definition: d,
                transform: DMat4::IDENTITY,
                material: None,
                name: String::new(),
            },
            &mut log,
        )
        .unwrap();
    (m, i)
}

fn paste_into(target: &mut Model, source: &Model, i: InstanceId) {
    let clip = extract(source, BodyId::Root, &[Entity::Instance(i)]).unwrap();
    insert(
        target,
        BodyId::Root,
        &clip,
        DMat4::IDENTITY,
        &mut UndoStack::new(),
        "Paste",
    )
    .unwrap();
}

#[test]
fn a_paste_brings_the_profile_and_matches_on_it() {
    let (source, i) = made_from_model(profiled("Casing", casing()));
    // Into a model whose item of that name differs only in the profile: a second item.
    for other in [None, Some(quarter_round(6))] {
        let mut target = Model::new();
        let mut item = StockItem::board("Casing", T, W);
        item.profile = other.clone();
        target.add_stock_item(item, &mut ModelEdit::new()).unwrap();
        paste_into(&mut target, &source, i);
        let items: Vec<(String, Option<Vec<DVec2>>)> = target
            .stock_items()
            .map(|(_, item)| (item.name.clone(), item.profile.clone()))
            .collect();
        assert_eq!(
            items,
            vec![
                ("Casing".to_string(), other),
                ("Casing 2".to_string(), Some(casing())),
            ]
        );
    }
    // Into a model with the same item: reused.
    let mut target = source.clone();
    paste_into(&mut target, &source, i);
    assert_eq!(target.stock_items().count(), 1);
}
