// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The macOS application menu (`docs/specs/m15-mac-app-menu.md`). The native menu is checked
//! by the macOS CI job; here: which items, text, keys and actions, and what the in-window
//! menus drop once the native menu is installed. The OS is a parameter, so this runs on Linux.

use drydock::app_menu::{
    AppMenuItem, Entry, action, entries, installed, label, set_installed, shortcut, show_in_window,
};
use drydock::chrome::{MenuState, menu_bar};
use drydock::input::Action;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const ALL: [AppMenuItem; 4] = [
    AppMenuItem::About,
    AppMenuItem::Settings,
    AppMenuItem::Hide,
    AppMenuItem::Quit,
];

#[test]
fn rows_without_settings() {
    assert_eq!(
        entries(false),
        vec![
            Entry::Item(AppMenuItem::About),
            Entry::Separator,
            Entry::Item(AppMenuItem::Hide),
            Entry::Separator,
            Entry::Item(AppMenuItem::Quit),
        ]
    );
}

#[test]
fn rows_with_settings() {
    assert_eq!(
        entries(true),
        vec![
            Entry::Item(AppMenuItem::About),
            Entry::Separator,
            Entry::Item(AppMenuItem::Settings),
            Entry::Separator,
            Entry::Item(AppMenuItem::Hide),
            Entry::Separator,
            Entry::Item(AppMenuItem::Quit),
        ]
    );
}

#[test]
fn labels() {
    assert_eq!(label(AppMenuItem::About), "About Drydock");
    assert_eq!(label(AppMenuItem::Settings), "Settings\u{2026}");
    assert_eq!(label(AppMenuItem::Hide), "Hide Drydock");
    assert_eq!(label(AppMenuItem::Quit), "Quit Drydock");
}

#[test]
fn labels_name_only_drydock() {
    for item in ALL {
        let text = label(item).to_lowercase();
        for banned in ["sketchup", "trimble", "modeler", "last software"] {
            assert!(!text.contains(banned), "{text}");
        }
    }
}

#[test]
fn shortcuts_are_written_the_linux_way() {
    assert_eq!(shortcut(AppMenuItem::About), "");
    assert_eq!(shortcut(AppMenuItem::Settings), "Ctrl+,");
    assert_eq!(shortcut(AppMenuItem::Hide), "Ctrl+H");
    assert_eq!(shortcut(AppMenuItem::Quit), "Ctrl+Q");
}

#[test]
fn each_item_does_what_the_in_window_item_does() {
    assert_eq!(action(AppMenuItem::About), Some(Action::About));
    assert_eq!(action(AppMenuItem::Settings), Some(Action::CheckForUpdates));
    assert_eq!(action(AppMenuItem::Quit), Some(Action::Exit));
}

#[test]
fn hide_is_left_to_the_os() {
    assert_eq!(action(AppMenuItem::Hide), None);
}

#[test]
fn the_in_window_menu_drops_about_and_quit_only_once_the_native_menu_is_installed() {
    for item in ALL {
        let moved = matches!(item, AppMenuItem::About | AppMenuItem::Quit);
        assert!(show_in_window(false, item), "{item:?}");
        assert_eq!(show_in_window(true, item), !moved, "{item:?}");
    }
}

#[test]
fn installed_defaults_to_false_per_context() {
    let ctx = eframe::egui::Context::default();
    assert!(!installed(&ctx));
    set_installed(&ctx, true);
    assert!(installed(&ctx));
    set_installed(&ctx, false);
    assert!(!installed(&ctx));
    assert!(!installed(&eframe::egui::Context::default()));
}

fn harness(native: bool) -> Harness<'static> {
    let mut h = Harness::new_ui(move |ui| {
        set_installed(ui.ctx(), native);
        let _ = menu_bar(ui, &MenuState::default());
    });
    h.run();
    h
}

fn open(h: &mut Harness<'_>, menu: &str) {
    h.get_by_label(menu).click();
    h.run();
}

#[test]
fn with_the_native_menu_exit_and_about_leave_the_window() {
    let mut h = harness(true);
    open(&mut h, "File");
    assert!(h.query_by_label("Exit").is_none());
    assert!(h.query_by_label("Save As...").is_some());
    open(&mut h, "Help");
    assert!(h.query_by_label("About Drydock...").is_none());
    assert!(h.query_by_label("User Guide").is_some());
}

#[test]
fn without_the_native_menu_exit_and_about_stay() {
    let mut h = harness(false);
    open(&mut h, "File");
    assert!(h.query_by_label("Exit").is_some());
    open(&mut h, "Help");
    assert!(h.query_by_label("About Drydock...").is_some());
}

#[test]
fn exit_still_sends_exit_where_it_is_shown() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = seen.clone();
    let mut h = Harness::new_ui(move |ui| {
        set_installed(ui.ctx(), false);
        if let Some(action) = menu_bar(ui, &MenuState::default()) {
            sink.borrow_mut().push(action);
        }
    });
    h.run();
    open(&mut h, "File");
    h.get_by_label("Exit").click();
    h.run();
    assert_eq!(*seen.borrow(), vec![Action::Exit]);
}
