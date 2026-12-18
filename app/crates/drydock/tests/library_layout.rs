// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Library window's layout (`docs/specs/m14-library-panel-layout.md`): titled panes, the
//! results header, cards, the details pane and what it shows for each kind of item.

mod library_common;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::library_panel::{
    Fetched, LIBRARY_PANE_HEIGHT, LibraryPanel, LibraryTab, library_ui, results_header,
};
use drydock::library_source::{format_length, item_rows};
use drydock::look;
use drydock_library::Kind;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use library_common::*;
use serde_json::{Value, json};

fn attrs(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

fn rows(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

// -- pure pieces ----------------------------------------------------------------------------

#[test]
fn lengths_read_in_meters_or_millimeters() {
    for (meters, text) in [
        (2.4384, "2.44 m"),
        (3.048, "3.05 m"),
        (1.2192, "1.22 m"),
        (1.0, "1 m"),
        (0.0381, "38.1 mm"),
        (0.0889, "88.9 mm"),
        (0.0183, "18.3 mm"),
        (0.0127, "12.7 mm"),
        (0.6, "600 mm"),
        (0.3, "300 mm"),
        (0.25, "250 mm"),
    ] {
        assert_eq!(format_length(meters), text, "{meters}");
    }
}

#[test]
fn the_header_names_the_category_the_search_and_the_count() {
    use LibraryTab::*;
    assert_eq!(
        results_header(Components, "Furniture/Legs", "", 2),
        "Furniture > Legs: 2 items"
    );
    assert_eq!(
        results_header(Components, "", "square", 1),
        "Search \"square\": 1 item"
    );
    assert_eq!(
        results_header(Materials, "", "  oak ", 0),
        "Search \"oak\": 0 items"
    );
    assert_eq!(
        results_header(Materials, "Wood/Oak", "white", 3),
        "Search \"white\" in Wood > Oak: 3 items"
    );
    assert_eq!(
        results_header(Components, "", "", 5),
        "All components: 5 items"
    );
    assert_eq!(
        results_header(Materials, "", "", 1),
        "All materials: 1 item"
    );
    assert_eq!(results_header(Stock, "", "", 0), "All stock items: 0 items");
}

#[test]
fn material_rows() {
    let oak2 = attrs(json!({
        "color": [0.75, 0.5, 0.25, 1.0], "texture": "oak.png", "texture_size_m": [0.6, 0.3],
        "wood.species": "Quercus alba", "wood.cut": "quarter", "finish": "oil"
    }));
    assert_eq!(
        item_rows(&Kind::Material, &oak2),
        rows(&[
            ("Texture size", "600 mm x 300 mm"),
            ("Species", "Quercus alba"),
            ("Cut", "quarter"),
            ("Finish", "oil"),
        ])
    );
    let oak1 = attrs(json!({"color": [0.7, 0.5, 0.4, 1.0], "texture": "oak.png",
                            "texture_size_m": [0.5, 0.25]}));
    assert_eq!(
        item_rows(&Kind::Material, &oak1),
        rows(&[("Texture size", "500 mm x 250 mm")])
    );
    let red = attrs(json!({"color": [1.0, 0.0, 0.0, 0.5], "texture": null}));
    assert_eq!(
        item_rows(&Kind::Material, &red),
        rows(&[("Texture", "None")])
    );
}

#[test]
fn stock_rows() {
    let board = attrs(
        json!({"thickness_m": 0.0381, "width_m": 0.0889, "nominal": "2x4 kiln dried",
        "lengths_m": [2.4384, 3.048], "grain": "length", "default_material": "material/wood/white-oak"}),
    );
    assert_eq!(
        item_rows(&Kind::Stock, &board),
        rows(&[
            ("Nominal", "2x4 kiln dried"),
            ("Thickness", "38.1 mm"),
            ("Width", "88.9 mm"),
            ("Lengths", "2.44 m, 3.05 m"),
            ("Grain", "Along the length"),
        ])
    );
    let no_lengths = attrs(json!({"thickness_m": 0.02, "width_m": 0.1, "nominal": "x",
                                  "grain": "width"}));
    assert_eq!(
        item_rows(&Kind::Stock, &no_lengths),
        rows(&[
            ("Nominal", "x"),
            ("Thickness", "20 mm"),
            ("Width", "100 mm"),
            ("Grain", "Across the width"),
        ])
    );
    let sheet = attrs(json!({"thickness_m": 0.0183, "nominal": "3/4 plywood",
                             "sheet_size_m": [2.4384, 1.2192], "grain": "none"}));
    assert_eq!(
        item_rows(&Kind::Stock, &sheet),
        rows(&[
            ("Nominal", "3/4 plywood"),
            ("Thickness", "18.3 mm"),
            ("Sheet size", "2.44 m x 1.22 m"),
            ("Grain", "None"),
        ])
    );
}

#[test]
fn components_have_no_rows_and_bad_values_are_left_out() {
    assert!(item_rows(&Kind::Component, &attrs(json!({"anything": 1}))).is_empty());
    let odd = attrs(json!({"thickness_m": "thick", "nominal": 4, "grain": "diagonal"}));
    assert!(item_rows(&Kind::Stock, &odd).is_empty());
}

// -- the source ----------------------------------------------------------------------------

#[test]
fn details_carry_the_description_and_the_rows_of_the_entrys_version() {
    let w = world();
    let oak = w.entry(Kind::Material, OAK);
    let d = w.fresh_source().details(&oak).unwrap();
    assert_eq!(d.description, "About White oak");
    assert_eq!(d.rows[0], ("Texture size".into(), "600 mm x 300 mm".into()));
    let old = w.at(Kind::Material, OAK, 1);
    let d = w.fresh_source().details(&old).unwrap();
    assert_eq!(d.rows, rows(&[("Texture size", "500 mm x 250 mm")]));
    let hinge = w.entry(Kind::Component, HINGE);
    let d = w.fresh_source().details(&hinge).unwrap();
    assert_eq!(d.description, "About Euro hinge 35 mm");
    assert!(d.rows.is_empty());
}

#[test]
fn the_source_knows_the_library_title_after_it_has_talked_to_it() {
    let w = world();
    let source = w.fresh_source();
    assert_eq!(source.title(), None);
    source.entries("", Kind::Component).unwrap();
    assert_eq!(source.title().as_deref(), Some("Test library"));
}

// -- the panel ------------------------------------------------------------------------------

fn settle(panel: &mut LibraryPanel) -> Vec<Fetched> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    loop {
        out.extend(panel.poll());
        if !panel.busy() {
            return out;
        }
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_for_details(panel: &mut LibraryPanel) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while panel.details().is_none() {
        let _ = panel.poll();
        assert!(Instant::now() < deadline, "no details arrived");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn listed(w: &World, tab: LibraryTab) -> LibraryPanel {
    let ctx = egui::Context::default();
    let mut panel = LibraryPanel::new(Some(Arc::new(w.fresh_source())));
    assert_eq!(panel.header(), None);
    assert_eq!(panel.library_title(), None);
    panel.set_tab(&ctx, tab);
    settle(&mut panel);
    panel
}

fn index_of(panel: &LibraryPanel, title: &str) -> usize {
    panel
        .listing()
        .unwrap()
        .entries
        .iter()
        .position(|e| e.title == title)
        .unwrap_or_else(|| panic!("{title} not listed"))
}

#[test]
fn the_panel_header_follows_the_search_not_the_text_field() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = listed(&w, LibraryTab::Components);
    let n = panel.listing().unwrap().entries.len();
    assert_eq!(panel.header(), Some(format!("All components: {n} items")));
    assert_eq!(panel.library_title().as_deref(), Some("Test library"));
    panel.set_category(&ctx, "Hardware/Hinges");
    settle(&mut panel);
    assert_eq!(panel.header().as_deref(), Some("Hardware > Hinges: 1 item"));
    panel.query = "typed but not searched".into();
    assert_eq!(panel.header().as_deref(), Some("Hardware > Hinges: 1 item"));
    panel.set_category(&ctx, "");
    panel.query = "hinge".into();
    panel.search(&ctx);
    settle(&mut panel);
    assert_eq!(panel.header().as_deref(), Some("Search \"hinge\": 1 item"));
}

#[test]
fn selecting_loads_details_without_making_the_panel_busy() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = listed(&w, LibraryTab::Stock);
    assert!(panel.details().is_none());
    let i = index_of(&panel, "3/4 plywood");
    panel.select(&ctx, Some(i));
    assert_eq!(panel.selected, Some(i));
    assert!(!panel.busy(), "details do not disable the actions");
    wait_for_details(&mut panel);
    let d = panel.details().unwrap();
    assert_eq!(d.description, "About 3/4 plywood");
    assert!(
        d.rows
            .contains(&("Sheet size".into(), "2.44 m x 1.22 m".into()))
    );
    // Another selection drops the old details; clearing drops them too.
    let j = index_of(&panel, "2×4 SPF");
    panel.select(&ctx, Some(j));
    assert!(
        panel
            .details()
            .is_none_or(|d| d.description == "About 2×4 SPF")
    );
    wait_for_details(&mut panel);
    assert_eq!(panel.details().unwrap().description, "About 2×4 SPF");
    panel.select(&ctx, None);
    assert_eq!(panel.selected, None);
    assert!(panel.details().is_none());
}

// -- the window -----------------------------------------------------------------------------

struct State {
    panel: LibraryPanel,
    got: Vec<Fetched>,
}

fn harness_sized(panel: LibraryPanel, size: egui::Vec2) -> Harness<'static, State> {
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(0.05)
        .build_ui_state(
            |ui, s: &mut State| {
                let got = s.panel.poll();
                s.got.extend(got);
                library_ui(ui, &mut s.panel);
            },
            State { panel, got: vec![] },
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

fn harness(panel: LibraryPanel) -> Harness<'static, State> {
    harness_sized(panel, egui::vec2(1100.0, 700.0))
}

fn loaded(w: &World, tab: LibraryTab) -> Harness<'static, State> {
    harness(listed(w, tab))
}

/// The results card titled `title`: the first node with that label (the details pane repeats the
/// title further on in the tree once the item is selected).
fn card<'a>(h: &'a Harness<'static, State>, title: &'a str) -> egui_kittest::Node<'a> {
    h.get_all_by_label(title)
        .next()
        .unwrap_or_else(|| panic!("no card {title}"))
}

