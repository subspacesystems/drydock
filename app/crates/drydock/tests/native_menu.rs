// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m19-mac-menu-bar: the system menu bar, platform-free part. See
//! docs/specs/m19-mac-menu-bar.md.

use drydock::app_menu;
use drydock::chrome::MenuState;
use drydock::input::{Action, EditKey, Tool};
use drydock::menu_model::{MenuCommand, MenuModel, MenuPlatform, menu_model};
use drydock::native_menu::{
    Change, Choice, Chord, NativeContext, NativeEntry, NativeItem, NativeMenu, NativeMenuBar,
    TextCommand, changes, choose, chord, menu_panel, native_menus, queue_text_command, text_focus,
    unowned_events, viewport_pass,
};
use drydock::toolbars::ToolbarLayout;
use eframe::egui::{self, Event, Key, Modifiers, ViewportCommand};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::path::PathBuf;

const MAC: MenuPlatform = MenuPlatform {
    app_menu_installed: true,
    updates_supported: true,
};

const IDLE: NativeContext = NativeContext {
    modal: false,
    text_focus: false,
    typing: false,
};
const MODAL: NativeContext = NativeContext {
    modal: true,
    ..IDLE
};
const FIELD: NativeContext = NativeContext {
    text_focus: true,
    ..IDLE
};
const FIELD_IN_MODAL: NativeContext = NativeContext {
    modal: true,
    text_focus: true,
    typing: false,
};
const TYPING: NativeContext = NativeContext {
    typing: true,
    ..IDLE
};

const TEXT_IDS: [(&str, TextCommand); 5] = [
    ("edit.undo", TextCommand::Undo),
    ("edit.redo", TextCommand::Redo),
    ("edit.cut", TextCommand::Cut),
    ("edit.copy", TextCommand::Copy),
    ("edit.paste", TextCommand::Paste),
];

fn full(recent: &[PathBuf]) -> MenuState<'_> {
    MenuState {
        undo: Some("Move"),
        redo: Some("Erase"),
        has_selection: true,
        has_clipboard: true,
        can_explode: true,
        axes: true,
        can_fit_check: true,
        can_offset: true,
        can_text: true,
        can_export: true,
        update_channel: true,
        recent,
        tool: Tool::Line,
        ..MenuState::default()
    }
}

fn model_of(state: &MenuState<'_>) -> MenuModel {
    let toolbars = ToolbarLayout::default();
    menu_model(state, Some(&toolbars), MAC)
}

fn full_model() -> MenuModel {
    model_of(&full(&[]))
}

fn walk<'a>(menus: &'a [NativeMenu], out: &mut Vec<&'a NativeItem>) {
    for menu in menus {
        for entry in &menu.entries {
            match entry {
                NativeEntry::Item(item) => out.push(item),
                NativeEntry::Submenu(sub) => walk(std::slice::from_ref(sub), out),
                NativeEntry::Separator | NativeEntry::Hide(_) => {}
            }
        }
    }
}

fn items(bar: &NativeMenuBar) -> Vec<&NativeItem> {
    let mut out = Vec::new();
    walk(&bar.menus, &mut out);
    out
}

fn item<'a>(bar: &'a NativeMenuBar, id: &str) -> &'a NativeItem {
    items(bar)
        .into_iter()
        .find(|item| item.id == id)
        .unwrap_or_else(|| panic!("no item {id}"))
}

fn cmd(key: &str) -> Chord {
    Chord {
        cmd: true,
        shift: false,
        alt: false,
        key: key.to_owned(),
    }
}

#[test]
fn only_command_and_function_keys_are_claimed() {
    assert_eq!(chord("Ctrl+N"), Some(cmd("N")));
    assert_eq!(chord("Ctrl+,"), Some(cmd(",")));
    assert_eq!(
        chord("Ctrl+Shift+S"),
        Some(Chord {
            shift: true,
            ..cmd("S")
        })
    );
    assert_eq!(
        chord("F2"),
        Some(Chord {
            cmd: false,
            ..cmd("F2")
        })
    );
    for plain in ["", "L", "F", "Space", "Delete", "Shift+A", "Shift+Z"] {
        assert_eq!(chord(plain), None, "{plain}");
    }
}

