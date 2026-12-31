// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Adding several library items, or a whole category, at once (`docs/specs/m14-library-multi-add.md`):
//! the choosing rules, the batch job against the fake library server, `apply_batch` (one undo
//! step, nothing placed, existing items skipped, failures listed) and the window.

mod library_common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::editor::Editor;
use drydock::input::EditKey;
use drydock::library_panel::{
    BatchReport, BatchResult, Fetched, LibraryPanel, LibraryTab, apply_batch, apply_fetched,
    batch_summary, library_ui,
};
use drydock::look;
use drydock_kernel::model::*;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use library_common::*;

const HINGE_TITLE: &str = "Euro hinge 35 mm";
const ODD_TITLE: &str = "A/B: c?";

fn panel_for(w: &World) -> LibraryPanel {
    LibraryPanel::new(Some(Arc::new(w.fresh_source())))
}

/// `poll` until nothing is busy (at most 10 s); the single fetches that arrived.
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

fn index_of(panel: &LibraryPanel, title: &str) -> usize {
    panel
        .listing()
        .expect("a listing")
        .entries
        .iter()
        .position(|e| e.title == title)
        .unwrap_or_else(|| panic!("{title} not listed"))
}

fn count(panel: &LibraryPanel) -> usize {
    panel.listing().expect("a listing").entries.len()
}

/// A panel on `tab`, searched.
fn loaded_panel(w: &World, ctx: &egui::Context, tab: LibraryTab) -> LibraryPanel {
    let mut panel = panel_for(w);
    panel.set_tab(ctx, tab);
    settle(&mut panel);
    panel
}

fn choose(panel: &mut LibraryPanel, ctx: &egui::Context, titles: &[&str]) {
    panel.select_none(ctx);
    for (n, title) in titles.iter().enumerate() {
        let index = index_of(panel, title);
        let mods = if n == 0 {
            egui::Modifiers::NONE
        } else {
            egui::Modifiers::CTRL
        };
        panel.click(ctx, index, mods);
    }
}

/// Run the batch to its end and take its result.
fn run_batch(panel: &mut LibraryPanel, ctx: &egui::Context) -> BatchResult {
    assert!(panel.add_chosen(ctx), "the batch did not start");
    assert!(panel.busy());
    assert!(
        settle(panel).is_empty(),
        "a batch hands back no single fetches"
    );
    panel.take_batch().expect("the finished batch")
}

fn titles_of(items: &[Fetched]) -> Vec<String> {
    items
        .iter()
        .map(|f| match f {
            Fetched::Component { name, .. } => name.clone(),
            Fetched::Material { material, .. } => material.material.name.clone(),
            Fetched::Stock { item, .. } => item.name.clone(),
        })
        .collect()
}

// -- choosing -------------------------------------------------------------------------------

#[test]
fn plain_ctrl_and_shift_clicks_choose_items() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    assert!(count(&panel) >= 4);
    assert!(panel.chosen().is_empty());

    panel.click(&ctx, 1, egui::Modifiers::NONE);
    assert_eq!(panel.chosen(), vec![1]);
    assert_eq!(panel.selected, Some(1));
    panel.click(&ctx, 3, egui::Modifiers::CTRL);
    assert_eq!(panel.chosen(), vec![1, 3]);
    assert_eq!(panel.selected, Some(3));
    panel.click(&ctx, 0, egui::Modifiers::CTRL);
    assert_eq!(
        panel.chosen(),
        vec![0, 1, 3],
        "ascending, whatever the click order"
    );
    panel.click(&ctx, 1, egui::Modifiers::CTRL);
    assert_eq!(
        panel.chosen(),
        vec![0, 3],
        "Ctrl-click on a chosen item takes it out"
    );

    // A plain click starts over.
    panel.click(&ctx, 2, egui::Modifiers::NONE);
    assert_eq!(panel.chosen(), vec![2]);
    // Shift-click chooses the range from the last plain/Ctrl click, either direction.
    panel.click(&ctx, 0, egui::Modifiers::SHIFT);
    assert_eq!(panel.chosen(), vec![0, 1, 2]);
    panel.click(&ctx, 3, egui::Modifiers::SHIFT);
    assert_eq!(
        panel.chosen(),
        vec![2, 3],
        "the range replaces the old choice"
    );

    // A bad index changes nothing.
    panel.click(&ctx, 9999, egui::Modifiers::CTRL);
    assert_eq!(panel.chosen(), vec![2, 3]);
}