/// Frames until nothing is busy and the selected item's details (if any) are there.
fn pump(h: &mut Harness<'static, State>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    h.step();
    loop {
        let s = h.state();
        let waiting = s.panel.busy() || (s.panel.selected.is_some() && s.panel.details().is_none());
        if !waiting {
            break;
        }
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
    h.run();
}

#[test]
fn the_window_names_its_panes() {
    let w = world();
    let h = loaded(&w, LibraryTab::Components);
    h.get_by_label("Library: Test library");
    h.get_by_label("Categories");
    h.get_by_label("Details");
    h.get_by_label("All");
    h.get_by_label("Hinges (1)");
    let n = h.state().panel.listing().unwrap().entries.len();
    h.get_by_label(&format!("All components: {n} items"));
    h.get_by_label("Select an item to see its details.");
    assert!(h.get_by_label("Insert").accesskit_node().is_disabled());
}

#[test]
fn the_header_changes_with_the_category_and_the_search() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    h.get_by_label("Hinges (1)").click();
    pump(&mut h);
    h.get_by_label("Hardware > Hinges: 1 item");
    h.get_by_label("Euro hinge 35 mm");
    h.get_by_label("All").click();
    pump(&mut h);
    h.state_mut().panel.query = "zzzz".into();
    let ctx = h.ctx.clone();
    h.state_mut().panel.search(&ctx);
    pump(&mut h);
    h.get_by_label("Search \"zzzz\": 0 items");
    h.get_by_label("No items found");
}

