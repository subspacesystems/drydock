// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! ⌘ instead of Ctrl on macOS (`docs/specs/m15-mac-shortcuts.md`). The OS is a parameter, so
//! these run on Linux. Real events are built as egui builds them: Linux and Windows set `ctrl`
//! and `command` together; a Mac ⌘ sets `mac_cmd` and `command`; a Mac Control key sets
//! only `ctrl`.

use drydock::chrome::{MenuState, menu_bar};
use drydock::input::{Action, EditKey, Modifiers, Tool, key};
use drydock::look::Os;
use drydock::shortcuts::{
    LoneModifier, set_os, shortcut_modifiers, shortcut_text, tool_modifier_name, tool_modifiers,
    uses_option,
};
use eframe::egui::{Event, Key, Modifiers as Egui};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::cell::RefCell;
use std::rc::Rc;

const CTRL_KEY: Egui = Egui {
    ctrl: true,
    command: true,
    ..Egui::NONE
};
const CMD_KEY: Egui = Egui {
    mac_cmd: true,
    command: true,
    ..Egui::NONE
};
const CONTROL_ON_MAC: Egui = Egui {
    ctrl: true,
    ..Egui::NONE
};
const OPTION: Egui = Egui::ALT;

fn mods(shift: bool, ctrl: bool, alt: bool) -> Modifiers {
    Modifiers { shift, ctrl, alt }
}

#[test]
fn shortcut_text_is_unchanged_on_linux_and_windows() {
    for os in [Os::Linux, Os::Windows] {
        for text in [
            "Ctrl+N",
            "Ctrl+Shift+S",
            "Ctrl+Y",
            "F1",
            "Delete",
            "Space",
            "Shift+Z",
            "Alt+X",
            "L",
            "",
        ] {
            assert_eq!(shortcut_text(os, text), text, "{os:?} {text}");
        }
    }
}

#[test]
fn shortcut_text_on_mac_uses_symbols_in_mac_order() {
    for (linux, mac) in [
        ("Ctrl+N", "⌘N"),
        ("Ctrl+O", "⌘O"),
        ("Ctrl+S", "⌘S"),
        ("Ctrl+Shift+S", "⇧⌘S"),
        ("Ctrl+Z", "⌘Z"),
        ("Ctrl+Y", "⌘Y"),
        ("Ctrl+X", "⌘X"),
        ("Ctrl+C", "⌘C"),
        ("Ctrl+V", "⌘V"),
        ("Shift+Z", "⇧Z"),
        ("Alt+X", "⌥X"),
        ("Ctrl+Alt+Shift+K", "⌥⇧⌘K"),
    ] {
        assert_eq!(shortcut_text(Os::Mac, linux), mac, "{linux}");
    }
}

#[test]
fn shortcut_text_on_mac_leaves_plain_keys_and_empty_text_alone() {
    for text in ["F1", "Delete", "Space", "Enter", "L", "Esc", ""] {
        assert_eq!(shortcut_text(Os::Mac, text), text);
    }
}

#[test]
fn shortcut_text_on_mac_keeps_a_plus_key() {
    assert_eq!(shortcut_text(Os::Mac, "Ctrl++"), "⌘+");
    assert_eq!(shortcut_text(Os::Linux, "Ctrl++"), "Ctrl++");
}

#[test]
fn the_app_glyphs_exist_in_the_loaded_fonts() {
    let mut h = Harness::new_ui(|ui| {
        drydock::look::apply(ui.ctx());
    });
    h.run();
    h.run();
    let id = eframe::egui::FontId::proportional(14.0);
    let ok = h.ctx.fonts_mut(|f| f.has_glyphs(&id, "⌘⇧⌥"));
    assert!(
        ok,
        "the fonts lack ⌘ ⇧ or ⌥; see the spec's fallback (words instead of symbols)"
    );
}

#[test]
fn shortcut_modifiers_use_command_on_every_os() {
    assert_eq!(
        shortcut_modifiers(Os::Linux, CTRL_KEY),
        mods(false, true, false)
    );
    assert_eq!(
        shortcut_modifiers(Os::Windows, CTRL_KEY),
        mods(false, true, false)
    );
    assert_eq!(
        shortcut_modifiers(Os::Mac, CMD_KEY),
        mods(false, true, false)
    );
    let shifted = Egui {
        shift: true,
        ..CMD_KEY
    };
    assert_eq!(
        shortcut_modifiers(Os::Mac, shifted),
        mods(true, true, false)
    );
    assert_eq!(
        shortcut_modifiers(Os::Mac, OPTION),
        mods(false, false, true)
    );
}

#[test]
fn on_mac_the_control_key_is_not_a_shortcut_modifier() {
    assert_eq!(
        shortcut_modifiers(Os::Mac, CONTROL_ON_MAC),
        Modifiers::default()
    );
    assert_eq!(
        tool_modifiers(Os::Mac, Tool::Select, CONTROL_ON_MAC),
        Modifiers::default()
    );
}