#[test]
fn shift_click_without_an_anchor_is_a_plain_click() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    panel.click(&ctx, 2, egui::Modifiers::SHIFT);
    assert_eq!(panel.chosen(), vec![2]);
}

#[test]
fn a_new_search_tab_or_category_clears_the_choice() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    panel.select_all(&ctx);
    assert!(!panel.chosen().is_empty());
    panel.search(&ctx);
    assert!(panel.chosen().is_empty(), "search");
    settle(&mut panel);
    panel.select_all(&ctx);
    panel.set_category(&ctx, "Misc");
    assert!(panel.chosen().is_empty(), "category");
    settle(&mut panel);
    panel.select_all(&ctx);
    panel.set_tab(&ctx, LibraryTab::Materials);
    assert!(panel.chosen().is_empty(), "tab");
    assert_eq!(panel.selected, None);
}

#[test]
fn select_all_takes_the_whole_category_and_select_none_clears() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    let everything = count(&panel);
    panel.set_category(&ctx, "Misc");
    settle(&mut panel);
    let in_misc = count(&panel);
    assert!(
        in_misc >= 3 && in_misc < everything,
        "{in_misc} of {everything}"
    );
    panel.select_all(&ctx);
    assert_eq!(panel.chosen(), (0..in_misc).collect::<Vec<_>>());
    panel.select_none(&ctx);
    assert!(panel.chosen().is_empty());
    assert_eq!(panel.selected, None);
}

#[test]
fn select_all_takes_only_the_current_search_results() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    panel.query = "hinge".into();
    panel.search(&ctx);
    settle(&mut panel);
    let found = count(&panel);
    assert!(found >= 1);
    panel.select_all(&ctx);
    assert_eq!(panel.chosen().len(), found);
}

// -- the batch job --------------------------------------------------------------------------

#[test]
fn add_chosen_needs_a_choice_and_an_idle_panel() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    assert!(!panel.add_chosen(&ctx), "nothing chosen");
    assert_eq!(panel.batch_progress(), None);
    choose(&mut panel, &ctx, &[HINGE_TITLE, ODD_TITLE]);
    assert!(panel.add_chosen(&ctx));
    assert!(!panel.add_chosen(&ctx), "one batch at a time");
    let (done, total) = panel.batch_progress().expect("progress while it runs");
    assert!(done <= total);
    assert_eq!(total, 2);
    settle(&mut panel);
    assert!(panel.take_batch().is_some());
    assert!(panel.take_batch().is_none(), "taken once");
    assert_eq!(panel.batch_progress(), None);
    assert!(!panel.busy());

    let mut none = LibraryPanel::new(None);
    none.click(&ctx, 0, egui::Modifiers::NONE);
    assert!(!none.add_chosen(&ctx), "no source");
}

#[test]
fn components_are_added_as_definitions_without_placing_in_one_undo_step() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    choose(&mut panel, &ctx, &[HINGE_TITLE, ODD_TITLE]);
    let result = run_batch(&mut panel, &ctx);
    assert!(result.failed.is_empty() && !result.cancelled);
    let mut names = titles_of(&result.items);
    names.sort();
    assert_eq!(names, vec![ODD_TITLE, HINGE_TITLE]);

    let mut editor = Editor::new();
    let mut model = Model::new();
    let before = model.definitions().count();
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!(
        report,
        BatchReport {
            added: 2,
            skipped: 0,
            failed: vec![],
            without_material: vec![],
            cancelled: false
        }
    );
    assert_eq!(batch_summary(&report), "Added 2 items");
    assert_eq!(model.definitions().count(), before + 2);
    assert_eq!(
        editor.placing(),
        None,
        "adding several never starts placing"
    );
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Add from Library"));
    let sources = model.sources().count();
    assert!(sources >= 2, "each definition keeps its library source");

    assert!(editor.key(EditKey::Undo, &mut model));
    assert_eq!(
        model.definitions().count(),
        before,
        "one undo takes them all out"
    );
    assert_eq!(model.sources().count(), 0);
    assert!(editor.key(EditKey::Redo, &mut model));
    assert_eq!(model.definitions().count(), before + 2);
    assert_eq!(model.sources().count(), sources);
}

