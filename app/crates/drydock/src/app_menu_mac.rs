// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The native macOS application menu, built with `muda` (`docs/adr/011-macos-app-menu.md`).
//! Compiled on macOS only; nothing here decides what an item does (`app_menu.rs` does).
//! Checked by the macOS CI job, not on Linux.

use std::sync::{Arc, Mutex};

use crate::app_menu::{self, AppMenuItem, Entry};
use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

/// The installed menu and the ids of its items.
pub struct NativeAppMenu {
    _menu: Menu,
    _submenu: Submenu,
    chosen: Arc<Mutex<Vec<AppMenuItem>>>,
}

fn item_id(item: AppMenuItem) -> &'static str {
    match item {
        AppMenuItem::About => "drydock.about",
        AppMenuItem::Settings => "drydock.settings",
        AppMenuItem::Hide => "drydock.hide",
        AppMenuItem::Quit => "drydock.quit",
    }
}

fn item_from_id(id: &str) -> Option<AppMenuItem> {
    match id {
        "drydock.about" => Some(AppMenuItem::About),
        "drydock.settings" => Some(AppMenuItem::Settings),
        "drydock.hide" => Some(AppMenuItem::Hide),
        "drydock.quit" => Some(AppMenuItem::Quit),
        _ => None,
    }
}

fn accelerator(item: AppMenuItem) -> Option<Accelerator> {
    match item {
        AppMenuItem::About => None,
        AppMenuItem::Settings => Some(Accelerator::new(Some(Modifiers::SUPER), Code::Comma)),
        AppMenuItem::Hide => Some(Accelerator::new(Some(Modifiers::SUPER), Code::KeyH)),
        AppMenuItem::Quit => Some(Accelerator::new(Some(Modifiers::SUPER), Code::KeyQ)),
    }
}

/// Build the menu from `app_menu::entries(has_settings)`, make it the application's menu, and
/// arrange for `ctx.request_repaint()` when an item is chosen. `None` when it can't be
/// installed (the in-window menus then keep About and Exit).
pub fn install(ctx: &egui::Context, has_settings: bool) -> Option<NativeAppMenu> {
    let menu = Menu::new();
    let submenu = Submenu::new("Drydock", true);
    for entry in app_menu::entries(has_settings) {
        match entry {
            Entry::Separator => {
                let separator = PredefinedMenuItem::separator();
                submenu.append(&separator).ok()?;
            }
            Entry::Item(AppMenuItem::Hide) => {
                let hide = PredefinedMenuItem::hide(Some(app_menu::label(AppMenuItem::Hide)));
                submenu.append(&hide).ok()?;
            }
            Entry::Item(item) => {
                let menu_item = MenuItem::with_id(
                    item_id(item),
                    app_menu::label(item),
                    true,
                    accelerator(item),
                );
                submenu.append(&menu_item).ok()?;
            }
        }
    }
    menu.append(&submenu).ok()?;
    menu.init_for_nsapp();

    let chosen = Arc::new(Mutex::new(Vec::new()));
    let queue = Arc::clone(&chosen);
    let repaint_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(item) = item_from_id(event.id.as_ref())
            && let Ok(mut queue) = queue.lock()
        {
            queue.push(item);
        }
        repaint_ctx.request_repaint();
    }));

    Some(NativeAppMenu {
        _menu: menu,
        _submenu: submenu,
        chosen,
    })
}

impl NativeAppMenu {
    /// The items chosen since the last call, oldest first. Hide is handled by the OS and never
    /// appears.
    pub fn poll(&self) -> Vec<AppMenuItem> {
        self.chosen
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default()
    }
}