#[test]
fn results_are_cards_with_96_point_thumbnails() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    // Let the pictures arrive.
    let deadline = Instant::now() + Duration::from_secs(10);
    while h
        .query_by_label_contains(": Euro hinge 35 mm")
        .is_none_or(|n| {
            n.accesskit_node()
                .label()
                .is_none_or(|l| !l.starts_with("Thumbnail"))
        })
    {
        assert!(Instant::now() < deadline, "the thumbnail never arrived");
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    let thumb = h.get_by_label("Thumbnail: Euro hinge 35 mm").rect();
    assert_eq!((thumb.width(), thumb.height()), (96.0, 96.0));
    // The card (the title's node) is at least as wide as the picture and holds it.
    let card = h.get_by_label("Euro hinge 35 mm").rect();
    assert!(card.width() >= 96.0 && card.contains_rect(thumb));
    assert!(
        card.bottom() > thumb.bottom(),
        "the title sits under the picture"
    );
    // A row without a picture draws a placeholder of the same size.
    let hollow = h.get_by_label("No thumbnail: Hollow").rect();
    assert_eq!((hollow.width(), hollow.height()), (96.0, 96.0));
}

#[test]
fn selecting_a_component_shows_its_details_and_insert() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    card(&h, "Euro hinge 35 mm").click();
    pump(&mut h);
    h.get_by_label("About Euro hinge 35 mm");
    h.get_by_label("hinge, hardware");
    assert!(!h.get_by_label("Insert").accesskit_node().is_disabled());
    assert!(
        h.query_by_label("Select an item to see its details.")
            .is_none()
    );
    h.get_by_label("Insert").click();
    pump(&mut h);
    assert!(matches!(
        h.state().got.as_slice(),
        [Fetched::Component { .. }]
    ));
}

