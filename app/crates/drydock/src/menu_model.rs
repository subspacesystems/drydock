// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The menus described as data: every menu, submenu, separator and item with its label,
//! shortcut, state and effect. The in-window menu bar (`menubar.rs`) is drawn from this.
//! Nothing here draws or reads the egui context.
//!
//! Behavior: `docs/specs/m19-menu-model.md`. Keep every public signature; do not edit
//! `tests/menu_model.rs`.

use crate::app_menu::{AppMenuItem, show_in_window};
use crate::chrome::{TOOL_BUTTONS, TOOL_GROUPS, tool_shortcut};
use crate::dock::PanelId;
use crate::icons::Icon;
use crate::input::{Action, EditKey, Tool};
use crate::menubar::{MenuOutcome, MenuState, recent_labels};
use crate::mesh_export::ExportFormat;
use crate::toolbars::{ToolbarLayout, tool_key};
use drydock_view::StandardView;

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

#[allow(clippy::too_many_arguments)]
fn row(
    id: impl Into<String>,
    label: impl Into<String>,
    shortcut: &'static str,
    enabled: bool,
    checked: Option<bool>,
    icon: Option<Icon>,
    hover: Option<String>,
    command: MenuCommand,
) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        id: id.into(),
        label: label.into(),
        shortcut,
        enabled,
        checked,
        icon,
        hover,
        command,
    })
}

fn action(
    id: &str,
    label: impl Into<String>,
    shortcut: &'static str,
    enabled: bool,
    action: Action,
) -> MenuEntry {
    row(
        id,
        label,
        shortcut,
        enabled,
        None,
        None,
        None,
        MenuCommand::Action(action),
    )
}

