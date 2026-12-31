// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The menu bar and its rows: the bar itself, the File, Edit, View, Tools, Make and Help menus
//! and the menu rows (icon, label, shortcut, check mark).

use crate::icons::Icon;
use crate::input::{Action, Tool};
use crate::menu_model::{self, Menu, MenuCommand, MenuEntry, MenuItem, MenuModel, MenuPlatform};
use crate::menu_popup::{
    IN_SUBMENU, MENU_BAR_BOTTOM, MENU_LABELS, MENU_STEP, MENU_STEP_FOCUS, ROOT_INNER,
    clear_submenu, close_menus_from_root, menu_popup_title, open_menu, open_submenu, set_open_menu,
    submenu_button, top_menu,
};
use crate::popup::popup_mode_in;
use crate::toolbars::ToolbarLayout;
use eframe::egui::{
    Align2, Id, Label, Rect, Response, RichText, Sense, Shape, Stroke, TextStyle, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};
use std::path::PathBuf;

/// What the menus need to know about the editor.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuState<'a> {
    /// Label of the step Undo would undo, if any.
    pub undo: Option<&'a str>,
    /// Label of the step Redo would redo, if any.
    pub redo: Option<&'a str>,
    /// The camera is in parallel projection.
    pub parallel: bool,
    /// Something is selected (Flip, Erase, Cut and Copy need it).
    pub has_selection: bool,
    /// The clipboard holds something (Paste needs it).
    pub has_clipboard: bool,
    /// Exactly one group or component is selected (Explode needs it).
    pub can_explode: bool,
    /// The rest of the model is hidden while editing inside an instance (the View menu
    /// item offers the opposite).
    pub hide_rest: bool,
    /// The axes are shown (the View menu's Axes item is checked; `docs/specs/m4-ui-axes.md`).
    pub axes: bool,
    /// Overhanging faces are tinted (the View menu's Overhangs item is checked;
    /// `docs/specs/m7-overhang.md`).
    pub overhangs: bool,
    /// A fit check is showing (the Make menu's Fit Check item is checked;
    /// `docs/specs/m7-clearance-ui.md`).
    pub fit_check: bool,
    /// Exactly two groups or components are selected (Fit Check needs it).
    pub can_fit_check: bool,
    /// The selection holds at least one group or component (Grow by Clearance and Shrink by
    /// Clearance need it; `docs/specs/m7-clearance-offset-ui.md`).
    pub can_offset: bool,
    /// A model is open (the Tools menu's 3D Text... item needs it;
    /// `docs/specs/m7-text-3d-ui.md`).
    pub can_text: bool,
    /// The model holds at least one group or component (Export 3MF... and Export STL...
    /// need it; `docs/specs/m7-export-ui.md`).
    pub can_export: bool,
    /// The build has an update channel (Help > Check for Updates is enabled; the item itself
    /// is shown only where `update_ui::supported()`; `docs/specs/m13-update-ui.md`).
    pub update_channel: bool,
    /// The Shadows window is showing (the View menu's Shadows item is checked;
    /// `docs/specs/m5-app-shadows-ui.md`).
    pub shadows: bool,
    /// The Entity Info panel is open (View menu; `docs/specs/m6-dock-ui.md`).
    pub entity_info: bool,
    /// The Materials panel is open (View menu; `docs/specs/m6-dock-ui.md`).
    pub materials: bool,
    /// The Components panel is open (View menu; `docs/specs/m6-dock-ui.md`).
    pub components: bool,
    /// The Texture Position panel is open (View menu; `docs/specs/m6-texture-panel.md`).
    pub texture_position: bool,
    /// The Tags panel is open.
    pub tags: bool,
    /// The File menu's recent files, most recent first (`docs/specs/m4-ui-menus.md`).
    pub recent: &'a [PathBuf],
    /// The current tool (checked in the Tools menu).
    pub tool: Tool,
}

/// The File menu's text for each recent file, in list order (`docs/specs/m4-ui-menus.md`).
pub fn recent_labels(paths: &[PathBuf]) -> Vec<String> {
    let names: Vec<String> = paths
        .iter()
        .map(|path| match path.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => path.display().to_string(),
        })
        .collect();
    paths
        .iter()
        .zip(&names)
        .enumerate()
        .map(|(index, (path, name))| {
            let mut label = format!("{}  {name}", index + 1);
            if names.iter().filter(|other| *other == name).count() > 1
                && let Some(folder) = path
                    .parent()
                    .and_then(|parent| parent.file_name())
                    .map(|folder| folder.to_string_lossy())
            {
                label.push_str(&format!(" ({folder})"));
            }
            label
        })
        .collect()
}

