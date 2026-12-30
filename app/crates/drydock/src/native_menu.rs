// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The whole menu bar as the macOS system menu shows it, platform-free: built from
//! `menu_model`, gated by what the app is doing. `app_menu_mac.rs` (macOS only) turns it into
//! `muda` items and reports clicks; everything it decides is here and tested on Linux.
//!
//! Behavior: `docs/specs/m19-mac-menu-bar.md`. Keep every public signature; do not edit
//! `tests/native_menu.rs`.

use std::collections::HashSet;

use crate::app_menu::{self, AppMenuItem, Entry as AppEntry};
use crate::chrome::{self, MenuOutcome, MenuState};
use crate::look::Os;
use crate::menu_model::{Menu, MenuCommand, MenuEntry, MenuItem, MenuModel};
use crate::shortcuts::shortcut_text;
use crate::toolbars::ToolbarLayout;
use eframe::egui::{self, Event, Id, Key, Modifiers, ViewportCommand, ViewportId};

const FOCUS_KEY: &str = "drydock_native_menu_text_focus";
const QUEUE_KEY: &str = "drydock_native_menu_text_queue";

/// What the app is doing, as far as the menu cares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeContext {
    /// A modal question or a system file panel is open.
    pub modal: bool,
    /// A text field has the keyboard (`text_focus`).
    pub text_focus: bool,
    /// The measurements box holds typed text.
    pub typing: bool,
}

/// A native key equivalent.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
    /// As the shortcut writes it: `N`, `F2`, `,`.
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenuBar {
    pub menus: Vec<NativeMenu>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenu {
    pub id: String,
    pub title: String,
    pub entries: Vec<NativeEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeEntry {
    Item(NativeItem),
    Separator,
    /// The system's Hide item, with this text.
    Hide(String),
    Submenu(NativeMenu),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeItem {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    /// `Some` for a check item.
    pub checked: Option<bool>,
    pub accelerator: Option<Chord>,
}

/// An Edit menu command that goes to the focused text field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCommand {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
}

/// What a click in the native menu means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Nothing,
    Command(MenuCommand),
    Text(TextCommand),
}

/// An item whose text, state or tick changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub checked: Option<bool>,
}

fn is_function_key(key: &str) -> bool {
    matches!(
        key,
        "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12"
    )
}

/// The key equivalent for a shortcut written the Linux way, or `None` when the menu must not
/// claim the key.
pub fn chord(shortcut: &str) -> Option<Chord> {
    if shortcut.is_empty() {
        return None;
    }
    let tokens: Vec<&str> = shortcut.split('+').collect();
    let mut cmd = false;
    let mut shift = false;
    let mut alt = false;
    let mut consumed = 0usize;
    while consumed < tokens.len().saturating_sub(1) {
        match tokens[consumed] {
            "Ctrl" => cmd = true,
            "Shift" => shift = true,
            "Alt" => alt = true,
            _ => break,
        }
        consumed += 1;
    }
    let key = if consumed > 0 {
        &shortcut[shortcut
            .match_indices('+')
            .nth(consumed - 1)
            .map_or(shortcut.len(), |(i, _)| i + 1)..]
    } else {
        shortcut
    };
    if cmd {
        Some(Chord {
            cmd: true,
            shift,
            alt,
            key: key.to_owned(),
        })
    } else if is_function_key(key) {
        Some(Chord {
            cmd: false,
            shift,
            alt,
            key: key.to_owned(),
        })
    } else {
        None
    }
}

fn text_command(id: &str) -> Option<TextCommand> {
    match id {
        "edit.undo" => Some(TextCommand::Undo),
        "edit.redo" => Some(TextCommand::Redo),
        "edit.cut" => Some(TextCommand::Cut),
        "edit.copy" => Some(TextCommand::Copy),
        "edit.paste" => Some(TextCommand::Paste),
        _ => None,
    }
}

