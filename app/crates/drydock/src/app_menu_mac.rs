// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The native macOS application menu, built with `muda` (`docs/adr/011-macos-app-menu.md`).
//! Compiled on macOS only; nothing here decides what an item does (`app_menu.rs` does).
//! Checked by the macOS CI job, not on Linux.

use crate::app_menu::AppMenuItem;
use eframe::egui;

/// The installed menu and the ids of its items.
pub struct NativeAppMenu {}

/// Build the menu from `app_menu::entries(has_settings)`, make it the application's menu, and
/// arrange for `ctx.request_repaint()` when an item is chosen. `None` when it can't be
/// installed (the in-window menus then keep About and Exit).
pub fn install(_ctx: &egui::Context, _has_settings: bool) -> Option<NativeAppMenu> {
    unimplemented!("m15-mac-app-menu")
}

impl NativeAppMenu {
    /// The items chosen since the last call, oldest first. Hide is handled by the OS and never
    /// appears.
    pub fn poll(&self) -> Vec<AppMenuItem> {
        unimplemented!("m15-mac-app-menu")
    }
}