/// Where the parts of one menu row go (`docs/specs/m6-menus.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemLayout {
    /// The icon's square, if the row has an icon.
    pub icon: Option<Rect>,
    /// Left edge of the label text.
    pub label_left: f32,
    /// The shortcut text's box, right-aligned in the row.
    pub shortcut: Rect,
}

/// Lay out a menu row of `row` for a shortcut text `shortcut_width` wide.
pub fn menu_item_layout(row: Rect, has_icon: bool, shortcut_width: f32) -> ItemLayout {
    let icon = has_icon.then(|| {
        Rect::from_center_size(
            pos2(row.left() + 4.0 + 8.0, row.center().y),
            vec2(16.0, 16.0),
        )
    });
    let label_left = row.left() + 26.0;
    let shortcut = Rect::from_min_size(
        pos2(row.right() - 6.0 - shortcut_width, row.top()),
        vec2(shortcut_width, row.height()),
    );
    ItemLayout {
        icon,
        label_left,
        shortcut,
    }
}

/// One menu row: optional icon, `label`, and `shortcut` right-aligned (empty for none).
pub fn menu_item(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    shortcut: &str,
    selected: bool,
) -> Response {
    let font_id = TextStyle::Body.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let shortcut = crate::shortcuts::shortcut_text(crate::shortcuts::os(ui.ctx()), shortcut);
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), text_color);
    let shortcut_galley = (!shortcut.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(shortcut.clone(), font_id.clone(), text_color)
    });
    let shortcut_width = shortcut_galley
        .as_ref()
        .map_or(0.0, |galley| galley.size().x);
    let row_height = ui
        .spacing()
        .interact_size
        .y
        .max(label_galley.size().y)
        .max(
            shortcut_galley
                .as_ref()
                .map_or(0.0, |galley| galley.size().y),
        )
        .max(if icon.is_some() { 16.0 } else { 0.0 });
    let mut needed = 26.0 + label_galley.size().x + 6.0;
    if !shortcut.is_empty() {
        needed += 24.0 + shortcut_width;
    }
    let width = if ui.is_sizing_pass() {
        needed
    } else {
        ui.available_width().max(needed)
    };
    let (row, response) = ui.allocate_exact_size(vec2(width, row_height), Sense::click());

    let layout = menu_item_layout(row, icon.is_some(), shortcut_width);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, enabled, selected, label));
    if crate::shortcuts::os(ui.ctx()) == crate::look::Os::Mac {
        let label_rect = Rect::from_min_size(
            pos2(
                layout.label_left,
                row.center().y - label_galley.size().y / 2.0,
            ),
            label_galley.size(),
        );
        let bounds = eframe::egui::accesskit::Rect {
            x0: label_rect.min.x.into(),
            y0: label_rect.min.y.into(),
            x1: label_rect.max.x.into(),
            y1: label_rect.max.y.into(),
        };
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_bounds(bounds));
    }

    let visuals = ui.style().interact_selectable(&response, selected);
    let painter = ui.painter().clone();
    if response.hovered() {
        painter.rect_filled(row, 4.0, visuals.weak_bg_fill);
    }
    let color = visuals.fg_stroke.color;
    if let (Some(icon), Some(icon_rect)) = (icon, layout.icon) {
        if selected {
            let box_rect = icon_rect.expand(3.0);
            painter.rect(
                box_rect,
                3.0,
                ui.visuals().selection.bg_fill,
                Stroke::new(1.0, ui.visuals().selection.stroke.color),
                eframe::egui::StrokeKind::Inside,
            );
        }
        crate::icons::paint(&painter, icon_rect, icon, color);
    }
    painter.text(
        pos2(layout.label_left, row.center().y),
        Align2::LEFT_CENTER,
        label,
        font_id.clone(),
        color,
    );
    if let Some(galley) = shortcut_galley {
        let rect = Rect::from_min_size(
            pos2(
                layout.shortcut.right() - galley.size().x,
                layout.shortcut.center().y - galley.size().y / 2.0,
            ),
            galley.size(),
        );
        ui.place(
            rect,
            Label::new(RichText::new(&shortcut).font(font_id)).selectable(false),
        );
    }
    response
}

