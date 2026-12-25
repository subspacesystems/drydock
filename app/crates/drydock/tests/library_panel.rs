// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Library window (`docs/specs/m14-library-panel.md`): the panel's search, categories and
//! fetching against the fake library server, the window with egui_kittest, the offline cases and
//! the folder the library keeps its files in.

mod library_common;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::chrome::{MenuState, menu_bar};
use drydock::editor::Editor;
use drydock::input::Action;
use drydock::library_panel::{
    CategoryRow, Fetched, LibraryPanel, LibraryTab, apply_fetched, category_rows, library_root,
    library_ui,
};
use drydock::look;
use drydock::viewstate::{Effect, ViewState};
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_library::{CategoryNode, CategoryTree, Kind};
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use library_common::*;

const HINGE_TITLE: &str = "Euro hinge 35 mm";

fn panel_for(w: &World) -> LibraryPanel {
    LibraryPanel::new(Some(Arc::new(w.fresh_source())))
}

/// Run `poll` until nothing is busy (at most 10 s); the fetched items.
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

fn titles(panel: &LibraryPanel) -> Vec<String> {
    panel
        .listing()
        .expect("a listing")
        .entries
        .iter()
        .map(|e| e.title.clone())
        .collect()
}

fn index_of(panel: &LibraryPanel, title: &str) -> usize {
    panel
        .listing()
        .expect("a listing")
        .entries
        .iter()
        .position(|e| e.title == title)
        .unwrap_or_else(|| panic!("{title} not listed"))
}

fn search_all(panel: &mut LibraryPanel, ctx: &egui::Context) {
    panel.search(ctx);
    assert!(settle(panel).is_empty());
}

// -- pure pieces ----------------------------------------------------------------------------

#[test]
fn tabs_map_to_kinds_and_labels() {
    assert_eq!(LibraryTab::default(), LibraryTab::Components);
    assert_eq!(
        LibraryTab::ALL.map(|t| t.kind()),
        [Kind::Component, Kind::Material, Kind::Stock]
    );
    assert_eq!(
        LibraryTab::ALL.map(|t| t.label()),
        ["Components", "Materials", "Stock"]
    );
}

#[test]
fn category_rows_flatten_depth_first_with_paths() {
    let node = |name: &str, count: u64, children: Vec<CategoryNode>| CategoryNode {
        name: name.into(),
        count,
        children,
    };
    let tree = CategoryTree {
        categories: vec![
            node(
                "Hardware",
                5,
                vec![
                    node("Hinges", 3, vec![node("Euro", 1, vec![])]),
                    node("Pulls", 2, vec![]),
                ],
            ),
            node("Misc", 1, vec![]),
        ],
    };
    let row = |path: &str, name: &str, depth: usize, count: u64| CategoryRow {
        path: path.into(),
        name: name.into(),
        depth,
        count,
    };
    assert_eq!(
        category_rows(&tree),
        vec![
            row("Hardware", "Hardware", 0, 5),
            row("Hardware/Hinges", "Hinges", 1, 3),
            row("Hardware/Hinges/Euro", "Euro", 2, 1),
            row("Hardware/Pulls", "Pulls", 1, 2),
            row("Misc", "Misc", 0, 1),
        ]
    );
    assert!(category_rows(&CategoryTree { categories: vec![] }).is_empty());
}

#[test]
fn the_library_folder_follows_the_platform() {
    let p = PathBuf::from;
    assert_eq!(
        library_root(false, Some("/c"), Some("/h"), None),
        Some(p("/c/drydock/library"))
    );
    assert_eq!(
        library_root(false, None, Some("/h"), None),
        Some(p("/h/.cache/drydock/library"))
    );
    // Empty or relative XDG values are ignored.
    assert_eq!(
        library_root(false, Some(""), Some("/h"), None),
        Some(p("/h/.cache/drydock/library"))
    );
    assert_eq!(
        library_root(false, Some("rel"), Some("/h"), None),
        Some(p("/h/.cache/drydock/library"))
    );
    assert_eq!(library_root(false, None, None, Some("C:\\x")), None);
    assert_eq!(library_root(false, None, Some(""), None), None);
    assert_eq!(
        library_root(
            true,
            Some("/c"),
            Some("/h"),
            Some("C:\\Users\\a\\AppData\\Local")
        ),
        Some(
            p("C:\\Users\\a\\AppData\\Local")
                .join("Drydock")
                .join("library")
        )
    );
    assert_eq!(library_root(true, Some("/c"), Some("/h"), None), None);
    assert_eq!(library_root(true, None, None, Some("")), None);
}

