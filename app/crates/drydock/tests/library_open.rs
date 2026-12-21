// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Opening the Library window on a section (`docs/specs/m15-library-open-api.md`): the action,
//! its effect, and what `LibraryPanel::show_on` does for each section.

mod library_common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::input::Action;
use drydock::library_panel::{LibraryPanel, LibraryTab, library_ui};
use drydock::look;
use drydock::viewstate::{Effect, ViewState};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use library_common::*;

fn settle(panel: &mut LibraryPanel) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let _ = panel.poll();
        if !panel.busy() {
            return;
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

/// The titles a fully loaded panel lists for `tab`: what `show_on` must end up showing.
fn expected(w: &World, tab: LibraryTab) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut p = LibraryPanel::new(Some(Arc::new(w.fresh_source())));
    p.set_tab(&ctx, tab);
    settle(&mut p);
    titles(&p)
}

fn closed(w: &World) -> LibraryPanel {
    LibraryPanel::new(Some(Arc::new(w.fresh_source())))
}

#[test]
fn the_action_has_its_own_effect_for_each_section() {
    for tab in LibraryTab::ALL {
        assert_eq!(
            ViewState::new().apply(Action::LibraryAt(tab), (800.0, 600.0)),
            Effect::LibraryAt(tab)
        );
    }
    // The plain action is unchanged: it keeps the last or default section.
    assert_eq!(
        ViewState::new().apply(Action::Library, (800.0, 600.0)),
        Effect::Library
    );
    assert_ne!(Action::LibraryAt(LibraryTab::Stock), Action::Library);
}

#[test]
fn a_closed_panel_opens_on_each_section() {
    let w = world();
    let ctx = egui::Context::default();
    for tab in LibraryTab::ALL {
        let mut panel = closed(&w);
        assert!(!panel.open);
        panel.show_on(&ctx, Some(tab));
        assert!(panel.open, "{tab:?}");
        assert_eq!(panel.tab, tab);
        settle(&mut panel);
        assert_eq!(
            titles(&panel),
            expected(&w, tab),
            "{tab:?} lists its own items"
        );
    }
}

#[test]
fn an_open_panel_switches_section_and_clears_the_selection() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = closed(&w);
    panel.show_on(&ctx, Some(LibraryTab::Components));
    settle(&mut panel);
    panel.select(&ctx, Some(0));
    assert_eq!(panel.selected, Some(0));
    panel.show_on(&ctx, Some(LibraryTab::Materials));
    assert!(panel.open);
    assert_eq!(panel.tab, LibraryTab::Materials);
    assert_eq!(panel.selected, None);
    settle(&mut panel);
    assert_eq!(titles(&panel), expected(&w, LibraryTab::Materials));
}

#[test]
fn the_same_section_again_keeps_the_search_and_the_selection() {
    let w = world();
    let ctx = egui::Context::default();
    let mut panel = closed(&w);
    panel.show_on(&ctx, Some(LibraryTab::Stock));
    settle(&mut panel);
    panel.select(&ctx, Some(1));
    panel.query = "typed".into();
    panel.open = false; // the user closed the window
    panel.show_on(&ctx, Some(LibraryTab::Stock));
    assert!(panel.open);
    assert_eq!(panel.tab, LibraryTab::Stock);
    assert_eq!(panel.selected, Some(1));
    assert_eq!(panel.query, "typed");
}

#[test]
fn no_section_keeps_the_last_one() {
    let w = world();
    let ctx = egui::Context::default();
    // Default on a fresh panel, and it searches.
    let mut panel = closed(&w);
    panel.show_on(&ctx, None);
    assert!(panel.open);
    assert_eq!(panel.tab, LibraryTab::default());
    settle(&mut panel);
    assert_eq!(titles(&panel), expected(&w, LibraryTab::default()));
    // The last section after the user moved to Stock and closed the window.
    panel.set_tab(&ctx, LibraryTab::Stock);
    settle(&mut panel);
    panel.open = false;
    panel.show_on(&ctx, None);
    assert!(panel.open);
    assert_eq!(panel.tab, LibraryTab::Stock);
    assert_eq!(titles(&panel), expected(&w, LibraryTab::Stock));
}

#[test]
fn the_window_shows_the_chosen_section() {
    let w = world();
    let mut panel = closed(&w);
    let ctx = egui::Context::default();
    panel.show_on(&ctx, Some(LibraryTab::Stock));
    settle(&mut panel);
    let first = titles(&panel).into_iter().next().expect("a stock item");
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 700.0))
        .build_ui_state(|ui, p: &mut LibraryPanel| library_ui(ui, p), panel);
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    assert!(h.get_all_by_label(&first).next().is_some());
    assert_eq!(h.state().tab, LibraryTab::Stock);
}