/// A menu row that shows or hides something: a check mark in the icon column while
/// `checked`, no row highlight for it (`docs/specs/m6-menus-2.md`).
pub fn menu_check_item(ui: &mut Ui, label: &str, checked: bool) -> Response {
    let font_id = TextStyle::Body.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), text_color);
    let row_height = ui.spacing().interact_size.y.max(label_galley.size().y);
    let needed = 26.0 + label_galley.size().x + 6.0;
    let width = if ui.is_sizing_pass() {
        needed
    } else {
        ui.available_width().max(needed)
    };
    let (row, response) = ui.allocate_exact_size(vec2(width, row_height), Sense::click());

    let layout = menu_item_layout(row, true, 0.0);
    let enabled = ui.is_enabled();
    let in_submenu = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(Id::new(IN_SUBMENU)).unwrap_or(false));
    let role = if open_submenu(ui.ctx()).is_some() && !in_submenu {
        WidgetType::Button
    } else {
        WidgetType::Checkbox
    };
    response.widget_info(|| WidgetInfo::selected(role, enabled, checked, label));

    let visuals = ui.style().interact(&response);
    let painter = ui.painter().clone();
    if response.hovered() {
        painter.rect_filled(row, 4.0, visuals.weak_bg_fill);
    }
    let color = visuals.fg_stroke.color;
    if checked && let Some(icon) = layout.icon {
        let p1 = pos2(icon.left() + 3.5, icon.center().y);
        let p2 = pos2(icon.left() + 6.5, icon.center().y + 3.0);
        let p3 = pos2(icon.right() - 3.0, icon.center().y - 3.0);
        painter.add(Shape::line(vec![p1, p2, p3], Stroke::new(1.8, color)));
    }
    painter.text(
        pos2(layout.label_left, row.center().y),
        Align2::LEFT_CENTER,
        label,
        font_id,
        color,
    );
    response
}

/// Draw one model row following the menu drawing rules.
pub(crate) fn draw_menu_item(ui: &mut Ui, item: &MenuItem) -> Response {
    let draw = |ui: &mut Ui| {
        let response = if let Some(icon) = item.icon {
            menu_item(
                ui,
                Some(icon),
                &item.label,
                item.shortcut,
                item.checked == Some(true),
            )
        } else if let Some(checked) = item.checked {
            menu_check_item(ui, &item.label, checked)
        } else {
            menu_item(ui, None, &item.label, item.shortcut, false)
        };
        if let Some(hover) = &item.hover {
            response.on_hover_text(hover)
        } else {
            response
        }
    };
    if item.enabled {
        draw(ui)
    } else {
        ui.add_enabled_ui(false, draw).inner
    }
}

fn merge_outcome(outcome: &mut MenuOutcome, result: MenuOutcome) {
    if result.action.is_some() {
        outcome.action = result.action;
    }
    outcome.toolbars_changed |= result.toolbars_changed;
    outcome.customize_toolbars |= result.customize_toolbars;
    outcome.reset_toolbars |= result.reset_toolbars;
}

fn draw_entries(
    ui: &mut Ui,
    entries: &[MenuEntry],
    toolbars: &mut Option<&mut ToolbarLayout>,
    outcome: &mut MenuOutcome,
) {
    for entry in entries {
        match entry {
            MenuEntry::Separator => {
                ui.separator();
            }
            MenuEntry::Item(item) => {
                if draw_menu_item(ui, item).clicked() {
                    let result = menu_model::apply(item.command, toolbars.as_deref_mut());
                    merge_outcome(outcome, result);
                    if !matches!(item.command, MenuCommand::ToggleToolbar(_)) {
                        ui.close();
                    }
                }
            }
            MenuEntry::Submenu(submenu) => {
                if submenu.id == "view.toolbars" {
                    if let Some(layout) = toolbars.as_deref_mut() {
                        toolbars_submenu(ui, submenu, layout, outcome);
                    }
                } else {
                    submenu_button(ui, &submenu.title, |ui| {
                        draw_entries(ui, &submenu.entries, toolbars, outcome);
                    });
                }
            }
        }
    }
}