// -- the source calls the panel uses ---------------------------------------------------------

#[test]
fn source_search_takes_a_category_and_reports_offline() {
    let w = world();
    let all = w.source.search("", Kind::Component, "").unwrap();
    assert!(all.entries.len() > 1);
    assert!(!all.offline && !all.truncated);
    let hinges = w
        .source
        .search("", Kind::Component, "Hardware/Hinges")
        .unwrap();
    assert_eq!(hinges.entries.len(), 1);
    assert_eq!(hinges.entries[0].item, HINGE);
    // `entries` is the same call without a category.
    assert_eq!(w.source.entries("", Kind::Component).unwrap(), all.entries);
    w.clock.advance(100_000);
    w.server.set_offline(true);
    let again = w.source.search("", Kind::Component, "").unwrap();
    assert_eq!(again.entries, all.entries);
    assert!(again.offline);
}

#[test]
fn source_category_tree_reports_offline() {
    let w = world();
    let (tree, offline) = w.source.category_tree(Kind::Component).unwrap();
    assert!(!offline);
    assert_eq!(category_rows(&tree)[0].path, "Hardware");
    w.clock.advance(100_000);
    w.server.set_offline(true);
    let (tree, offline) = w.source.category_tree(Kind::Component).unwrap();
    assert!(offline);
    assert!(!tree.categories.is_empty());
    let fresh = w.fresh_source();
    let err = fresh.category_tree(Kind::Component).unwrap_err();
    assert!(err.starts_with("Library: "));
}

// -- searching ------------------------------------------------------------------------------

#[test]
fn a_new_panel_sends_nothing() {
    let w = world();
    w.server.clear_requests();
    let panel = panel_for(&w);
    assert!(!panel.open);
    assert!(!panel.busy());
    assert!(panel.listing().is_none());
    assert!(panel.error().is_none());
    assert!(w.server.urls().is_empty());
}

#[test]
fn a_search_runs_in_the_background_and_lists_components() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    panel.search(&ctx);
    assert!(
        panel.busy(),
        "search returns at once and the work is pending"
    );
    assert!(panel.listing().is_none());
    settle(&mut panel);
    let found = titles(&panel);
    assert!(found.contains(&HINGE_TITLE.to_string()));
    assert!(!found.contains(&"White oak".to_string()), "components only");
    let listing = panel.listing().unwrap();
    assert!(!listing.offline);
    assert!(panel.error().is_none());
    // The category tree of the kind: Hardware > Hinges first, then Misc.
    let rows = &listing.categories;
    assert_eq!(rows[0].path, "Hardware");
    assert_eq!(rows[1].path, "Hardware/Hinges");
    assert_eq!(
        (rows[1].name.as_str(), rows[1].depth, rows[1].count),
        ("Hinges", 1, 1)
    );
    assert!(rows.iter().any(|r| r.path == "Misc" && r.depth == 0));
}

#[test]
fn the_search_text_goes_to_the_library_trimmed() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    panel.query = "  hinge ".into();
    search_all(&mut panel, &ctx);
    assert_eq!(titles(&panel), vec![HINGE_TITLE.to_string()]);
    let urls = w.server.urls();
    assert!(urls.iter().any(|u| u.contains("q=hinge")));
    assert!(
        !urls
            .iter()
            .any(|u| u.contains("q=%20") || u.contains("q=+"))
    );
}

#[test]
fn choosing_a_category_narrows_the_search_and_a_tab_clears_it() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    search_all(&mut panel, &ctx);
    assert!(titles(&panel).len() > 1);

    panel.set_category(&ctx, "Hardware/Hinges");
    settle(&mut panel);
    assert_eq!(panel.category, "Hardware/Hinges");
    assert_eq!(titles(&panel), vec![HINGE_TITLE.to_string()]);

    panel.query = "oak".into();
    panel.set_tab(&ctx, LibraryTab::Materials);
    settle(&mut panel);
    assert_eq!(panel.tab, LibraryTab::Materials);
    assert_eq!(panel.category, "", "a tab starts at all categories");
    assert_eq!(panel.query, "oak", "and keeps the text");
    assert_eq!(titles(&panel), vec!["White oak".to_string()]);
}