fn item_enabled(id: &str, model_enabled: bool, context: NativeContext) -> bool {
    if let Some(command) = text_command(id) {
        if context.text_focus {
            return true;
        }
        if context.modal {
            return false;
        }
        if context.typing {
            return matches!(command, TextCommand::Undo | TextCommand::Redo);
        }
        return model_enabled;
    }
    if context.modal {
        return false;
    }
    model_enabled
}

fn app_item_id(item: AppMenuItem) -> &'static str {
    match item {
        AppMenuItem::About => "drydock.about",
        AppMenuItem::Settings => "drydock.settings",
        AppMenuItem::Hide => "drydock.hide",
        AppMenuItem::Quit => "drydock.quit",
    }
}

fn app_item_from_id(id: &str) -> Option<AppMenuItem> {
    match id {
        "drydock.about" => Some(AppMenuItem::About),
        "drydock.settings" => Some(AppMenuItem::Settings),
        "drydock.hide" => Some(AppMenuItem::Hide),
        "drydock.quit" => Some(AppMenuItem::Quit),
        _ => None,
    }
}

fn native_item(
    item: &MenuItem,
    context: NativeContext,
    claimed: &mut HashSet<Chord>,
) -> NativeItem {
    let enabled = item_enabled(&item.id, item.enabled, context);
    let (label, accelerator) = match chord(item.shortcut) {
        Some(equivalent) if !claimed.contains(&equivalent) => {
            claimed.insert(equivalent.clone());
            (item.label.clone(), Some(equivalent))
        }
        _ => {
            let label = if item.shortcut.is_empty() {
                item.label.clone()
            } else {
                format!("{} ({})", item.label, shortcut_text(Os::Mac, item.shortcut))
            };
            (label, None)
        }
    };
    NativeItem {
        id: item.id.clone(),
        label,
        enabled,
        checked: item.checked,
        accelerator,
    }
}

fn native_menu(menu: &Menu, context: NativeContext, claimed: &mut HashSet<Chord>) -> NativeMenu {
    let entries = menu
        .entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(item) => NativeEntry::Item(native_item(item, context, claimed)),
            MenuEntry::Separator => NativeEntry::Separator,
            MenuEntry::Submenu(submenu) => {
                NativeEntry::Submenu(native_menu(submenu, context, claimed))
            }
        })
        .collect();
    NativeMenu {
        id: menu.id.clone(),
        title: menu.title.clone(),
        entries,
    }
}

/// `text` with every `&` doubled, so `muda` on macOS shows it instead of reading a mnemonic.
pub fn escape_ampersands(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '&' {
            escaped.push('&');
        }
        escaped.push(ch);
    }
    escaped
}

/// The system menu bar: the application menu, then the model's menus.
pub fn native_menus(
    model: &MenuModel,
    has_settings: bool,
    context: NativeContext,
) -> NativeMenuBar {
    let mut claimed = HashSet::new();
    let mut app_entries = Vec::new();
    for entry in app_menu::entries(has_settings) {
        match entry {
            AppEntry::Separator => app_entries.push(NativeEntry::Separator),
            AppEntry::Item(AppMenuItem::Hide) => {
                if let Some(equivalent) = chord(app_menu::shortcut(AppMenuItem::Hide)) {
                    claimed.insert(equivalent);
                }
                app_entries.push(NativeEntry::Hide(
                    app_menu::label(AppMenuItem::Hide).to_owned(),
                ));
            }
            AppEntry::Item(item) => {
                let id = app_item_id(item);
                let shortcut = app_menu::shortcut(item);
                let accelerator = match chord(shortcut) {
                    Some(equivalent) if !claimed.contains(&equivalent) => {
                        claimed.insert(equivalent.clone());
                        Some(equivalent)
                    }
                    _ => None,
                };
                let label = if accelerator.is_none() && !shortcut.is_empty() {
                    format!(
                        "{} ({})",
                        app_menu::label(item),
                        shortcut_text(Os::Mac, shortcut)
                    )
                } else {
                    app_menu::label(item).to_owned()
                };
                app_entries.push(NativeEntry::Item(NativeItem {
                    id: id.to_owned(),
                    label,
                    enabled: !context.modal,
                    checked: None,
                    accelerator,
                }));
            }
        }
    }
    let mut menus = vec![NativeMenu {
        id: "app".to_owned(),
        title: "Drydock".to_owned(),
        entries: app_entries,
    }];
    for menu in &model.menus {
        menus.push(native_menu(menu, context, &mut claimed));
    }
    NativeMenuBar { menus }
}