/// The menus for `state`. View > Toolbars is present only with `toolbars`.
pub fn menu_model(
    state: &MenuState<'_>,
    toolbars: Option<&ToolbarLayout>,
    platform: MenuPlatform,
) -> MenuModel {
    let file = {
        let mut entries = vec![
            action("file.new", "New", "Ctrl+N", true, Action::New),
            action("file.open", "Open...", "Ctrl+O", true, Action::Open),
            action("file.import", "Import...", "", true, Action::Import),
            action(
                "file.library",
                "Library...",
                "Ctrl+Shift+L",
                true,
                Action::Library,
            ),
            MenuEntry::Separator,
        ];
        for format in [ExportFormat::ThreeMf, ExportFormat::Stl] {
            entries.push(action(
                &format!("file.export_{}", format.extension()),
                format!("Export {}...", format.label()),
                "",
                state.can_export,
                Action::ExportMesh(format),
            ));
        }
        entries.push(MenuEntry::Separator);
        entries.push(action("file.save", "Save", "Ctrl+S", true, Action::Save));
        entries.push(action(
            "file.save_as",
            "Save As...",
            "Ctrl+Shift+S",
            true,
            Action::SaveAs,
        ));
        if !state.recent.is_empty() {
            entries.push(MenuEntry::Separator);
            for (index, (path, label)) in state
                .recent
                .iter()
                .zip(recent_labels(state.recent))
                .enumerate()
            {
                entries.push(row(
                    format!("file.recent.{index}"),
                    label,
                    "",
                    true,
                    None,
                    None,
                    Some(path.display().to_string()),
                    MenuCommand::Action(Action::OpenRecent(index)),
                ));
            }
        }
        if show_in_window(platform.app_menu_installed, AppMenuItem::Quit) {
            entries.push(MenuEntry::Separator);
            entries.push(action("file.exit", "Exit", "", true, Action::Exit));
        }
        Menu {
            id: "file".to_owned(),
            title: "File".to_owned(),
            entries,
        }
    };

    let edit = {
        let undo = match state.undo {
            Some(label) => format!("Undo {label}"),
            None => "Undo".to_owned(),
        };
        let redo = match state.redo {
            Some(label) => format!("Redo {label}"),
            None => "Redo".to_owned(),
        };
        let entries = vec![
            action(
                "edit.undo",
                undo,
                "Ctrl+Z",
                state.undo.is_some(),
                Action::Edit(EditKey::Undo),
            ),
            action(
                "edit.redo",
                redo,
                "Ctrl+Y",
                state.redo.is_some(),
                Action::Edit(EditKey::Redo),
            ),
            MenuEntry::Separator,
            action(
                "edit.cut",
                "Cut",
                "Ctrl+X",
                state.has_selection,
                Action::Cut,
            ),
            action(
                "edit.copy",
                "Copy",
                "Ctrl+C",
                state.has_selection,
                Action::Copy,
            ),
            action(
                "edit.paste",
                "Paste",
                "Ctrl+V",
                state.has_clipboard,
                Action::Paste,
            ),
            MenuEntry::Separator,
            action(
                "edit.erase",
                "Erase",
                "Delete",
                state.has_selection,
                Action::Erase,
            ),
            MenuEntry::Separator,
            action(
                "edit.make_component",
                "Make Component...",
                "",
                state.has_selection,
                Action::MakeComponent,
            ),
            action(
                "edit.make_group",
                "Make Group...",
                "",
                state.has_selection,
                Action::MakeGroup,
            ),
            action(
                "edit.explode",
                "Explode",
                "",
                state.can_explode,
                Action::Explode,
            ),
            MenuEntry::Separator,
            action(
                "edit.flip_red",
                "Flip Along Red",
                "",
                state.has_selection,
                Action::Flip(0),
            ),
            action(
                "edit.flip_green",
                "Flip Along Green",
                "",
                state.has_selection,
                Action::Flip(1),
            ),
            action(
                "edit.flip_blue",
                "Flip Along Blue",
                "",
                state.has_selection,
                Action::Flip(2),
            ),
        ];
        Menu {
            id: "edit".to_owned(),
            title: "Edit".to_owned(),
            entries,
        }
    };

    let view = {
        let projection = if state.parallel {
            "Switch to Perspective"
        } else {
            "Switch to Parallel Projection"
        };
        let mut entries = vec![
            action(
                "view.projection",
                projection,
                "Shift+P",
                true,
                Action::ToggleProjection,
            ),
            action(
                "view.zoom_extents",
                "Zoom Extents",
                "Shift+Z",
                true,
                Action::ZoomExtents,
            ),
            MenuEntry::Separator,
        ];
        for (id, label, shortcut, view) in [
            ("view.iso", "Iso", "F2", StandardView::Iso),
            ("view.top", "Top", "F3", StandardView::Top),
            ("view.front", "Front", "F4", StandardView::Front),
            ("view.right", "Right", "F5", StandardView::Right),
            ("view.back", "Back", "F6", StandardView::Back),
            ("view.left", "Left", "F7", StandardView::Left),
            ("view.bottom", "Bottom", "F8", StandardView::Bottom),
        ] {
            entries.push(action(id, label, shortcut, true, Action::View(view)));
        }
        entries.push(MenuEntry::Separator);
        let hide_rest = if state.hide_rest {
            "Show Rest of Model"
        } else {
            "Hide Rest of Model"
        };
        entries.push(action(
            "view.hide_rest",
            hide_rest,
            "",
            true,
            Action::ToggleHideRest,
        ));
        entries.push(MenuEntry::Separator);
        entries.push(row(
            "view.axes",
            "Axes",
            "",
            true,
            Some(state.axes),
            None,
            None,
            MenuCommand::Action(Action::ToggleAxes),
        ));
        entries.push(row(
            "view.overhangs",
            "Overhangs",
            "",
            true,
            Some(state.overhangs),
            None,
            None,
            MenuCommand::Action(Action::ToggleOverhangs),
        ));
        entries.push(MenuEntry::Separator);
        for (open, id, label, action) in [
            (
                state.entity_info,
                "view.entity_info",
                "Entity Info",
                Action::TogglePanel(PanelId::EntityInfo),
            ),
            (
                state.materials,
                "view.materials",
                "Materials",
                Action::TogglePanel(PanelId::Materials),
            ),
            (
                state.components,
                "view.components",
                "Components",
                Action::TogglePanel(PanelId::Components),
            ),
            (
                state.tags,
                "view.tags",
                "Tags",
                Action::TogglePanel(PanelId::Tags),
            ),
            (
                state.shadows,
                "view.shadows",
                "Shadows",
                Action::ToggleShadows,
            ),
            (
                state.texture_position,
                "view.texture_position",
                "Texture Position",
                Action::TogglePanel(PanelId::TexturePosition),
            ),
        ] {
            entries.push(row(
                id,
                label,
                "",
                true,
                Some(open),
                None,
                None,
                MenuCommand::Action(action),
            ));
        }
        if let Some(layout) = toolbars {
            entries.push(MenuEntry::Separator);
            entries.push(MenuEntry::Submenu(Menu {
                id: "view.toolbars".to_owned(),
                title: "Toolbars".to_owned(),
                entries: toolbar_entries(layout),
            }));
        }
        entries.push(action(
            "view.reset_panels",
            "Reset Panels...",
            "",
            true,
            Action::ResetPanels,
        ));
        entries.push(MenuEntry::Separator);
        entries.push(action(
            "view.model_info",
            "Model Info...",
            "",
            true,
            Action::ModelInfo,
        ));
        Menu {
            id: "view".to_owned(),
            title: "View".to_owned(),
            entries,
        }
    };

    let tools = {
        let mut entries = Vec::new();
        for (group_index, group) in TOOL_GROUPS.iter().enumerate() {
            if group_index > 0 {
                entries.push(MenuEntry::Separator);
            }
            for tool in *group {
                if *tool == Tool::Library {
                    continue;
                }
                let label = TOOL_BUTTONS
                    .iter()
                    .find(|(button, _)| button == tool)
                    .map(|(_, label)| *label)
                    .unwrap_or("");
                entries.push(row(
                    format!("tools.{}", tool_key(*tool)),
                    label,
                    tool_shortcut(*tool),
                    true,
                    Some(state.tool == *tool),
                    Some(Icon::Tool(*tool)),
                    None,
                    MenuCommand::Action(Action::SelectTool(*tool)),
                ));
            }
        }
        entries.push(MenuEntry::Separator);
        entries.push(action(
            "tools.text_3d",
            "3D Text...",
            "",
            state.can_text,
            Action::Text3d,
        ));
        Menu {
            id: "tools".to_owned(),
            title: "Tools".to_owned(),
            entries,
        }
    };

    let make = {
        let entries = vec![
            action("make.stock", "Stock...", "", true, Action::Stock),
            action("make.cut_list", "Cut List...", "", true, Action::CutList),
            action(
                "make.print_setup",
                "Print Setup...",
                "",
                true,
                Action::PrintSetup,
            ),
            MenuEntry::Separator,
            row(
                "make.fit_check",
                "Fit Check",
                "",
                state.can_fit_check || state.fit_check,
                Some(state.fit_check),
                None,
                None,
                MenuCommand::Action(Action::FitCheck),
            ),
            action(
                "make.grow",
                "Grow by Clearance",
                "",
                state.can_offset,
                Action::GrowByClearance,
            ),
            action(
                "make.shrink",
                "Shrink by Clearance",
                "",
                state.can_offset,
                Action::ShrinkByClearance,
            ),
        ];
        Menu {
            id: "make".to_owned(),
            title: "Make".to_owned(),
            entries,
        }
    };

    let help = {
        let mut entries = vec![action(
            "help.user_guide",
            "User Guide",
            "F1",
            true,
            Action::UserGuide,
        )];
        if platform.updates_supported {
            let label = if state.update_channel {
                "Check for Updates..."
            } else {
                "Check for Updates... (not set up)"
            };
            entries.push(action(
                "help.check_updates",
                label,
                "",
                state.update_channel,
                Action::CheckForUpdates,
            ));
        }
        if show_in_window(platform.app_menu_installed, AppMenuItem::About) {
            entries.push(action(
                "help.about",
                "About Drydock...",
                "",
                true,
                Action::About,
            ));
        }
        Menu {
            id: "help".to_owned(),
            title: "Help".to_owned(),
            entries,
        }
    };

    MenuModel {
        menus: vec![file, edit, view, tools, make, help],
    }
}

