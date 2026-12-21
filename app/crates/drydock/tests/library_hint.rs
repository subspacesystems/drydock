// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `docs/specs/m15-library-hint.md`: the hint's state, its marker
//! file, and the notice driven with egui_kittest.

use drydock::library_hint::{
    DISMISS_LABEL, HINT_TEXT, HintChoice, LibraryHint, OPEN_LABEL, hint_file, hint_ui,
};
use eframe::egui::{self, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::ffi::OsString;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-hint-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn unseen_shows_when_a_model_is_shown() {
    let dir = scratch("unseen");
    let hint = LibraryHint::load(Some(dir.join("library-hint-seen")));
    assert!(hint.visible(true));
    assert!(!hint.visible(false));
}

#[test]
fn mark_seen_hides_and_writes_the_marker() {
    let dir = scratch("mark");
    let file = dir.join("library-hint-seen");
    let mut hint = LibraryHint::load(Some(file.clone()));
    hint.mark_seen();
    assert!(!hint.visible(true));
    assert!(file.exists(), "marker written, folder created");
    // a later run reads it
    assert!(!LibraryHint::load(Some(file)).visible(true));
}

#[test]
fn marker_present_means_never_shown() {
    let dir = scratch("present");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("library-hint-seen");
    std::fs::write(&file, "").unwrap();
    assert!(!LibraryHint::load(Some(file)).visible(true));
}

#[test]
fn unknown_config_folder_hides_for_the_session() {
    let mut hint = LibraryHint::load(None);
    assert!(!hint.visible(true));
    hint.mark_seen(); // must not panic
    assert!(!hint.visible(true));
}

#[test]
fn failed_write_hides_for_the_session_without_error() {
    let dir = scratch("fail");
    std::fs::create_dir_all(&dir).unwrap();
    // the "folder" is a file, so creating the marker under it fails
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    let mut hint = LibraryHint::load(Some(blocker.join("library-hint-seen")));
    assert!(hint.visible(true));
    hint.mark_seen();
    assert!(!hint.visible(true));
}

#[test]
fn seen_state_never_shows_and_writes_nothing() {
    let mut hint = LibraryHint::seen_state();
    assert!(!hint.visible(true));
    hint.mark_seen(); // no file: must not panic
}

#[test]
fn hint_file_is_in_the_config_folder() {
    let var = |n: &str| (n == "DRYDOCK_CONFIG_DIR").then(|| OsString::from("/tmp/dd-cfg"));
    assert_eq!(
        hint_file(var),
        Some(PathBuf::from("/tmp/dd-cfg").join("library-hint-seen"))
    );
    assert_eq!(
        hint_file(|_| None),
        drydock::recent::config_dir(|_| None).map(|d| d.join("library-hint-seen"))
    );
}

struct State {
    choices: Vec<HintChoice>,
}

fn harness() -> Harness<'static, State> {
    let mut h = Harness::builder()
        .with_size(vec2(800.0, 500.0))
        .build_ui_state(
            |ui, state: &mut State| {
                let rect = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 500.0));
                if let Some(c) = hint_ui(ui.ctx(), rect) {
                    state.choices.push(c);
                }
            },
            State {
                choices: Vec::new(),
            },
        );
    h.run();
    h
}

#[test]
fn notice_shows_text_and_both_buttons() {
    let h = harness();
    h.get_by_label(HINT_TEXT);
    h.get_by_label(OPEN_LABEL);
    h.get_by_label(DISMISS_LABEL);
}

#[test]
fn open_library_button_yields_open() {
    let mut h = harness();
    h.get_by_label(OPEN_LABEL).click();
    h.run();
    assert_eq!(h.state().choices, vec![HintChoice::Open]);
}

#[test]
fn dismiss_button_yields_dismiss() {
    let mut h = harness();
    h.get_by_label(DISMISS_LABEL).click();
    h.run();
    assert_eq!(h.state().choices, vec![HintChoice::Dismiss]);
}

#[test]
fn notice_does_not_cover_the_viewport() {
    // non-modal: a click far from the notice still reaches the layer underneath
    let mut h = harness();
    h.run();
    assert!(h.state().choices.is_empty());
    h.event(egui::Event::PointerButton {
        pos: pos2(400.0, 450.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
    assert!(h.state().choices.is_empty());
}