/// The View > Toolbars submenu, keeping its parent menu's outcome up to date.
fn toolbars_submenu(
    ui: &mut Ui,
    submenu: &Menu,
    layout: &mut ToolbarLayout,
    outcome: &mut MenuOutcome,
) {
    submenu_button(ui, &submenu.title, |ui| {
        let mut toolbars = Some(layout);
        draw_entries(ui, &submenu.entries, &mut toolbars, outcome);
    });
}

/// What the menu bar did this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuOutcome {
    /// The menu action the user chose, if any.
    pub action: Option<Action>,
    /// The View > Toolbars menu changed the layout.
    pub toolbars_changed: bool,
    /// The user asked for the Customize Toolbars window.
    pub customize_toolbars: bool,
    /// The user chose View > Toolbars > Reset Toolbars... (`docs/specs/m6-confirm.md`).
    pub reset_toolbars: bool,
}

/// The File, Edit, View and Help menus.
pub fn menu_bar(ui: &mut eframe::egui::Ui, state: &MenuState<'_>) -> Option<Action> {
    menu_bar_inner(ui, state, None).action
}

/// The menus with the View > Toolbars submenu wired to `toolbars`.
pub fn menu_bar_with_toolbars(
    ui: &mut eframe::egui::Ui,
    state: &MenuState<'_>,
    toolbars: &mut ToolbarLayout,
) -> MenuOutcome {
    menu_bar_inner(ui, state, Some(toolbars))
}

fn menu_bar_inner(
    ui: &mut eframe::egui::Ui,
    state: &MenuState<'_>,
    mut toolbars: Option<&mut ToolbarLayout>,
) -> MenuOutcome {
    let mut outcome = MenuOutcome::default();
    let platform = MenuPlatform {
        app_menu_installed: crate::app_menu::installed(ui.ctx()),
        updates_supported: crate::update_ui::supported(),
    };
    let model: MenuModel = menu_model::menu_model(state, toolbars.as_deref(), platform);
    let root_inner = ui.ctx().input(|input| input.viewport().inner_rect);
    ui.ctx()
        .data_mut(|data| data.insert_temp(Id::new(ROOT_INNER), root_inner));

    let mode = popup_mode_in(ui.ctx());
    close_menus_from_root(ui.ctx(), mode);

    eframe::egui::MenuBar::new().ui(ui, |ui| {
        ui.ctx()
            .data_mut(|data| data.insert_temp(Id::new(MENU_BAR_BOTTOM), ui.min_rect().bottom()));
        for menu in &model.menus {
            top_menu(ui, &menu.title, |ui| {
                draw_entries(ui, &menu.entries, &mut toolbars, &mut outcome);
            });
        }
    });

    let requested_step = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<i32>(Id::new(MENU_STEP)));
    if open_submenu(ui.ctx()).is_none()
        && let Some(label) = open_menu(ui.ctx())
        && let Some(index) = MENU_LABELS.iter().position(|known| *known == label)
    {
        let step = if let Some(step) = requested_step {
            Some(step as isize)
        } else if ui.ctx().input_mut(|input| {
            input.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::ArrowRight)
        }) {
            Some(1)
        } else if ui.ctx().input_mut(|input| {
            input.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::ArrowLeft)
        }) {
            Some(-1)
        } else {
            None
        };
        if let Some(step) = step {
            let next = (index as isize + step).rem_euclid(MENU_LABELS.len() as isize) as usize;
            let label = MENU_LABELS[next];
            set_open_menu(ui.ctx(), Some(label));
            if requested_step.is_some() {
                let now = ui.ctx().input(|input| input.time);
                ui.ctx().data_mut(|data| {
                    data.insert_temp(Id::new(MENU_STEP_FOCUS), (label.to_owned(), now));
                });
            }
        }
    }
    if let Some((label, _)) = ui
        .ctx()
        .data(|data| data.get_temp::<(String, f64)>(Id::new(MENU_STEP_FOCUS)))
        && open_menu(ui.ctx()).as_deref() == Some(label.as_str())
    {
        ui.ctx().send_viewport_cmd_to(
            crate::popup::popup_viewport_id(&menu_popup_title(&label)),
            eframe::egui::ViewportCommand::Focus,
        );
    }

    if open_menu(ui.ctx()).is_none() {
        clear_submenu(ui.ctx());
    }

    outcome
}
