// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The native macOS menu bar, built with `muda` (`docs/adr/011-macos-app-menu.md`).
//! Compiled on macOS only; nothing here decides what an item does (`native_menu.rs` does).
//! Checked by the macOS CI job, not on Linux.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::menu_model::MenuModel;
use crate::native_menu::{
    self, Change, Chord, NativeContext, NativeEntry, NativeMenu, NativeMenuBar, escape_ampersands,
};
use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

enum ItemHandle {
    Normal(MenuItem),
    Check(CheckMenuItem),
}

/// The installed menu and the ids of its items.
pub struct NativeAppMenu {
    _menu: Menu,
    chosen: Arc<Mutex<Vec<String>>>,
    bar: Option<NativeMenuBar>,
    items: HashMap<String, ItemHandle>,
    _help: Option<Submenu>,
}

struct BuiltMenu {
    menu: Menu,
    items: HashMap<String, ItemHandle>,
    help: Option<Submenu>,
}

fn accelerator(chord: &Chord) -> Option<Accelerator> {
    let key = match chord.key.as_str() {
        "," => Code::Comma,
        "A" => Code::KeyA,
        "B" => Code::KeyB,
        "C" => Code::KeyC,
        "D" => Code::KeyD,
        "E" => Code::KeyE,
        "F" => Code::KeyF,
        "G" => Code::KeyG,
        "H" => Code::KeyH,
        "I" => Code::KeyI,
        "J" => Code::KeyJ,
        "K" => Code::KeyK,
        "L" => Code::KeyL,
        "M" => Code::KeyM,
        "N" => Code::KeyN,
        "O" => Code::KeyO,
        "P" => Code::KeyP,
        "Q" => Code::KeyQ,
        "R" => Code::KeyR,
        "S" => Code::KeyS,
        "T" => Code::KeyT,
        "U" => Code::KeyU,
        "V" => Code::KeyV,
        "W" => Code::KeyW,
        "X" => Code::KeyX,
        "Y" => Code::KeyY,
        "Z" => Code::KeyZ,
        "F1" => Code::F1,
        "F2" => Code::F2,
        "F3" => Code::F3,
        "F4" => Code::F4,
        "F5" => Code::F5,
        "F6" => Code::F6,
        "F7" => Code::F7,
        "F8" => Code::F8,
        "F9" => Code::F9,
        "F10" => Code::F10,
        "F11" => Code::F11,
        "F12" => Code::F12,
        _ => return None,
    };
    let mut mods = Modifiers::empty();
    if chord.cmd {
        mods |= Modifiers::SUPER;
    }
    if chord.shift {
        mods |= Modifiers::SHIFT;
    }
    if chord.alt {
        mods |= Modifiers::ALT;
    }
    Some(Accelerator::new((!mods.is_empty()).then_some(mods), key))
}

fn build_submenu(spec: &NativeMenu, items: &mut HashMap<String, ItemHandle>) -> Option<Submenu> {
    let submenu = Submenu::with_id(spec.id.clone(), escape_ampersands(&spec.title), true);
    for entry in &spec.entries {
        match entry {
            NativeEntry::Separator => {
                let separator = PredefinedMenuItem::separator();
                submenu.append(&separator).ok()?;
            }
            NativeEntry::Hide(label) => {
                let hide = PredefinedMenuItem::hide(Some(escape_ampersands(label).as_str()));
                submenu.append(&hide).ok()?;
            }
            NativeEntry::Submenu(child) => {
                let built = build_submenu(child, items)?;
                submenu.append(&built).ok()?;
            }
            NativeEntry::Item(item) => {
                let accel = item.accelerator.as_ref().and_then(accelerator);
                if let Some(checked) = item.checked {
                    // The label stays unescaped: `muda` shows a new `CheckMenuItem`'s text as
                    // given, so doubling `&` here would make it show `&&`.
                    let check = CheckMenuItem::with_id(
                        item.id.clone(),
                        &item.label,
                        item.enabled,
                        checked,
                        accel,
                    );
                    submenu.append(&check).ok()?;
                    items.insert(item.id.clone(), ItemHandle::Check(check));
                } else {
                    let normal = MenuItem::with_id(
                        item.id.clone(),
                        escape_ampersands(&item.label),
                        item.enabled,
                        accel,
                    );
                    submenu.append(&normal).ok()?;
                    items.insert(item.id.clone(), ItemHandle::Normal(normal));
                }
            }
        }
    }
    Some(submenu)
}

