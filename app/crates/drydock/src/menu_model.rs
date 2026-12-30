// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The menus described as data: every menu, submenu, separator and item with its label,
//! shortcut, state and effect. The in-window menu bar (`menubar.rs`) is drawn from this.
//! Nothing here draws or reads the egui context.
//!
//! Behavior: `docs/specs/m19-menu-model.md`. Keep every public signature; do not edit
//! `tests/menu_model.rs`.

use crate::icons::Icon;
use crate::input::Action;
use crate::menubar::{MenuOutcome, MenuState};
use crate::toolbars::ToolbarLayout;

/// The facts about where the app runs that change which items the menus hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuPlatform {
    /// The native macOS application menu is installed (`app_menu::installed`).
    pub app_menu_installed: bool,
    /// Updating is offered (`update_ui::supported`).
    pub updates_supported: bool,
}

/// The whole menu bar, left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuModel {
    pub menus: Vec<Menu>,
}

/// A menu of the bar, or a submenu.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub id: String,
    pub title: String,
    pub entries: Vec<MenuEntry>,
}

/// One row of a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
    Submenu(Menu),
}

/// A row that can be chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    /// Stable name of the item, unique in the model.
    pub id: String,
    pub label: String,
    /// Written the Linux way (`shortcuts::shortcut_text` shows it for the OS); empty for none.
    pub shortcut: &'static str,
    pub enabled: bool,
    /// `Some` for an item that shows a tick while true.
    pub checked: Option<bool>,
    pub icon: Option<Icon>,
    /// Tooltip text.
    pub hover: Option<String>,
    pub command: MenuCommand,
}

/// What choosing an item does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuCommand {
    Action(Action),
    /// Show or hide the toolbar with this index.
    ToggleToolbar(usize),
    CustomizeToolbars,
    ResetToolbars,
}

/// The menus for `state`. View > Toolbars is present only with `toolbars`.
pub fn menu_model(
    state: &MenuState<'_>,
    toolbars: Option<&ToolbarLayout>,
    platform: MenuPlatform,
) -> MenuModel {
    let _ = (state, toolbars, platform);
    MenuModel { menus: Vec::new() }
}

/// The rows of View > Toolbars for `layout`.
pub fn toolbar_entries(layout: &ToolbarLayout) -> Vec<MenuEntry> {
    let _ = layout;
    Vec::new()
}

/// Carry out `command` as far as the menus can and say what is left for the app.
pub fn apply(command: MenuCommand, toolbars: Option<&mut ToolbarLayout>) -> MenuOutcome {
    let _ = (command, toolbars);
    MenuOutcome::default()
}

impl MenuModel {
    /// The item named `id`, in any menu or submenu.
    pub fn item(&self, id: &str) -> Option<&MenuItem> {
        let _ = id;
        None
    }

    /// Choose the item named `id`, as a click on its row would. An unknown or disabled item
    /// does nothing.
    pub fn choose(&self, id: &str, toolbars: Option<&mut ToolbarLayout>) -> MenuOutcome {
        let _ = (id, toolbars);
        MenuOutcome::default()
    }
}