#[test]
fn command_s_saves_on_mac_and_ctrl_s_on_linux() {
    let mac = shortcut_modifiers(Os::Mac, CMD_KEY);
    assert_eq!(key("S", mac), Some(Action::Save));
    let linux = shortcut_modifiers(Os::Linux, CTRL_KEY);
    assert_eq!(key("S", linux), Some(Action::Save));
    let mac_shift = shortcut_modifiers(
        Os::Mac,
        Egui {
            shift: true,
            ..CMD_KEY
        },
    );
    assert_eq!(key("S", mac_shift), Some(Action::SaveAs));
    assert_eq!(
        key("Z", mac),
        Some(Action::Edit(EditKey::Undo)),
        "⌘Z undoes on Mac"
    );
    assert_eq!(key("Y", mac), Some(Action::Edit(EditKey::Redo)));
    assert_eq!(key("N", mac), Some(Action::New));
    assert_eq!(key("O", mac), Some(Action::Open));
}

#[test]
fn linux_tool_modifiers_do_not_change() {
    for os in [Os::Linux, Os::Windows] {
        for tool in [
            Tool::Select,
            Tool::Move,
            Tool::Scale,
            Tool::Tape,
            Tool::Paint,
            Tool::Line,
            Tool::PushPull,
        ] {
            assert_eq!(
                tool_modifiers(os, tool, CTRL_KEY),
                mods(false, true, false),
                "{os:?} {tool:?}"
            );
            assert_eq!(
                tool_modifiers(os, tool, OPTION),
                mods(false, false, true),
                "{os:?} {tool:?}"
            );
            assert_eq!(
                tool_modifiers(os, tool, Egui::SHIFT),
                mods(true, false, false)
            );
        }
    }
}

#[test]
fn on_mac_option_is_the_tool_modifier_in_move_scale_and_tape() {
    assert!(uses_option(Tool::Move));
    assert!(uses_option(Tool::Scale));
    assert!(uses_option(Tool::Tape));
    for tool in [Tool::Move, Tool::Scale, Tool::Tape] {
        assert_eq!(
            tool_modifiers(Os::Mac, tool, OPTION),
            mods(false, true, false),
            "{tool:?}"
        );
        assert_eq!(
            tool_modifiers(Os::Mac, tool, CMD_KEY),
            Modifiers::default(),
            "⌘ does nothing in {tool:?}"
        );
        let shifted = Egui {
            shift: true,
            ..OPTION
        };
        assert_eq!(
            tool_modifiers(Os::Mac, tool, shifted),
            mods(true, true, false)
        );
    }
}

#[test]
fn on_mac_other_tools_keep_command_and_option_meanings() {
    for tool in [
        Tool::Select,
        Tool::Paint,
        Tool::PushPull,
        Tool::Line,
        Tool::Rotate,
    ] {
        assert!(!uses_option(tool), "{tool:?}");
        assert_eq!(
            tool_modifiers(Os::Mac, tool, CMD_KEY),
            mods(false, true, false),
            "{tool:?}"
        );
        assert_eq!(
            tool_modifiers(Os::Mac, tool, OPTION),
            mods(false, false, true),
            "{tool:?}"
        );
    }
}

#[test]
fn hints_name_the_tool_modifier() {
    assert_eq!(tool_modifier_name(Os::Linux), "Ctrl");
    assert_eq!(tool_modifier_name(Os::Windows), "Ctrl");
    assert_eq!(tool_modifier_name(Os::Mac), "⌥");
}

fn changed(modifiers: Egui) -> Event {
    Event::ModifiersChanged(modifiers)
}

fn press(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Egui::NONE,
    }
}

#[test]
fn a_lone_ctrl_tap_toggles_copy_in_move_on_linux() {
    let mut lone = LoneModifier::default();
    assert_eq!(
        lone.feed(Os::Linux, &[changed(CTRL_KEY)], false, Tool::Move),
        0
    );
    assert_eq!(
        lone.feed(Os::Linux, &[changed(Egui::NONE)], false, Tool::Move),
        1
    );
}

#[test]
fn a_lone_option_tap_toggles_copy_in_move_on_mac() {
    let mut lone = LoneModifier::default();
    assert_eq!(lone.feed(Os::Mac, &[changed(OPTION)], false, Tool::Move), 0);
    assert_eq!(
        lone.feed(Os::Mac, &[changed(Egui::NONE)], false, Tool::Move),
        1
    );
}

#[test]
fn on_mac_command_and_control_taps_do_not_toggle_copy() {
    for held in [CMD_KEY, CONTROL_ON_MAC] {
        let mut lone = LoneModifier::default();
        assert_eq!(
            lone.feed(
                Os::Mac,
                &[changed(held), changed(Egui::NONE)],
                false,
                Tool::Move
            ),
            0
        );
    }
}

#[test]
fn on_linux_an_alt_tap_does_not_toggle_copy() {
    let mut lone = LoneModifier::default();
    assert_eq!(
        lone.feed(
            Os::Linux,
            &[changed(OPTION), changed(Egui::NONE)],
            false,
            Tool::Move
        ),
        0
    );
}

