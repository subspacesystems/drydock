// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! File > Library... and the Library shortcut (`docs/specs/m15-library-menu.md`, #65).

use drydock::chrome::{MenuState, menu_bar};
use drydock::input::{Action, Modifiers, key};
use drydock::look::Os;
use drydock::shortcuts::{set_os, shortcut_modifiers, shortcut_text};
use eframe::egui::Modifiers as Egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::cell::RefCell;
use std::rc::Rc;

type Seen = Rc<RefCell<Vec<Action>>>;

fn menu_harness(os: Os, seen: &Seen) -> Harness<'static> {
    let seen = seen.clone();
    let state = MenuState::default();
    Harness::builder()
        .with_size(eframe::egui::vec2(800.0, 1200.0))
        .build_ui(move |ui| {
            set_os(ui.ctx(), os);
            if let Some(action) = menu_bar(ui, &state) {
                seen.borrow_mut().push(action);
            }
        })
}

fn open(h: &mut Harness<'_>, menu: &str) {
    h.run();
    h.get_by_label(menu).click();
    h.run();
}

#[test]
fn the_file_menu_has_library_with_its_shortcut() {
    for (os, shown) in [
        (Os::Linux, "Ctrl+Shift+L"),
        (Os::Windows, "Ctrl+Shift+L"),
        (Os::Mac, "⇧⌘L"),
    ] {
        let seen = Seen::default();
        let mut h = menu_harness(os, &seen);
        open(&mut h, "File");
        assert!(h.query_by_label("Library...").is_some(), "{os:?}: no item");
        assert!(h.query_by_label(shown).is_some(), "{os:?}: no {shown}");
        if os == Os::Mac {
            assert!(h.query_by_label("Ctrl+Shift+L").is_none());
        }
    }
}

#[test]
fn clicking_file_library_sends_the_library_action() {
    let seen = Seen::default();
    let mut h = menu_harness(Os::Linux, &seen);
    open(&mut h, "File");
    h.get_by_label("Library...").click();
    h.run();
    assert_eq!(*seen.borrow(), vec![Action::Library]);
}

#[test]
fn the_tools_menu_keeps_library_and_shows_the_shortcut_too() {
    for (os, shown) in [(Os::Linux, "Ctrl+Shift+L"), (Os::Mac, "⇧⌘L")] {
        let seen = Seen::default();
        let mut h = menu_harness(os, &seen);
        open(&mut h, "Tools");
        assert!(h.query_by_label("Library...").is_some(), "{os:?}: no item");
        assert!(h.query_by_label(shown).is_some(), "{os:?}: no {shown}");
        h.get_by_label("Library...").click();
        h.run();
        assert_eq!(*seen.borrow(), vec![Action::Library], "{os:?}");
    }
}

#[test]
fn shortcut_text_for_the_library() {
    assert_eq!(shortcut_text(Os::Linux, "Ctrl+Shift+L"), "Ctrl+Shift+L");
    assert_eq!(shortcut_text(Os::Windows, "Ctrl+Shift+L"), "Ctrl+Shift+L");
    assert_eq!(shortcut_text(Os::Mac, "Ctrl+Shift+L"), "⇧⌘L");
}

#[test]
fn ctrl_shift_l_opens_the_library_and_plain_l_is_still_the_line_tool() {
    let m = |shift, ctrl, alt| Modifiers { shift, ctrl, alt };
    assert_eq!(key("L", m(true, true, false)), Some(Action::Library));
    assert!(matches!(
        key("L", m(false, false, false)),
        Some(Action::SelectTool(drydock::input::Tool::Line))
    ));
    // Not the Library: Ctrl+L alone, Shift+L alone, and with Alt.
    for mods in [
        m(false, true, false),
        m(true, false, false),
        m(true, true, true),
    ] {
        assert_ne!(key("L", mods), Some(Action::Library));
    }
}

#[test]
fn the_key_chord_is_command_shift_l_on_mac_and_ctrl_shift_l_elsewhere() {
    // As egui builds the modifiers: Linux/Windows set ctrl and command; a Mac ⌘ sets mac_cmd and command.
    let linux = Egui {
        ctrl: true,
        command: true,
        shift: true,
        ..Egui::NONE
    };
    let mac = Egui {
        mac_cmd: true,
        command: true,
        shift: true,
        ..Egui::NONE
    };
    let mac_control = Egui {
        ctrl: true,
        shift: true,
        ..Egui::NONE
    };
    assert_eq!(
        key("L", shortcut_modifiers(Os::Linux, linux)),
        Some(Action::Library)
    );
    assert_eq!(
        key("L", shortcut_modifiers(Os::Windows, linux)),
        Some(Action::Library)
    );
    assert_eq!(
        key("L", shortcut_modifiers(Os::Mac, mac)),
        Some(Action::Library)
    );
    assert_ne!(
        key("L", shortcut_modifiers(Os::Mac, mac_control)),
        Some(Action::Library)
    );
}

#[test]
fn library_maps_to_the_library_effect() {
    use drydock::viewstate::{Effect, ViewState};
    assert_eq!(
        ViewState::new().apply(Action::Library, (800.0, 600.0)),
        Effect::Library
    );
}