fn build_menu(bar: &NativeMenuBar) -> Option<BuiltMenu> {
    let menu = Menu::new();
    let mut items = HashMap::new();
    let mut help = None;
    for spec in &bar.menus {
        let submenu = build_submenu(spec, &mut items)?;
        menu.append(&submenu).ok()?;
        if spec.id == "help" {
            help = Some(submenu);
        }
    }
    Some(BuiltMenu { menu, items, help })
}

fn checked_in_bar(bar: &NativeMenuBar, id: &str) -> Option<bool> {
    fn find(entries: &[NativeEntry], id: &str) -> Option<bool> {
        for entry in entries {
            match entry {
                NativeEntry::Item(item) if item.id == id => return item.checked,
                NativeEntry::Submenu(submenu) => {
                    if let Some(checked) = find(&submenu.entries, id) {
                        return Some(checked);
                    }
                }
                _ => {}
            }
        }
        None
    }
    bar.menus.iter().find_map(|menu| find(&menu.entries, id))
}

/// Build the application menu, make it the application's menu, and arrange for
/// `ctx.request_repaint()` when an item is chosen. `None` when it can't be installed (the
/// in-window menus then keep About and Exit).
pub fn install(ctx: &egui::Context, has_settings: bool) -> Option<NativeAppMenu> {
    let model = MenuModel { menus: Vec::new() };
    let bar = native_menu::native_menus(&model, has_settings, NativeContext::default());
    let BuiltMenu { menu, items, help } = build_menu(&bar)?;
    menu.init_for_nsapp();
    if let Some(help) = &help {
        help.set_as_help_menu_for_nsapp();
    }

    let chosen = Arc::new(Mutex::new(Vec::new()));
    let queue = Arc::clone(&chosen);
    let repaint_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Ok(mut queue) = queue.lock() {
            queue.push(event.id.0.clone());
        }
        repaint_ctx.request_repaint();
    }));

    Some(NativeAppMenu {
        _menu: menu,
        chosen,
        bar: Some(bar),
        items,
        _help: help,
    })
}

impl NativeAppMenu {
    /// Turn the system menu into `bar`: nothing for an equal bar, item updates in place when
    /// only labels, states or ticks changed, and a rebuild otherwise.
    pub fn sync(&mut self, bar: NativeMenuBar) {
        let Some(old) = &self.bar else {
            self.rebuild(bar);
            return;
        };
        match native_menu::changes(old, &bar) {
            Some(changes) if changes.is_empty() => {}
            Some(changes) => {
                self.apply_changes(&changes);
                self.bar = Some(bar);
            }
            None => self.rebuild(bar),
        }
    }

    fn apply_changes(&self, changes: &[Change]) {
        for change in changes {
            match self.items.get(&change.id) {
                Some(ItemHandle::Normal(item)) => {
                    item.set_text(escape_ampersands(&change.label));
                    item.set_enabled(change.enabled);
                }
                Some(ItemHandle::Check(item)) => {
                    item.set_text(escape_ampersands(&change.label));
                    item.set_enabled(change.enabled);
                    if let Some(checked) = change.checked {
                        item.set_checked(checked);
                    }
                }
                None => {}
            }
        }
    }

    fn rebuild(&mut self, bar: NativeMenuBar) {
        let Some(BuiltMenu { menu, items, help }) = build_menu(&bar) else {
            return;
        };
        menu.init_for_nsapp();
        if let Some(help) = &help {
            help.set_as_help_menu_for_nsapp();
        }
        self._menu = menu;
        self.items = items;
        self._help = help;
        self.bar = Some(bar);
    }

    /// The items chosen since the last call, oldest first. Hide is handled by the OS and never
    /// appears.
    pub fn poll(&self) -> Vec<String> {
        let ids = self
            .chosen
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default();
        if let Some(bar) = &self.bar {
            for id in &ids {
                if let Some(ItemHandle::Check(item)) = self.items.get(id)
                    && let Some(checked) = checked_in_bar(bar, id)
                {
                    item.set_checked(checked);
                }
            }
        }
        ids
    }
}