/// What choosing the item `id` does now.
pub fn choose(id: &str, model: &MenuModel, has_settings: bool, context: NativeContext) -> Choice {
    if let Some(item) = app_item_from_id(id) {
        if item == AppMenuItem::Hide {
            return Choice::Nothing;
        }
        if item == AppMenuItem::Settings && !has_settings {
            return Choice::Nothing;
        }
        if context.modal {
            return Choice::Nothing;
        }
        return match app_menu::action(item) {
            Some(action) => Choice::Command(MenuCommand::Action(action)),
            None => Choice::Nothing,
        };
    }
    let Some(row) = model.item(id) else {
        return Choice::Nothing;
    };
    if !item_enabled(id, row.enabled, context) {
        return Choice::Nothing;
    }
    if context.text_focus
        && let Some(command) = text_command(id)
    {
        return Choice::Text(command);
    }
    Choice::Command(row.command)
}

fn compare_menu(old: &NativeMenu, new: &NativeMenu, out: &mut Vec<Change>) -> bool {
    if old.id != new.id || old.title != new.title || old.entries.len() != new.entries.len() {
        return false;
    }
    for (a, b) in old.entries.iter().zip(&new.entries) {
        match (a, b) {
            (NativeEntry::Item(a), NativeEntry::Item(b)) => {
                if a.id != b.id || a.accelerator != b.accelerator {
                    return false;
                }
                if a.label != b.label || a.enabled != b.enabled || a.checked != b.checked {
                    out.push(Change {
                        id: a.id.clone(),
                        label: b.label.clone(),
                        enabled: b.enabled,
                        checked: b.checked,
                    });
                }
            }
            (NativeEntry::Separator, NativeEntry::Separator) => {}
            (NativeEntry::Hide(a), NativeEntry::Hide(b)) => {
                if a != b {
                    return false;
                }
            }
            (NativeEntry::Submenu(a), NativeEntry::Submenu(b)) => {
                if !compare_menu(a, b, out) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

/// The items to update in place to turn `old` into `new`; `None` when the menus must be rebuilt.
pub fn changes(old: &NativeMenuBar, new: &NativeMenuBar) -> Option<Vec<Change>> {
    if old.menus.len() != new.menus.len() {
        return None;
    }
    let mut out = Vec::new();
    for (a, b) in old.menus.iter().zip(&new.menus) {
        if !compare_menu(a, b, &mut out) {
            return None;
        }
    }
    Some(out)
}

fn walk_accelerators<'a>(menus: &'a [NativeMenu], out: &mut Vec<&'a Chord>) {
    for menu in menus {
        for entry in &menu.entries {
            match entry {
                NativeEntry::Item(item) => {
                    if let Some(chord) = &item.accelerator {
                        out.push(chord);
                    }
                }
                NativeEntry::Submenu(submenu) => {
                    walk_accelerators(std::slice::from_ref(submenu), out)
                }
                NativeEntry::Separator | NativeEntry::Hide(_) => {}
            }
        }
    }
}

/// `events` without those that are a key equivalent of `bar` (the system menu runs them).
pub fn unowned_events(bar: &NativeMenuBar, events: Vec<egui::Event>) -> Vec<egui::Event> {
    let mut accelerators = Vec::new();
    walk_accelerators(&bar.menus, &mut accelerators);
    let has_command_key = |name: &str| {
        accelerators
            .iter()
            .any(|chord| chord.cmd && !chord.shift && !chord.alt && chord.key == name)
    };
    events
        .into_iter()
        .filter(|event| match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => !accelerators.iter().any(|chord| {
                chord.cmd == modifiers.command
                    && chord.shift == modifiers.shift
                    && chord.alt == modifiers.alt
                    && (chord.key == key.name() || (chord.key == "," && *key == Key::Comma))
            }),
            Event::Copy => !has_command_key("C"),
            Event::Cut => !has_command_key("X"),
            Event::Paste(_) => !has_command_key("V"),
            _ => true,
        })
        .collect()
}

/// Call first in every viewport's pass: hand a queued text command to this viewport and note
/// whether its text field has the keyboard.
pub fn viewport_pass(ctx: &egui::Context) {
    let viewport = ctx.viewport_id();
    let queued: Vec<TextCommand> = ctx.data_mut(|data| {
        let key = Id::new(QUEUE_KEY);
        let queue = data
            .get_temp::<Vec<(ViewportId, TextCommand)>>(key)
            .unwrap_or_default();
        let mut mine = Vec::new();
        let mut rest = Vec::new();
        for (target, command) in queue {
            if target == viewport {
                mine.push(command);
            } else {
                rest.push((target, command));
            }
        }
        if rest.is_empty() {
            data.remove_temp::<Vec<(ViewportId, TextCommand)>>(key);
        } else {
            data.insert_temp(key, rest);
        }
        mine
    });
    for command in queued {
        match command {
            TextCommand::Undo => ctx.input_mut(|input| {
                input.events.push(Event::Key {
                    key: Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                });
            }),
            TextCommand::Redo => ctx.input_mut(|input| {
                input.events.push(Event::Key {
                    key: Key::Y,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                });
            }),
            TextCommand::Cut => ctx.send_viewport_cmd(ViewportCommand::RequestCut),
            TextCommand::Copy => ctx.send_viewport_cmd(ViewportCommand::RequestCopy),
            TextCommand::Paste => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
        }
    }
    if ctx.input(|input| input.viewport().focused) != Some(false) {
        let editing = ctx.text_edit_focused();
        ctx.data_mut(|data| {
            data.insert_temp(Id::new(FOCUS_KEY), (viewport, editing));
        });
    }
}

/// Whether the viewport that has the keyboard is editing text.
pub fn text_focus(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<(ViewportId, bool)>(Id::new(FOCUS_KEY)))
        .is_some_and(|(_, editing)| editing)
}

/// Send `command` to the focused text field, in whichever viewport it is.
pub fn queue_text_command(ctx: &egui::Context, command: TextCommand) {
    let target = ctx
        .data(|data| data.get_temp::<(ViewportId, bool)>(Id::new(FOCUS_KEY)))
        .map_or(ViewportId::ROOT, |(viewport, _)| viewport);
    ctx.data_mut(|data| {
        let key = Id::new(QUEUE_KEY);
        let mut queue = data
            .get_temp::<Vec<(ViewportId, TextCommand)>>(key)
            .unwrap_or_default();
        queue.push((target, command));
        data.insert_temp(key, queue);
    });
    ctx.request_repaint_of(target);
}

/// The in-window menu bar panel, left out when the system menu bar is installed
/// (`app_menu::installed`).
pub fn menu_panel(
    ui: &mut egui::Ui,
    state: &MenuState<'_>,
    toolbars: &mut ToolbarLayout,
) -> MenuOutcome {
    if app_menu::installed(ui.ctx()) {
        return MenuOutcome::default();
    }
    let mut outcome = MenuOutcome::default();
    egui::Panel::top("menu").show(ui, |ui| {
        outcome = chrome::menu_bar_with_toolbars(ui, state, toolbars);
    });
    outcome
}
