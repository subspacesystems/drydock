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
pub fn entries(_has_settings: bool) -> Vec<Entry> {
    unimplemented!("m15-mac-app-menu")
}

/// The item's text: `About Drydock`, `Settings…` (one ellipsis character), `Hide Drydock`,
/// `Quit Drydock`.
pub fn label(_item: AppMenuItem) -> &'static str {
    unimplemented!("m15-mac-app-menu")
}

/// The item's shortcut, written the Linux way like the rest of the app (the menu shows it
/// through `shortcuts::shortcut_text(Os::Mac, ..)`): About none (empty), Settings `Ctrl+,`,
/// Hide `Ctrl+H`, Quit `Ctrl+Q`.
pub fn shortcut(_item: AppMenuItem) -> &'static str {
    unimplemented!("m15-mac-app-menu")
}

/// What the app does when the item is chosen: About is `Action::About`, Settings is
/// `Action::CheckForUpdates` (the Updates window holds the only app-wide setting), Quit is
/// `Action::Exit`. Hide is done by the OS, so `None`.
pub fn action(_item: AppMenuItem) -> Option<Action> {
    unimplemented!("m15-mac-app-menu")
}

/// Whether the in-window menu bar shows its own copy of `item`: once the native app menu is
/// installed (which only happens on a Mac), About and Quit move to the app menu and are hidden
/// from the in-window menus (File > Exit, Help > About Drydock...). Not installed, and for the
/// other items: true.
pub fn show_in_window(_installed: bool, _item: AppMenuItem) -> bool {
    unimplemented!("m15-mac-app-menu")
}

/// Record in this egui context that the native app menu is installed (the app does so after
/// `app_menu_mac::install` succeeds; tests call it directly). Default: not installed.
pub fn set_installed(_ctx: &egui::Context, _installed: bool) {
    unimplemented!("m15-mac-app-menu")
}

/// Whether `set_installed(ctx, true)` was called.
pub fn installed(_ctx: &egui::Context) -> bool {
    unimplemented!("m15-mac-app-menu")
}