#[test]
fn every_page_of_results_is_listed_and_selection_is_cleared() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    panel.set_tab(&ctx, LibraryTab::Stock);
    settle(&mut panel);
    // The fake serves 2 items a page; the stock items need several pages.
    assert!(titles(&panel).len() >= 5);
    panel.selected = Some(1);
    panel.search(&ctx);
    assert_eq!(panel.selected, None);
    settle(&mut panel);
}

#[test]
fn a_newer_search_supersedes_an_older_one() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    panel.search(&ctx);
    panel.set_tab(&ctx, LibraryTab::Materials);
    settle(&mut panel);
    let found = titles(&panel);
    assert!(found.contains(&"White oak".to_string()));
    assert!(!found.contains(&HINGE_TITLE.to_string()));
}

#[test]
fn without_a_source_the_panel_says_so() {
    let ctx = egui::Context::default();
    let mut panel = LibraryPanel::new(None);
    panel.search(&ctx);
    assert!(!panel.busy());
    assert_eq!(panel.error(), Some("The library is not available"));
    assert!(panel.listing().is_none());
}

// -- offline --------------------------------------------------------------------------------

#[test]
fn offline_with_nothing_cached_is_an_error_and_no_listing() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    w.server.set_offline(true);
    search_all(&mut panel, &ctx);
    assert!(panel.listing().is_none());
    assert!(panel.error().unwrap().starts_with("Library: "));
    assert!(!panel.busy());
}

#[test]
fn offline_after_a_visit_lists_the_cached_results_with_a_notice() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    search_all(&mut panel, &ctx);
    let online = titles(&panel);
    assert!(!panel.listing().unwrap().offline);

    // Long after the cache's freshness limit, and the server gone.
    w.clock.advance(100_000);
    w.server.set_offline(true);
    search_all(&mut panel, &ctx);
    assert_eq!(titles(&panel), online);
    let listing = panel.listing().unwrap();
    assert!(listing.offline);
    assert!(!listing.categories.is_empty(), "the cached tree too");
    assert!(panel.error().is_none());
}

// -- fetching -------------------------------------------------------------------------------

#[test]
fn a_component_is_fetched_off_the_ui_thread_and_inserted_with_its_source() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    search_all(&mut panel, &ctx);
    let index = index_of(&panel, HINGE_TITLE);
    panel.fetch(&ctx, index, false);
    assert!(panel.busy());
    let mut got = settle(&mut panel);
    assert_eq!(got.len(), 1);
    let fetched = got.remove(0);
    match &fetched {
        Fetched::Component { name, from, .. } => {
            assert_eq!(name, HINGE_TITLE);
            assert_eq!(*from, Source::new("official", HINGE, "2"));
        }
        other => panic!("expected a component, got {other:?}"),
    }
    let mut editor = Editor::new();
    let mut model = Model::new();
    let message = apply_fetched(&mut editor, &mut model, fetched).unwrap();
    assert_eq!(message, format!("Inserted {HINGE_TITLE}"));
    let (id, info) = model.definitions().next().expect("a definition");
    assert_eq!(info.name, HINGE_TITLE);
    assert_eq!(
        model.source(SourceTarget::Definition(id)),
        Some(&Source::new("official", HINGE, "2"))
    );
    assert_eq!(editor.placing(), Some(id), "placed like any component");
}

#[test]
fn a_material_is_added_or_applied() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    panel.set_tab(&ctx, LibraryTab::Materials);
    settle(&mut panel);
    let index = index_of(&panel, "White oak");

    panel.fetch(&ctx, index, false);
    let mut got = settle(&mut panel);
    let mut editor = Editor::new();
    let mut model = Model::new();
    let message = apply_fetched(&mut editor, &mut model, got.remove(0)).unwrap();
    assert_eq!(message, "Added White oak");
    assert_eq!(model.materials().count(), 1);

    panel.fetch(&ctx, index, true);
    let mut got = settle(&mut panel);
    assert!(matches!(&got[0], Fetched::Material { apply: true, .. }));
    let message = apply_fetched(&mut editor, &mut model, got.remove(0)).unwrap();
    assert_eq!(message, "Applied White oak");
    assert_eq!(model.materials().count(), 1, "the same item is reused");
}