#[test]
fn the_single_insert_still_places() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    panel.fetch(&ctx, index_of(&panel, HINGE_TITLE), false);
    let mut got = settle(&mut panel);
    let mut editor = Editor::new();
    let mut model = Model::new();
    apply_fetched(&mut editor, &mut model, got.remove(0)).unwrap();
    assert!(editor.placing().is_some());
}

#[test]
fn add_component_sourced_reuses_by_source_and_never_places() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    panel.fetch(&ctx, index_of(&panel, HINGE_TITLE), false);
    let got = settle(&mut panel);
    let Fetched::Component {
        model: src,
        name,
        from,
    } = &got[0]
    else {
        panic!("a component");
    };
    let mut editor = Editor::new();
    let mut model = Model::new();
    let (id, new) = editor
        .add_component_sourced(&mut model, src, name, from.clone())
        .unwrap();
    assert!(new);
    assert_eq!(editor.placing(), None);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    let (again, new) = editor
        .add_component_sourced(&mut model, src, name, from.clone())
        .unwrap();
    assert_eq!(again, id);
    assert!(!new);
    assert_eq!(
        editor.undo_stack().undo_count(),
        1,
        "a reused definition adds no step"
    );
    assert_eq!(editor.placing(), None);
}

#[test]
fn items_already_in_the_model_are_skipped_not_duplicated() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    // The hinge goes in first, the way Insert does.
    panel.fetch(&ctx, index_of(&panel, HINGE_TITLE), false);
    let mut got = settle(&mut panel);
    let mut editor = Editor::new();
    let mut model = Model::new();
    apply_fetched(&mut editor, &mut model, got.remove(0)).unwrap();
    let steps = editor.undo_stack().undo_count();
    let definitions = model.definitions().count();

    choose(&mut panel, &ctx, &[HINGE_TITLE, ODD_TITLE]);
    let result = run_batch(&mut panel, &ctx);
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!((report.added, report.skipped), (1, 1));
    assert_eq!(
        batch_summary(&report),
        "Added 1 item, 1 already in the model"
    );
    assert_eq!(model.definitions().count(), definitions + 1);
    assert_eq!(editor.undo_stack().undo_count(), steps + 1);

    // The same batch again adds nothing and records nothing.
    let result = run_batch(&mut panel, &ctx);
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!((report.added, report.skipped), (0, 2));
    assert_eq!(
        batch_summary(&report),
        "Added nothing, 2 already in the model"
    );
    assert_eq!(model.definitions().count(), definitions + 1);
    assert_eq!(editor.undo_stack().undo_count(), steps + 1);
}

#[test]
fn a_repeated_item_in_one_batch_goes_in_once() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    choose(&mut panel, &ctx, &[HINGE_TITLE]);
    let mut result = run_batch(&mut panel, &ctx);
    let again = result.items[0].clone();
    result.items.push(again);
    let mut editor = Editor::new();
    let mut model = Model::new();
    let before = model.definitions().count();
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!((report.added, report.skipped), (1, 1));
    assert_eq!(model.definitions().count(), before + 1);
}