/// The rows of View > Toolbars for `layout`.
pub fn toolbar_entries(layout: &ToolbarLayout) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for (index, toolbar) in layout.toolbars().iter().enumerate() {
        entries.push(row(
            format!("view.toolbars.{index}"),
            toolbar.name.clone(),
            "",
            true,
            Some(toolbar.visible),
            None,
            None,
            MenuCommand::ToggleToolbar(index),
        ));
    }
    entries.push(MenuEntry::Separator);
    entries.push(row(
        "view.toolbars.customize",
        "Customize...",
        "",
        true,
        None,
        None,
        None,
        MenuCommand::CustomizeToolbars,
    ));
    entries.push(row(
        "view.toolbars.reset",
        "Reset Toolbars...",
        "",
        true,
        None,
        None,
        None,
        MenuCommand::ResetToolbars,
    ));
    entries
}

/// Carry out `command` as far as the menus can and say what is left for the app.
pub fn apply(command: MenuCommand, toolbars: Option<&mut ToolbarLayout>) -> MenuOutcome {
    match command {
        MenuCommand::Action(action) => MenuOutcome {
            action: Some(action),
            ..MenuOutcome::default()
        },
        MenuCommand::ToggleToolbar(index) => {
            if let Some(layout) = toolbars
                && let Some(toolbar) = layout.toolbars().get(index)
            {
                let visible = toolbar.visible;
                layout.set_visible(index, !visible);
                return MenuOutcome {
                    toolbars_changed: true,
                    ..MenuOutcome::default()
                };
            }
            MenuOutcome::default()
        }
        MenuCommand::CustomizeToolbars => MenuOutcome {
            customize_toolbars: true,
            ..MenuOutcome::default()
        },
        MenuCommand::ResetToolbars => MenuOutcome {
            reset_toolbars: true,
            ..MenuOutcome::default()
        },
    }
}

impl MenuModel {
    /// The item named `id`, in any menu or submenu.
    pub fn item(&self, id: &str) -> Option<&MenuItem> {
        fn find<'a>(entries: &'a [MenuEntry], id: &str) -> Option<&'a MenuItem> {
            for entry in entries {
                match entry {
                    MenuEntry::Item(item) if item.id == id => return Some(item),
                    MenuEntry::Submenu(menu) => {
                        if let Some(found) = find(&menu.entries, id) {
                            return Some(found);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        self.menus.iter().find_map(|menu| find(&menu.entries, id))
    }

    /// Choose the item named `id`, as a click on its row would. An unknown or disabled item
    /// does nothing.
    pub fn choose(&self, id: &str, toolbars: Option<&mut ToolbarLayout>) -> MenuOutcome {
        match self.item(id) {
            Some(item) if item.enabled => apply(item.command, toolbars),
            _ => MenuOutcome::default(),
        }
    }
}
