// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The whole menu bar as the macOS system menu shows it, platform-free: built from
//! `menu_model`, gated by what the app is doing. `app_menu_mac.rs` (macOS only) turns it into
//! `muda` items and reports clicks; everything it decides is here and tested on Linux.
//!
//! Behavior: `docs/specs/m19-mac-menu-bar.md`. Keep every public signature; do not edit
//! `tests/native_menu.rs`.

use crate::chrome::{MenuOutcome, MenuState};
use crate::menu_model::{MenuCommand, MenuModel};
use crate::toolbars::ToolbarLayout;
use eframe::egui;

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
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// The key equivalent for a shortcut written the Linux way, or `None` when the menu must not
/// claim the key.
pub fn chord(shortcut: &str) -> Option<Chord> {
    let _ = shortcut;
    None
}

/// The system menu bar: the application menu, then the model's menus.
pub fn native_menus(model: &MenuModel, has_settings: bool, context: NativeContext) -> NativeMenuBar {
    let _ = (model, has_settings, context);
    NativeMenuBar { menus: Vec::new() }
}

/// What choosing the item `id` does now.
pub fn choose(id: &str, model: &MenuModel, has_settings: bool, context: NativeContext) -> Choice {
    let _ = (id, model, has_settings, context);
    Choice::Nothing
}

/// The items to update in place to turn `old` into `new`; `None` when the menus must be rebuilt.
pub fn changes(old: &NativeMenuBar, new: &NativeMenuBar) -> Option<Vec<Change>> {
    let _ = (old, new);
    None
}

/// `events` without those that are a key equivalent of `bar` (the system menu runs them).
pub fn unowned_events(bar: &NativeMenuBar, events: Vec<egui::Event>) -> Vec<egui::Event> {
    let _ = bar;
    events
}

/// Call first in every viewport's pass: hand a queued text command to this viewport and note
/// whether its text field has the keyboard.
pub fn viewport_pass(ctx: &egui::Context) {
    let _ = ctx;
}

/// Whether the viewport that has the keyboard is editing text.
pub fn text_focus(ctx: &egui::Context) -> bool {
    let _ = ctx;
    false
}

/// Send `command` to the focused text field, in whichever viewport it is.
pub fn queue_text_command(ctx: &egui::Context, command: TextCommand) {
    let _ = (ctx, command);
}

/// The in-window menu bar panel, left out when the system menu bar is installed
/// (`app_menu::installed`).
pub fn menu_panel(
    ui: &mut egui::Ui,
    state: &MenuState<'_>,
    toolbars: &mut ToolbarLayout,
) -> MenuOutcome {
    let _ = (ui, state, toolbars);
    MenuOutcome::default()
}