#[test]
fn items_that_fail_are_listed_and_the_rest_still_go_in() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    panel.set_category(&ctx, "Misc");
    settle(&mut panel);
    let total = count(&panel);
    panel.select_all(&ctx);
    let result = run_batch(&mut panel, &ctx);
    assert_eq!(result.items.len() + result.failed.len(), total);
    let failed: Vec<&str> = result.failed.iter().map(|(t, _)| t.as_str()).collect();
    assert!(failed.contains(&"Hollow"), "no model file: {failed:?}");
    assert!(
        failed.contains(&"From the future"),
        "needs a newer app: {failed:?}"
    );
    assert!(titles_of(&result.items).contains(&ODD_TITLE.to_string()));
    assert!(
        result
            .failed
            .iter()
            .all(|(_, why)| !why.is_empty() && !why.contains('\n'))
    );
    let fetched = result.items.len();
    let fetch_failures = result.failed.clone();

    let mut editor = Editor::new();
    let mut model = Model::new();
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!(report.added, fetched);
    assert_eq!(&report.failed[..fetch_failures.len()], &fetch_failures[..]);
    assert_eq!(model.definitions().count(), fetched);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    let summary = batch_summary(&report);
    assert!(
        summary.starts_with(&format!("Added {fetched} item")),
        "{summary}"
    );
    assert!(
        summary.contains("failed (") && summary.contains("Hollow"),
        "{summary}"
    );
}

#[test]
fn materials_are_added_not_painted_in_one_step() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Materials);
    choose(&mut panel, &ctx, &["White oak", "Red paint", "Bad color"]);
    let result = run_batch(&mut panel, &ctx);
    assert_eq!(result.items.len(), 2);
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].0, "Bad color");
    assert!(
        result
            .items
            .iter()
            .all(|f| matches!(f, Fetched::Material { apply: false, .. }))
    );

    let mut editor = Editor::new();
    let mut model = Model::new();
    let before = model.materials().count();
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!(
        (report.added, report.skipped, report.failed.len()),
        (2, 0, 1)
    );
    assert_eq!(model.materials().count(), before + 2);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert!(editor.key(EditKey::Undo, &mut model));
    assert_eq!(model.materials().count(), before);
}

#[test]
fn stock_items_are_added_in_one_step() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Stock);
    choose(&mut panel, &ctx, &["3/4 plywood", "1/2 MDF"]);
    let result = run_batch(&mut panel, &ctx);
    let mut editor = Editor::new();
    let mut model = Model::new();
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!((report.added, report.skipped), (2, 0));
    assert_eq!(model.stock_items().count(), 2);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert!(editor.key(EditKey::Undo, &mut model));
    assert_eq!(model.stock_items().count(), 0);
    assert!(editor.key(EditKey::Redo, &mut model));
    assert_eq!(model.stock_items().count(), 2);
}

#[test]
fn cancel_stops_the_batch_and_keeps_what_arrived() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    panel.cancel_batch(); // no batch: nothing happens
    assert!(!panel.busy());
    panel.select_all(&ctx);
    let total = panel.chosen().len();
    assert!(panel.add_chosen(&ctx));
    panel.cancel_batch();
    settle(&mut panel);
    let result = panel.take_batch().expect("a result even when cancelled");
    assert!(
        result.cancelled || result.items.len() + result.failed.len() == total,
        "cancelled, or it had already finished"
    );
    assert!(result.items.len() + result.failed.len() <= total);
    let mut editor = Editor::new();
    let mut model = Model::new();
    let report = apply_batch(&mut editor, &mut model, result.clone());
    assert_eq!(report.cancelled, result.cancelled);
    assert!(editor.undo_stack().undo_count() <= 1);
}

#[test]
fn an_empty_batch_changes_nothing() {
    let mut editor = Editor::new();
    let mut model = Model::new();
    let report = apply_batch(&mut editor, &mut model, BatchResult::default());
    assert_eq!(report, BatchReport::default());
    assert_eq!(editor.undo_stack().undo_count(), 0);
    assert_eq!(batch_summary(&report), "Added nothing");
}

#[test]
fn the_summary_lines() {
    let report = |added, skipped, failed: &[&str], cancelled| BatchReport {
        added,
        skipped,
        failed: failed
            .iter()
            .map(|t| (t.to_string(), "why".to_string()))
            .collect(),
        without_material: vec![],
        cancelled,
    };
    assert_eq!(batch_summary(&report(1, 0, &[], false)), "Added 1 item");
    assert_eq!(batch_summary(&report(7, 0, &[], false)), "Added 7 items");
    assert_eq!(batch_summary(&report(0, 0, &[], false)), "Added nothing");
    assert_eq!(
        batch_summary(&report(2, 1, &["Hollow"], false)),
        "Added 2 items, 1 already in the model, 1 failed (Hollow)"
    );
    assert_eq!(
        batch_summary(&report(0, 0, &["A", "B"], false)),
        "Added nothing, 2 failed (A, B)"
    );
    assert_eq!(
        batch_summary(&report(3, 0, &[], true)),
        "Added 3 items. Cancelled"
    );
}