#[test]
fn a_tap_with_a_key_or_a_click_between_does_not_toggle() {
    for os_mod in [(Os::Linux, CTRL_KEY), (Os::Mac, OPTION)] {
        let (os, held) = os_mod;
        let mut lone = LoneModifier::default();
        let events = [changed(held), press(Key::S), changed(Egui::NONE)];
        assert_eq!(lone.feed(os, &events, false, Tool::Move), 0, "{os:?} key");
        let click = Event::PointerButton {
            pos: eframe::egui::pos2(1.0, 1.0),
            button: eframe::egui::PointerButton::Primary,
            pressed: true,
            modifiers: held,
        };
        let events = [changed(held), click, changed(Egui::NONE)];
        assert_eq!(lone.feed(os, &events, false, Tool::Move), 0, "{os:?} click");
    }
}

#[test]
fn a_tap_only_toggles_in_move_and_not_while_typing() {
    for (os, held) in [(Os::Linux, CTRL_KEY), (Os::Mac, OPTION)] {
        let mut lone = LoneModifier::default();
        let events = [changed(held), changed(Egui::NONE)];
        assert_eq!(
            lone.feed(os, &events, false, Tool::Scale),
            0,
            "{os:?} scale"
        );
        assert_eq!(lone.feed(os, &events, true, Tool::Move), 0, "{os:?} typing");
        assert_eq!(lone.feed(os, &events, false, Tool::Move), 1, "{os:?} move");
    }
}

#[test]
fn the_tap_state_carries_across_frames() {
    let mut lone = LoneModifier::default();
    for _ in 0..3 {
        assert_eq!(lone.feed(Os::Mac, &[], false, Tool::Move), 0);
    }
    assert_eq!(lone.feed(Os::Mac, &[changed(OPTION)], false, Tool::Move), 0);
    assert_eq!(lone.feed(Os::Mac, &[], false, Tool::Move), 0);
    assert_eq!(
        lone.feed(Os::Mac, &[changed(Egui::NONE)], false, Tool::Move),
        1
    );
}

type Seen = Rc<RefCell<Vec<Action>>>;

fn menu_harness(os: Option<Os>, seen: &Seen) -> Harness<'static> {
    let seen = seen.clone();
    let state = MenuState {
        has_selection: true,
        has_clipboard: true,
        undo: Some("Draw"),
        redo: Some("Erase"),
        ..MenuState::default()
    };
    Harness::new_ui(move |ui| {
        if let Some(os) = os {
            set_os(ui.ctx(), os);
        }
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
fn the_mac_file_menu_shows_command_symbols() {
    let seen = Seen::default();
    let mut h = menu_harness(Some(Os::Mac), &seen);
    open(&mut h, "File");
    for label in ["⌘N", "⌘O", "⌘S", "⇧⌘S"] {
        assert!(h.query_by_label(label).is_some(), "File menu lacks {label}");
    }
    for label in ["Ctrl+N", "Ctrl+O", "Ctrl+S", "Ctrl+Shift+S"] {
        assert!(
            h.query_by_label(label).is_none(),
            "File menu still shows {label}"
        );
    }
}

#[test]
fn the_mac_edit_menu_shows_command_symbols() {
    let seen = Seen::default();
    let mut h = menu_harness(Some(Os::Mac), &seen);
    open(&mut h, "Edit");
    for label in ["⌘Z", "⌘Y", "⌘X", "⌘C", "⌘V"] {
        assert!(h.query_by_label(label).is_some(), "Edit menu lacks {label}");
    }
    assert!(h.query_by_label("Ctrl+Z").is_none());
}

#[test]
fn the_linux_menus_still_show_ctrl() {
    // With no pinned OS the menus follow the machine: Ctrl everywhere but on a Mac.
    let mut systems = vec![Some(Os::Linux), Some(Os::Windows)];
    if !cfg!(target_os = "macos") {
        systems.push(None);
    }
    for os in systems {
        let seen = Seen::default();
        let mut h = menu_harness(os, &seen);
        open(&mut h, "File");
        for label in ["Ctrl+N", "Ctrl+O", "Ctrl+S", "Ctrl+Shift+S"] {
            assert!(
                h.query_by_label(label).is_some(),
                "{os:?}: File menu lacks {label}"
            );
        }
        assert!(h.query_by_label("⌘N").is_none());
    }
}

#[test]
fn choosing_a_mac_menu_item_still_returns_its_action() {
    let seen = Seen::default();
    let mut h = menu_harness(Some(Os::Mac), &seen);
    open(&mut h, "File");
    h.get_by_label("Save").click();
    h.run();
    assert_eq!(seen.borrow().as_slice(), &[Action::Save]);
}

#[test]
fn a_menu_row_is_wide_enough_for_its_mac_shortcut() {
    let seen = Seen::default();
    let mut h = menu_harness(Some(Os::Mac), &seen);
    open(&mut h, "File");
    let label = h.get_by_label("Save As...").rect();
    let shortcut = h.get_by_label("⇧⌘S").rect();
    assert!(
        label.right() <= shortcut.left(),
        "the shortcut overlaps the label"
    );
}