#[test]
fn selecting_a_material_shows_its_values_and_both_actions() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Materials);
    card(&h, "White oak").click();
    pump(&mut h);
    h.get_by_label("About White oak");
    for label in [
        "Texture size",
        "600 mm x 300 mm",
        "Species",
        "Quercus alba",
        "Finish",
        "oil",
    ] {
        h.get_by_label(label);
    }
    assert!(!h.get_by_label("Apply").accesskit_node().is_disabled());
    assert!(
        !h.get_by_label("Add to Model")
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn selecting_stock_shows_its_size_and_grain() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Stock);
    card(&h, "2×4 SPF").click();
    pump(&mut h);
    for label in [
        "About 2×4 SPF",
        "Nominal",
        "2x4 kiln dried",
        "Thickness",
        "38.1 mm",
        "Width",
        "88.9 mm",
        "Lengths",
        "2.44 m, 3.05 m",
        "Grain",
        "Along the length",
    ] {
        h.get_by_label(label);
    }
    assert!(
        !h.get_by_label("Add to Model")
            .accesskit_node()
            .is_disabled()
    );
    card(&h, "3/4 plywood").click();
    pump(&mut h);
    h.get_by_label("Sheet size");
    h.get_by_label("2.44 m x 1.22 m");
    assert!(
        h.query_by_label("Lengths").is_none(),
        "the old item's rows are gone"
    );
}

#[test]
fn a_double_click_on_a_component_card_inserts_it() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    card(&h, "Euro hinge 35 mm").click();
    h.step();
    card(&h, "Euro hinge 35 mm").click();
    h.step();
    pump(&mut h);
    assert!(matches!(
        h.state().got.as_slice(),
        [Fetched::Component { .. }]
    ));
    assert_eq!(
        h.state().panel.selected,
        Some(index_of(&h.state().panel, "Euro hinge 35 mm"))
    );
}

#[test]
fn a_double_click_on_a_material_card_only_selects_it() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Materials);
    card(&h, "White oak").click();
    h.step();
    card(&h, "White oak").click();
    h.step();
    pump(&mut h);
    assert!(h.state().got.is_empty());
    assert!(h.state().panel.selected.is_some());
}

#[test]
fn the_panes_stay_bounded_so_the_dialog_can_fit_them() {
    // In a very tall window the lists must not stretch to fill it: the actions stay near the
    // top, below the panes' fixed height.
    let w = world();
    let h = harness_sized(
        listed(&w, LibraryTab::Components),
        egui::vec2(1100.0, 4000.0),
    );
    let insert = h.get_by_label("Insert").rect();
    assert!(
        insert.bottom() < LIBRARY_PANE_HEIGHT + 400.0,
        "Insert is at {}",
        insert.bottom()
    );
    let categories = h.get_by_label("Categories").rect();
    assert!(insert.bottom() > categories.top() + LIBRARY_PANE_HEIGHT - 1.0);
}

#[test]
fn the_offline_and_empty_messages_show_in_the_window() {
    let w = world();
    let h = loaded(&w, LibraryTab::Components);
    assert!(h.query_by_label_contains("Offline").is_none());
    let panel = LibraryPanel::new(None);
    let mut h = harness(panel);
    let ctx = h.ctx.clone();
    h.state_mut().panel.search(&ctx);
    h.run();
    h.get_by_label("The library is not available");
}