#[test]
fn the_application_menu_comes_first() {
    let bar = native_menus(&full_model(), true, IDLE);
    let titles: Vec<&str> = bar.menus.iter().map(|m| m.title.as_str()).collect();
    assert_eq!(titles, ["Drydock", "File", "Edit", "View", "Tools", "Help"]);
    let app = &bar.menus[0];
    assert_eq!(app.id, "app");
    let rows: Vec<String> = app
        .entries
        .iter()
        .map(|entry| match entry {
            NativeEntry::Item(item) => item.id.clone(),
            NativeEntry::Hide(label) => label.clone(),
            NativeEntry::Separator => "---".to_owned(),
            NativeEntry::Submenu(menu) => menu.id.clone(),
        })
        .collect();
    assert_eq!(
        rows,
        [
            "drydock.about",
            "---",
            "drydock.settings",
            "---",
            "Hide Drydock",
            "---",
            "drydock.quit"
        ]
    );
    assert_eq!(item(&bar, "drydock.quit").accelerator, Some(cmd("Q")));
    assert_eq!(item(&bar, "drydock.settings").accelerator, Some(cmd(",")));
    let ids: Vec<&str> = items(&bar).iter().map(|i| i.id.as_str()).collect();
    assert!(!ids.contains(&"file.exit") && !ids.contains(&"help.about"));

    let without = native_menus(&full_model(), false, IDLE);
    assert!(items(&without).iter().all(|i| i.id != "drydock.settings"));
}

#[test]
fn every_row_of_the_model_is_there() {
    let recent = [PathBuf::from("/a/house.drydock")];
    let model = model_of(&full(&recent));
    let bar = native_menus(&model, true, IDLE);
    let found = items(&bar);
    for id in [
        "file.new",
        "file.recent.0",
        "view.toolbars.0",
        "view.toolbars.customize",
        "tools.library",
        "help.user_guide",
    ] {
        assert!(model.item(id).is_some(), "{id}");
        assert!(found.iter().any(|i| i.id == id), "{id}");
    }
    let from_model = found.iter().filter(|i| !i.id.starts_with("drydock."));
    let mut count = 0;
    for native in from_model {
        let row = model.item(&native.id).expect("an item of the model");
        assert_eq!(native.enabled, row.enabled, "{}", native.id);
        assert_eq!(native.checked, row.checked, "{}", native.id);
        count += 1;
    }
    assert!(count > 60, "only {count} rows");
    assert!(found.iter().any(|i| i.id == "file.recent.0"));
}

#[test]
fn shortcuts_are_accelerators_or_part_of_the_text() {
    let model = full_model();
    let bar = native_menus(&model, true, IDLE);
    let save = item(&bar, "file.save");
    assert_eq!(save.accelerator, Some(cmd("S")));
    assert_eq!(save.label, "Save");
    let erase = item(&bar, "edit.erase");
    assert_eq!(erase.accelerator, None);
    assert_eq!(erase.label, "Erase (Delete)");
    let extents = item(&bar, "view.zoom_extents");
    assert_eq!(extents.accelerator, None);
    assert_eq!(extents.label, "Zoom Extents (\u{21e7}Z)");
    for native in items(&bar) {
        let Some(row) = model.item(&native.id) else {
            continue;
        };
        if row.shortcut.is_empty() {
            assert_eq!(native.label, row.label);
            assert_eq!(native.accelerator, None);
        } else if native.accelerator.is_none() {
            assert!(native.label.starts_with(&row.label), "{}", native.label);
            assert!(native.label.ends_with(')'), "{}", native.label);
        }
    }
}

#[test]
fn a_key_is_claimed_by_one_item_only() {
    let bar = native_menus(&full_model(), true, IDLE);
    let all = items(&bar);
    let chords: Vec<&Chord> = all.iter().filter_map(|i| i.accelerator.as_ref()).collect();
    for (index, chord) in chords.iter().enumerate() {
        assert!(!chords[..index].contains(chord), "{chord:?} twice");
    }
    // Library is in File and in Tools: File has the key, Tools writes it.
    assert!(item(&bar, "file.library").accelerator.is_some());
    let second = item(&bar, "tools.library");
    assert_eq!(second.accelerator, None);
    assert!(
        second.label.ends_with("(\u{21e7}\u{2318}L)"),
        "{}",
        second.label
    );
}