#[test]
fn stock_is_added_to_the_model() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    panel.set_tab(&ctx, LibraryTab::Stock);
    settle(&mut panel);
    let index = index_of(&panel, "3/4 plywood");
    let version = panel.listing().unwrap().entries[index].version;
    panel.fetch(&ctx, index, true);
    let mut got = settle(&mut panel);
    let Fetched::Stock { item, .. } = &got[0] else {
        panic!("expected stock");
    };
    assert_eq!(
        item.source,
        Some(Source::new("official", PLY, &version.to_string()))
    );
    let mut editor = Editor::new();
    let mut model = Model::new();
    let message = apply_fetched(&mut editor, &mut model, got.remove(0)).unwrap();
    assert_eq!(message, "Added 3/4 plywood to the model's stock");
    assert_eq!(model.stock_items().count(), 1);
}

#[test]
fn a_bad_item_is_an_error_and_the_listing_stays() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    panel.set_tab(&ctx, LibraryTab::Materials);
    settle(&mut panel);
    let before = titles(&panel);
    let index = index_of(&panel, "Bad color");
    panel.fetch(&ctx, index, true);
    assert!(settle(&mut panel).is_empty());
    assert!(panel.error().unwrap().contains("Bad color"));
    assert_eq!(titles(&panel), before);
}

#[test]
fn fetch_ignores_a_bad_index_and_a_second_fetch_while_one_runs() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    search_all(&mut panel, &ctx);
    panel.fetch(&ctx, 9999, false);
    assert!(!panel.busy());
    let index = index_of(&panel, HINGE_TITLE);
    panel.fetch(&ctx, index, false);
    panel.fetch(&ctx, index, false);
    assert_eq!(settle(&mut panel).len(), 1);
}

#[test]
fn apply_fetched_reports_the_editors_refusal() {
    let mut editor = Editor::new();
    let mut model = Model::new();
    let item = drydock_kernel::stock_items::StockItem::board("No source", 0.02, 0.09);
    let err = apply_fetched(
        &mut editor,
        &mut model,
        Fetched::Stock {
            item,
            material: drydock::library_source::DefaultMaterial::None,
        },
    )
    .unwrap_err();
    assert!(!err.contains('\n') && !err.is_empty());
    assert_eq!(model.stock_items().count(), 0);
}

// -- the window -----------------------------------------------------------------------------

struct State {
    panel: LibraryPanel,
    got: Vec<Fetched>,
}

fn harness(panel: LibraryPanel) -> Harness<'static, State> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 700.0))
        .build_ui_state(
            |ui, s: &mut State| {
                let got = s.panel.poll();
                s.got.extend(got);
                library_ui(ui, &mut s.panel);
            },
            State { panel, got: vec![] },
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run_ok();
    h
}

/// Frames until the panel is idle (a spinner keeps asking for repaints, so `step`, not `run`).
/// This file uses `run_ok`, not `run`: thumbnail workers are not part of `busy()` and may still
/// ask for repaints on a loaded machine, which makes `run` panic.
fn pump(h: &mut Harness<'static, State>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    h.step();
    while h.state().panel.busy() {
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
    h.run_ok();
}

/// A harness on a panel that has already searched.
fn loaded(w: &World, tab: LibraryTab) -> Harness<'static, State> {
    let ctx = egui::Context::default();
    let mut panel = panel_for(w);
    panel.set_tab(&ctx, tab);
    settle(&mut panel);
    harness(panel)
}

#[test]
fn the_window_shows_tabs_search_categories_and_rows() {
    let w = world();
    let h = loaded(&w, LibraryTab::Components);
    for label in ["Components", "Materials", "Stock", "Search", "All"] {
        h.get_by_label(label);
    }
    h.get_by_role_and_label(Role::TextInput, "Search:");
    h.get_by_label("Hardware (1)");
    h.get_by_label("Hinges (1)");
    h.get_by_label(HINGE_TITLE);
    // Nothing is selected yet: the action is there but disabled.
    assert!(h.get_by_label("Insert").accesskit_node().is_disabled());
}

