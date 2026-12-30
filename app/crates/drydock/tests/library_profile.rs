// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Library stock with a `profile` attribute (`docs/specs/m19-profile-library.md`): the client
//! reads it into the stock item, and refuses an item whose profile is bad.

mod library_common;

use drydock::editor::Editor;
use drydock::library_source::LibraryEntry;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::{StockKind, stock_item_is_good};
use drydock_library::Kind;
use glam::DVec2;
use library_common::*;
use serde_json::{Value, json};

const TRIM: &str = "stock/test/trim";
const WIDTH: f64 = 0.0889;
const THICK: f64 = 0.0191;

/// A moulded outline: a flat back, one straight edge and a chamfered face.
fn outline() -> Vec<[f64; 2]> {
    vec![
        [0.0, 0.0],
        [WIDTH, 0.0],
        [WIDTH, 0.007],
        [0.070, 0.0095],
        [0.065, THICK],
        [0.0, THICK],
    ]
}

fn lumber(profile: Value) -> Value {
    json!({"nominal": "1x4 base", "thickness_m": THICK, "width_m": WIDTH,
           "lengths_m": [2.4384], "grain": "length", "profile": profile})
}

/// `world()` plus one stock item, `TRIM`, with these attributes.
fn world_with(attributes: Value) -> (World, LibraryEntry) {
    let w = world();
    w.server.add_item(
        item(TRIM, Kind::Stock, "Base trim", &["trim"], "Trim", 1),
        vec![version(TRIM, 1, Kind::Stock, &[], attributes, None)],
    );
    let entry = w
        .source
        .entries("", Kind::Stock)
        .unwrap()
        .into_iter()
        .find(|e| e.item == TRIM)
        .expect("the trim item is listed");
    (w, entry)
}

fn points(list: &[[f64; 2]]) -> Vec<DVec2> {
    list.iter().map(|p| DVec2::new(p[0], p[1])).collect()
}

fn assert_refused(attributes: Value, why: &str) {
    let (w, entry) = world_with(attributes);
    for result in [
        w.source.fetch_stock(&entry).map(|_| ()),
        w.source.fetch_stock_with_material(&entry).map(|_| ()),
    ] {
        let error = result.expect_err(why);
        assert!(error.contains("Base trim"), "{why}: {error}");
        assert!(!error.contains('\n'), "{why}");
    }
}

#[test]
fn a_profile_is_read_as_given() {
    let (w, entry) = world_with(lumber(json!(outline())));
    let stock = w.source.fetch_stock(&entry).unwrap();
    assert_eq!(stock.profile, Some(points(&outline())));
    assert_eq!(
        stock.kind,
        StockKind::Board {
            width: WIDTH,
            lengths: vec![2.4384]
        }
    );
    assert!(stock_item_is_good(&stock));
}

#[test]
fn no_profile_or_null_is_a_plain_board() {
    let (w, entry) = world_with(lumber(Value::Null));
    assert_eq!(w.source.fetch_stock(&entry).unwrap().profile, None);
    let spf = w.entry(Kind::Stock, SPF);
    assert_eq!(w.source.fetch_stock(&spf).unwrap().profile, None);
}

#[test]
fn a_profile_that_is_not_a_list_of_pairs_is_refused() {
    for (bad, why) in [
        (json!("ogee"), "a string"),
        (json!({"x": 0}), "an object"),
        (json!([]), "an empty list"),
        (json!([0.0, 0.0, 0.1, 0.0]), "a flat list"),
        (
            json!([[0.0, 0.0], [WIDTH, 0.0], [WIDTH, THICK, 0.0], [0.0, THICK]]),
            "three numbers",
        ),
        (
            json!([[0.0, 0.0], [WIDTH, 0.0], [WIDTH], [0.0, THICK]]),
            "one number",
        ),
        (
            json!([[0.0, 0.0], [WIDTH, 0.0], [WIDTH, "a"], [0.0, THICK]]),
            "a string coordinate",
        ),
        (
            json!([[0.0, 0.0], [WIDTH, 0.0], null, [WIDTH, THICK], [0.0, THICK]]),
            "a null point",
        ),
    ] {
        assert_refused(lumber(bad), why);
    }
}

#[test]
fn a_bad_outline_is_refused() {
    let mut clockwise = outline();
    clockwise.reverse();
    let mut closed = outline();
    closed.push(closed[0]);
    let mut close_points = outline();
    close_points.insert(1, [2e-6, 0.0]);
    for (bad, why) in [
        (vec![[0.0, 0.0], [WIDTH, THICK]], "two points"),
        (clockwise, "clockwise"),
        (closed, "the first point repeated"),
        (close_points, "points 2e-6 m apart"),
        (
            vec![[0.0, 0.0], [0.05, 0.0], [0.05, THICK], [0.0, THICK]],
            "narrower than the width",
        ),
        (
            vec![[0.0, 0.0], [WIDTH, 0.0], [WIDTH, 0.2], [0.0, THICK]],
            "outside the rectangle",
        ),
        (
            vec![[0.0, 0.0], [WIDTH, THICK], [WIDTH, 0.0], [0.0, THICK]],
            "crossing edges",
        ),
    ] {
        assert_refused(lumber(json!(bad)), why);
    }
}

#[test]
fn a_profile_on_sheet_goods_is_refused() {
    assert_refused(
        json!({"nominal": "3/4 ply", "thickness_m": THICK, "sheet_size_m": [2.4384, 1.2192],
               "grain": "length",
               "profile": [[0.0, 0.0], [1.2192, 0.0], [1.2192, THICK], [0.0, THICK]]}),
        "a sheet with a profile",
    );
}

#[test]
fn adding_the_item_to_the_model_keeps_the_profile() {
    let (w, entry) = world_with(lumber(json!(outline())));
    let stock = w.source.fetch_stock_with_material(&entry).unwrap().item;
    let mut model = Model::new();
    let mut editor = Editor::default();
    let added = editor.add_library_stock(&mut model, stock).unwrap();
    let (id, kept) = model.stock_items().next().unwrap();
    assert_eq!(id, added);
    assert_eq!(kept.profile, Some(points(&outline())));
}
