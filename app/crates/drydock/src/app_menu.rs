// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The macOS application menu, platform-free part: which items it has, their text and keys,
//! and the app `Action` each one does. The native menu itself (`app_menu_mac.rs`, macOS only)
//! only turns these entries into `muda` items and reports clicks back.
//!
//! Behavior: `docs/specs/m15-mac-app-menu.md`. Keep every signature; do not edit
//! `tests/mac_app_menu.rs`.

use crate::input::Action;
use eframe::egui;
use eframe::egui::Id;

const INSTALLED_KEY: &str = "drydock_app_menu_installed";

/// An item of the application menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppMenuItem {
    About,
    Settings,
    Hide,
    Quit,
}

/// One row of the application menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Item(AppMenuItem),
    Separator,
}

/// The rows, top to bottom. About, separator, Settings (only when `has_settings`, followed by
/// a separator), Hide, separator, Quit.
pub fn entries(has_settings: bool) -> Vec<Entry> {
    let mut rows = vec![Entry::Item(AppMenuItem::About), Entry::Separator];
    if has_settings {
        rows.push(Entry::Item(AppMenuItem::Settings));
        rows.push(Entry::Separator);
    }
    rows.push(Entry::Item(AppMenuItem::Hide));
    rows.push(Entry::Separator);
    rows.push(Entry::Item(AppMenuItem::Quit));
    rows
}

/// The item's text: `About Drydock`, `Settings…` (one ellipsis character), `Hide Drydock`,
/// `Quit Drydock`.
pub fn label(item: AppMenuItem) -> &'static str {
    match item {
        AppMenuItem::About => "About Drydock",
        AppMenuItem::Settings => "Settings\u{2026}",
        AppMenuItem::Hide => "Hide Drydock",
        AppMenuItem::Quit => "Quit Drydock",
    }
}

/// The item's shortcut, written the Linux way like the rest of the app (the menu shows it
/// through `shortcuts::shortcut_text(Os::Mac, ..)`): About none (empty), Settings `Ctrl+,`,
/// Hide `Ctrl+H`, Quit `Ctrl+Q`.
pub fn shortcut(item: AppMenuItem) -> &'static str {
    match item {
        AppMenuItem::About => "",
        AppMenuItem::Settings => "Ctrl+,",
        AppMenuItem::Hide => "Ctrl+H",
        AppMenuItem::Quit => "Ctrl+Q",
    }
}

/// What the app does when the item is chosen: About is `Action::About`, Settings is
/// `Action::CheckForUpdates` (the Updates window holds the only app-wide setting), Quit is
/// `Action::Exit`. Hide is done by the OS, so `None`.
pub fn action(item: AppMenuItem) -> Option<Action> {
    match item {
        AppMenuItem::About => Some(Action::About),
        AppMenuItem::Settings => Some(Action::CheckForUpdates),
        AppMenuItem::Hide => None,
        AppMenuItem::Quit => Some(Action::Exit),
    }
}

/// Whether the in-window menu bar shows its own copy of `item`: once the native app menu is
/// installed (which only happens on a Mac), About and Quit move to the app menu and are hidden
/// from the in-window menus (File > Exit, Help > About Drydock...). Not installed, and for the
/// other items: true.
pub fn show_in_window(installed: bool, item: AppMenuItem) -> bool {
    !installed || !matches!(item, AppMenuItem::About | AppMenuItem::Quit)
}

/// Record in this egui context that the native app menu is installed (the app does so after
/// `app_menu_mac::install` succeeds; tests call it directly). Default: not installed.
pub fn set_installed(ctx: &egui::Context, installed: bool) {
    ctx.data_mut(|data| data.insert_temp(Id::new(INSTALLED_KEY), installed));
}

/// Whether `set_installed(ctx, true)` was called.
pub fn installed(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<bool>(Id::new(INSTALLED_KEY))
            .unwrap_or(false)
    })
}