#[test]
fn searching_by_typing_and_enter_filters_the_rows() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    h.get_by_label("Hollow");
    h.get_by_role_and_label(Role::TextInput, "Search:")
        .type_text("hinge");
    h.run_ok();
    h.key_press(egui::Key::Enter);
    pump(&mut h);
    h.get_by_label(HINGE_TITLE);
    assert!(h.query_by_label("Hollow").is_none());
}

#[test]
fn a_category_row_narrows_the_rows() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    h.get_by_label("Hinges (1)").click();
    pump(&mut h);
    assert_eq!(h.state().panel.category, "Hardware/Hinges");
    h.get_by_label(HINGE_TITLE);
    assert!(h.query_by_label("Hollow").is_none());
    h.get_by_label("All").click();
    pump(&mut h);
    assert_eq!(h.state().panel.category, "");
    h.get_by_label("Hollow");
}

#[test]
fn a_tab_click_switches_the_kind_and_its_actions() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    h.get_by_label("Materials").click();
    pump(&mut h);
    h.get_by_label("White oak");
    assert!(h.query_by_label(HINGE_TITLE).is_none());
    h.get_by_label("Apply");
    h.get_by_label("Add to Model");
    assert!(h.query_by_label("Insert").is_none());

    h.get_by_label("Stock").click();
    pump(&mut h);
    h.get_by_label("3/4 plywood");
    h.get_by_label("Add to Model");
    assert!(h.query_by_label("Apply").is_none());
    assert!(h.query_by_label("Insert").is_none());
}

#[test]
fn selecting_a_row_enables_insert_and_it_hands_back_the_item() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    h.get_by_label(HINGE_TITLE).click();
    h.run_ok();
    assert!(h.state().panel.selected.is_some());
    assert!(!h.get_by_label("Insert").accesskit_node().is_disabled());
    h.get_by_label("Insert").click();
    pump(&mut h);
    assert_eq!(h.state().got.len(), 1);
    assert!(matches!(h.state().got[0], Fetched::Component { .. }));
}

#[test]
fn the_status_and_the_error_are_shown() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    h.state_mut().panel.status = Some("Inserted Euro hinge 35 mm".into());
    h.run_ok();
    h.get_by_label("Inserted Euro hinge 35 mm");

    let mut h = loaded(&w, LibraryTab::Materials);
    h.get_by_label("Bad color").click();
    h.run_ok();
    h.get_by_label("Apply").click();
    pump(&mut h);
    let error = h.state().panel.error().expect("an error").to_string();
    h.get_by_label(error.as_str());
}

#[test]
fn offline_the_window_shows_a_notice_and_the_cached_rows() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    search_all(&mut panel, &ctx);
    w.clock.advance(100_000);
    w.server.set_offline(true);
    search_all(&mut panel, &ctx);
    let h = harness(panel);
    h.get_by_label_contains("Offline");
    h.get_by_label(HINGE_TITLE);
}

#[test]
fn with_an_empty_cache_and_no_network_the_window_shows_a_message() {
    let w = world();
    w.server.set_offline(true);
    let ctx = egui::Context::default();
    let mut panel = panel_for(&w);
    search_all(&mut panel, &ctx);
    let h = harness(panel);
    h.get_by_label_contains("Library: ");
    h.get_by_label_contains("stored on this computer");
    assert!(h.query_by_label(HINGE_TITLE).is_none());
}

#[test]
fn an_empty_result_says_so() {
    let w = world();
    let mut h = loaded(&w, LibraryTab::Components);
    h.state_mut().panel.query = "zzzzzz".into();
    h.get_by_label("Search").click();
    pump(&mut h);
    h.get_by_label("No items found");
}

#[test]
fn the_tools_menu_opens_the_library() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    let state = MenuState::default();
    let mut h = Harness::builder()
        .with_size(egui::vec2(800.0, 1200.0))
        .build_ui(move |ui| {
            if let Some(action) = menu_bar(ui, &state) {
                sink.borrow_mut().push(action);
            }
        });
    h.run_ok();
    h.get_by_label("Tools").click();
    h.run_ok();
    h.get_by_label("Library...").click();
    h.run_ok();
    assert_eq!(*seen.borrow(), vec![Action::Library]);
    assert_eq!(
        ViewState::new().apply(Action::Library, (800.0, 600.0)),
        Effect::Library
    );
}