#[test]
fn a_modal_blocks_everything_the_window_menu_blocks() {
    let model = full_model();
    let bar = native_menus(&model, true, MODAL);
    for native in items(&bar) {
        assert!(!native.enabled, "{}", native.id);
        assert_eq!(
            choose(&native.id, &model, true, MODAL),
            Choice::Nothing,
            "{}",
            native.id
        );
    }
    // Hide is the system's and stays.
    assert!(
        bar.menus[0]
            .entries
            .iter()
            .any(|e| matches!(e, NativeEntry::Hide(_)))
    );
}

#[test]
fn a_text_field_gets_the_edit_commands() {
    let empty = model_of(&MenuState::default());
    for context in [FIELD, FIELD_IN_MODAL] {
        let bar = native_menus(&empty, true, context);
        for (id, command) in TEXT_IDS {
            assert!(item(&bar, id).enabled, "{id}");
            assert_eq!(choose(id, &empty, true, context), Choice::Text(command));
        }
    }
    let model = full_model();
    assert_eq!(
        choose("file.save", &model, true, FIELD_IN_MODAL),
        Choice::Nothing
    );
    assert_eq!(
        choose("file.save", &model, true, FIELD),
        Choice::Command(MenuCommand::Action(Action::Save))
    );
}

#[test]
fn typing_a_measurement_keeps_the_clipboard_out_and_undo_in() {
    let empty = model_of(&MenuState::default());
    let bar = native_menus(&empty, true, TYPING);
    for id in ["edit.undo", "edit.redo"] {
        assert!(item(&bar, id).enabled, "{id}");
    }
    assert_eq!(
        choose("edit.undo", &empty, true, TYPING),
        Choice::Command(MenuCommand::Action(Action::Edit(EditKey::Undo)))
    );
    let model = full_model();
    let bar = native_menus(&model, true, TYPING);
    for id in ["edit.cut", "edit.copy", "edit.paste"] {
        assert!(!item(&bar, id).enabled, "{id}");
        assert_eq!(choose(id, &model, true, TYPING), Choice::Nothing);
    }
}

#[test]
fn choosing_an_item() {
    let model = full_model();
    let pick = |id: &str| choose(id, &model, true, IDLE);
    let action = |a| Choice::Command(MenuCommand::Action(a));
    assert_eq!(pick("edit.cut"), action(Action::Cut));
    assert_eq!(pick("drydock.about"), action(Action::About));
    assert_eq!(pick("drydock.settings"), action(Action::CheckForUpdates));
    assert_eq!(
        pick("drydock.quit"),
        action(app_menu::action(app_menu::AppMenuItem::Quit).unwrap())
    );
    assert_eq!(
        pick("view.toolbars.0"),
        Choice::Command(MenuCommand::ToggleToolbar(0))
    );
    assert_eq!(pick("no.such.item"), Choice::Nothing);
    let off = model_of(&MenuState::default());
    assert_eq!(choose("edit.cut", &off, true, IDLE), Choice::Nothing);
}