// -- the window -----------------------------------------------------------------------------

struct State {
    panel: LibraryPanel,
    batches: Vec<BatchResult>,
}

fn harness(panel: LibraryPanel) -> Harness<'static, State> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 700.0))
        .build_ui_state(
            |ui, s: &mut State| {
                s.panel.poll();
                if let Some(batch) = s.panel.take_batch() {
                    s.batches.push(batch);
                }
                library_ui(ui, &mut s.panel);
            },
            State {
                panel,
                batches: vec![],
            },
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

/// Frames until the panel is idle (a spinner keeps asking for repaints, so `step`, not `run`).
fn pump(h: &mut Harness<'static, State>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    h.step();
    while h.state().panel.busy() {
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
    h.run();
}

#[test]
fn ctrl_click_chooses_and_the_window_offers_one_add_button() {
    let w = world();
    let ctx = egui::Context::default();
    let panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    let first = index_of(&panel, "Hollow");
    let mut h = harness(panel);
    h.state_mut()
        .panel
        .click(&ctx, first, egui::Modifiers::NONE);
    h.run();
    h.get_by_label(HINGE_TITLE)
        .click_modifiers(egui::Modifiers::CTRL);
    h.run();
    h.get_by_label(ODD_TITLE)
        .click_modifiers(egui::Modifiers::CTRL);
    h.run();
    assert_eq!(h.state().panel.chosen().len(), 3);
    h.get_by_label("3 selected");
    h.get_by_label("Add 3 to Model");
    assert!(
        h.query_by_label("Insert").is_none(),
        "one button for several items"
    );
}

#[test]
fn shift_click_chooses_a_range_in_the_window() {
    let w = world();
    let ctx = egui::Context::default();
    let panel = loaded_panel(&w, &ctx, LibraryTab::Components);
    let n = count(&panel);
    assert!(n >= 4);
    let last = n - 1;
    let last_title = panel.listing().unwrap().entries[last].title.clone();
    let mut h = harness(panel);
    h.state_mut().panel.click(&ctx, 0, egui::Modifiers::NONE);
    h.run();
    h.get_by_label(&last_title)
        .click_modifiers(egui::Modifiers::SHIFT);
    h.run();
    assert_eq!(h.state().panel.chosen(), (0..n).collect::<Vec<_>>());
    h.get_by_label(&format!("{n} selected"));
}

#[test]
fn select_all_and_select_none_buttons() {
    let w = world();
    let ctx = egui::Context::default();
    let panel = loaded_panel(&w, &ctx, LibraryTab::Stock);
    let n = count(&panel);
    let mut h = harness(panel);
    h.get_by_label("Select all").click();
    h.run();
    assert_eq!(h.state().panel.chosen().len(), n);
    h.get_by_label(&format!("Add {n} to Model"));
    h.get_by_label("Select none").click();
    h.run();
    assert!(h.state().panel.chosen().is_empty());
    assert!(h.query_by_label_contains("selected").is_none());
}

#[test]
fn the_add_button_runs_the_batch_and_shows_progress_until_done() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = loaded_panel(&w, &ctx, LibraryTab::Stock);
    choose(&mut panel, &ctx, &["3/4 plywood", "1/2 MDF"]);
    let mut h = harness(panel);
    h.get_by_label("Add 2 to Model").click();
    h.step();
    assert!(h.state().panel.busy() || !h.state().batches.is_empty());
    pump(&mut h);
    assert_eq!(h.state().batches.len(), 1);
    assert_eq!(h.state().batches[0].items.len(), 2);
    assert!(
        h.query_by_label_contains("Adding").is_none(),
        "the progress text goes when done"
    );
}