#[test]
fn only_changed_items_are_updated_until_the_rows_change() {
    let state = full(&[]);
    let old = native_menus(&model_of(&state), true, IDLE);
    assert_eq!(changes(&old, &old.clone()), Some(Vec::new()));

    let mut moved = full(&[]);
    moved.undo = Some("Erase");
    moved.axes = false;
    let new = native_menus(&model_of(&moved), true, IDLE);
    let changed: Vec<Change> = changes(&old, &new).expect("same rows");
    let ids: Vec<&str> = changed.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["edit.undo", "view.axes"]);
    assert!(changed[0].label.contains("Erase"));
    assert_eq!(changed[1].checked, Some(false));

    let recent = [PathBuf::from("/a/house.drydock")];
    let added = native_menus(&model_of(&full(&recent)), true, IDLE);
    assert_eq!(changes(&old, &added), None);
    assert_eq!(changes(&added, &old), None);
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn a_key_the_system_menu_owns_is_not_run_again() {
    let bar = native_menus(&full_model(), true, IDLE);
    let owned = vec![
        press(Key::S, Modifiers::COMMAND),
        press(Key::S, Modifiers::COMMAND | Modifiers::SHIFT),
        press(Key::Z, Modifiers::COMMAND),
        press(Key::F2, Modifiers::NONE),
        Event::Copy,
        Event::Cut,
        Event::Paste("x".to_owned()),
    ];
    assert_eq!(unowned_events(&bar, owned), Vec::new());
    let kept = vec![
        press(Key::S, Modifiers::NONE),
        press(Key::L, Modifiers::NONE),
        press(Key::Delete, Modifiers::NONE),
        press(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
        press(Key::Escape, Modifiers::NONE),
        Event::Text("5".to_owned()),
    ];
    assert_eq!(unowned_events(&bar, kept.clone()), kept);
    // A disabled item's key is still the menu's: it does nothing.
    let off = native_menus(&model_of(&MenuState::default()), true, IDLE);
    assert_eq!(
        unowned_events(&off, vec![press(Key::Z, Modifiers::COMMAND)]),
        Vec::new()
    );
}

#[derive(Default)]
struct Field {
    text: String,
    events: Vec<Event>,
}

fn field() -> Harness<'static, Field> {
    Harness::new_ui_state(
        |ui, state: &mut Field| {
            viewport_pass(ui.ctx());
            state.events.extend(ui.input(|i| i.events.clone()));
            ui.text_edit_singleline(&mut state.text);
        },
        Field::default(),
    )
}

#[test]
fn text_focus_follows_the_field() {
    let mut harness = field();
    harness.run();
    assert!(!text_focus(&harness.ctx));
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    harness.run();
    harness.step();
    assert!(text_focus(&harness.ctx));
}

#[test]
fn undo_and_redo_reach_the_text_field_as_keys() {
    let mut harness = field();
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    harness.run();
    harness.step();
    for (command, key) in [(TextCommand::Undo, Key::Z), (TextCommand::Redo, Key::Y)] {
        harness.state_mut().events.clear();
        queue_text_command(&harness.ctx, command);
        harness.step();
        let sent = harness.state().events.iter().any(|event| {
            matches!(event, Event::Key { key: k, pressed: true, modifiers, .. }
                if *k == key && modifiers.command)
        });
        assert!(sent, "{command:?}: {:?}", harness.state().events);
        // Once only.
        harness.state_mut().events.clear();
        harness.step();
        assert!(
            harness
                .state()
                .events
                .iter()
                .all(|e| !matches!(e, Event::Key { .. }))
        );
    }
}

#[test]
fn cut_copy_and_paste_ask_the_window() {
    let mut harness = field();
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    harness.run();
    harness.step();
    for (command, expected) in [
        (TextCommand::Cut, ViewportCommand::RequestCut),
        (TextCommand::Copy, ViewportCommand::RequestCopy),
        (TextCommand::Paste, ViewportCommand::RequestPaste),
    ] {
        queue_text_command(&harness.ctx, command);
        harness.step();
        let sent = harness
            .output()
            .viewport_output
            .values()
            .any(|viewport| viewport.commands.contains(&expected));
        assert!(sent, "{command:?}");
    }
}

fn panel(installed: bool) -> Harness<'static, ToolbarLayout> {
    Harness::new_ui_state(
        move |ui, toolbars: &mut ToolbarLayout| {
            app_menu::set_installed(ui.ctx(), installed);
            menu_panel(ui, &MenuState::default(), toolbars);
        },
        ToolbarLayout::default(),
    )
}

#[test]
fn the_window_has_no_menu_bar_once_the_system_menu_is_installed() {
    let mut harness = panel(false);
    harness.run();
    assert!(harness.query_by_label("File").is_some());
    let mut harness = panel(true);
    harness.run();
    for title in ["File", "Edit", "View", "Tools", "Help"] {
        assert!(harness.query_by_label(title).is_none(), "{title}");
    }
}

#[test]
fn the_guide_and_readme_say_where_the_menus_are_on_a_mac() {
    let window = include_str!("../../../../docs/guide/window.md");
    let readme = include_str!("../../../../README.md");
    for (name, text) in [("window.md", window), ("README.md", readme)] {
        assert!(text.contains("top of the screen"), "{name}");
    }
}
