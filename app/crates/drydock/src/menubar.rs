// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The menu bar and its rows: the bar itself, the File, Edit, View, Tools and Help menus
//! and the menu rows (icon, label, shortcut, check mark).

use crate::chrome::{TOOL_BUTTONS, TOOL_GROUPS, tool_shortcut};
use crate::dock::PanelId;
use crate::icons::Icon;
use crate::input::{Action, EditKey, Tool};
use crate::menu_popup::{
    IN_SUBMENU, MENU_BAR_BOTTOM, MENU_LABELS, MENU_STEP, MENU_STEP_FOCUS, ROOT_INNER,
    clear_submenu, close_menus_from_root, menu_popup_title, open_menu, open_submenu, set_open_menu,
    submenu_button, top_menu,
};
use crate::mesh_export::ExportFormat;
use crate::popup::popup_mode_in;
use crate::toolbars::{self, ToolbarLayout, ToolbarsMenuEvent};
use drydock_view::StandardView;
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
    /// A fit check is showing (the Tools menu's Fit Check item is checked;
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

/// The View > Toolbars submenu, keeping its parent menu's outcome up to date.
fn toolbars_submenu(
    ui: &mut Ui,
    layout: &mut ToolbarLayout,
    toolbars_changed: &mut bool,
    customize_toolbars: &mut bool,
    reset_toolbars: &mut bool,
) {
    submenu_button(ui, "Toolbars", |ui| {
        match toolbars::toolbars_menu(ui, layout) {
            Some(ToolbarsMenuEvent::Changed) => *toolbars_changed = true,
            Some(ToolbarsMenuEvent::Customize) => {
                *customize_toolbars = true;
                ui.close();
            }
            Some(ToolbarsMenuEvent::Reset) => {
                *reset_toolbars = true;
                ui.close();
            }
            None => {}
        }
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
    toolbars: Option<&mut ToolbarLayout>,
) -> MenuOutcome {
    let mut chosen = None;
    let mut toolbars_changed = false;
    let mut customize_toolbars = false;
    let mut reset_toolbars = false;
    let root_inner = ui.ctx().input(|input| input.viewport().inner_rect);
    ui.ctx()
        .data_mut(|data| data.insert_temp(Id::new(ROOT_INNER), root_inner));

    let mode = popup_mode_in(ui.ctx());
    close_menus_from_root(ui.ctx(), mode);

    eframe::egui::MenuBar::new().ui(ui, |ui| {
        ui.ctx()
            .data_mut(|data| data.insert_temp(Id::new(MENU_BAR_BOTTOM), ui.min_rect().bottom()));
        top_menu(ui, "File", |ui| {
            if menu_item(ui, None, "New", "Ctrl+N", false).clicked() {
                chosen = Some(Action::New);
                ui.close();
            }
            if menu_item(ui, None, "Open...", "Ctrl+O", false).clicked() {
                chosen = Some(Action::Open);
                ui.close();
            }
            if menu_item(ui, None, "Import...", "", false).clicked() {
                chosen = Some(Action::Import);
                ui.close();
            }
            if menu_item(ui, None, "Library...", "Ctrl+Shift+L", false).clicked() {
                chosen = Some(Action::Library);
                ui.close();
            }
            ui.separator();
            for format in [ExportFormat::ThreeMf, ExportFormat::Stl] {
                let label = format!("Export {}...", format.label());
                let item = ui
                    .add_enabled_ui(state.can_export, |ui| {
                        menu_item(ui, None, &label, "", false)
                    })
                    .inner;
                if item.clicked() {
                    chosen = Some(Action::ExportMesh(format));
                    ui.close();
                }
            }
            ui.separator();
            if menu_item(ui, None, "Save", "Ctrl+S", false).clicked() {
                chosen = Some(Action::Save);
                ui.close();
            }
            if menu_item(ui, None, "Save As...", "Ctrl+Shift+S", false).clicked() {
                chosen = Some(Action::SaveAs);
                ui.close();
            }
            if !state.recent.is_empty() {
                ui.separator();
                for (index, (path, label)) in state
                    .recent
                    .iter()
                    .zip(recent_labels(state.recent))
                    .enumerate()
                {
                    if menu_item(ui, None, &label, "", false)
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        chosen = Some(Action::OpenRecent(index));
                        ui.close();
                    }
                }
            }
            if crate::app_menu::show_in_window(
                crate::app_menu::installed(ui.ctx()),
                crate::app_menu::AppMenuItem::Quit,
            ) {
                ui.separator();
                if menu_item(ui, None, "Exit", "", false).clicked() {
                    chosen = Some(Action::Exit);
                    ui.close();
                }
            }
        });
        top_menu(ui, "Edit", |ui| {
            let undo_label = match state.undo {
                Some(label) => format!("Undo {label}"),
                None => "Undo".to_owned(),
            };
            let undo = ui
                .add_enabled_ui(state.undo.is_some(), |ui| {
                    menu_item(ui, None, &undo_label, "Ctrl+Z", false)
                })
                .inner;
            if undo.clicked() {
                chosen = Some(Action::Edit(EditKey::Undo));
                ui.close();
            }
            let redo_label = match state.redo {
                Some(label) => format!("Redo {label}"),
                None => "Redo".to_owned(),
            };
            let redo = ui
                .add_enabled_ui(state.redo.is_some(), |ui| {
                    menu_item(ui, None, &redo_label, "Ctrl+Y", false)
                })
                .inner;
            if redo.clicked() {
                chosen = Some(Action::Edit(EditKey::Redo));
                ui.close();
            }
            ui.separator();
            let cut = ui
                .add_enabled_ui(state.has_selection, |ui| {
                    menu_item(ui, None, "Cut", "Ctrl+X", false)
                })
                .inner;
            if cut.clicked() {
                chosen = Some(Action::Cut);
                ui.close();
            }
            let copy = ui
                .add_enabled_ui(state.has_selection, |ui| {
                    menu_item(ui, None, "Copy", "Ctrl+C", false)
                })
                .inner;
            if copy.clicked() {
                chosen = Some(Action::Copy);
                ui.close();
            }
            let paste = ui
                .add_enabled_ui(state.has_clipboard, |ui| {
                    menu_item(ui, None, "Paste", "Ctrl+V", false)
                })
                .inner;
            if paste.clicked() {
                chosen = Some(Action::Paste);
                ui.close();
            }
            ui.separator();
            let erase = ui
                .add_enabled_ui(state.has_selection, |ui| {
                    menu_item(ui, None, "Erase", "Delete", false)
                })
                .inner;
            if erase.clicked() {
                chosen = Some(Action::Erase);
                ui.close();
            }
            ui.separator();
            let make_component = ui
                .add_enabled_ui(state.has_selection, |ui| {
                    menu_item(ui, None, "Make Component...", "", false)
                })
                .inner;
            if make_component.clicked() {
                chosen = Some(Action::MakeComponent);
                ui.close();
            }
            let make_group = ui
                .add_enabled_ui(state.has_selection, |ui| {
                    menu_item(ui, None, "Make Group...", "", false)
                })
                .inner;
            if make_group.clicked() {
                chosen = Some(Action::MakeGroup);
                ui.close();
            }
            let explode = ui
                .add_enabled_ui(state.can_explode, |ui| {
                    menu_item(ui, None, "Explode", "", false)
                })
                .inner;
            if explode.clicked() {
                chosen = Some(Action::Explode);
                ui.close();
            }
            ui.separator();
            for (axis, label) in [
                (0, "Flip Along Red"),
                (1, "Flip Along Green"),
                (2, "Flip Along Blue"),
            ] {
                let flip = ui
                    .add_enabled_ui(state.has_selection, |ui| {
                        menu_item(ui, None, label, "", false)
                    })
                    .inner;
                if flip.clicked() {
                    chosen = Some(Action::Flip(axis));
                    ui.close();
                }
            }
        });
        top_menu(ui, "View", |ui| {
            let projection = if state.parallel {
                "Switch to Perspective"
            } else {
                "Switch to Parallel Projection"
            };
            if menu_item(ui, None, projection, "Shift+P", false).clicked() {
                chosen = Some(Action::ToggleProjection);
                ui.close();
            }
            if menu_item(ui, None, "Zoom Extents", "Shift+Z", false).clicked() {
                chosen = Some(Action::ZoomExtents);
                ui.close();
            }
            ui.separator();
            for (label, shortcut, view) in [
                ("Iso", "F2", StandardView::Iso),
                ("Top", "F3", StandardView::Top),
                ("Front", "F4", StandardView::Front),
                ("Right", "F5", StandardView::Right),
                ("Back", "F6", StandardView::Back),
                ("Left", "F7", StandardView::Left),
                ("Bottom", "F8", StandardView::Bottom),
            ] {
                if menu_item(ui, None, label, shortcut, false).clicked() {
                    chosen = Some(Action::View(view));
                    ui.close();
                }
            }
            ui.separator();
            let label = if state.hide_rest {
                "Show Rest of Model"
            } else {
                "Hide Rest of Model"
            };
            if menu_item(ui, None, label, "", false).clicked() {
                chosen = Some(Action::ToggleHideRest);
                ui.close();
            }
            ui.separator();
            if menu_check_item(ui, "Axes", state.axes).clicked() {
                chosen = Some(Action::ToggleAxes);
                ui.close();
            }
            if menu_check_item(ui, "Overhangs", state.overhangs).clicked() {
                chosen = Some(Action::ToggleOverhangs);
                ui.close();
            }
            ui.separator();
            for (open, label, action) in [
                (
                    state.entity_info,
                    "Entity Info",
                    Action::TogglePanel(PanelId::EntityInfo),
                ),
                (
                    state.materials,
                    "Materials",
                    Action::TogglePanel(PanelId::Materials),
                ),
                (
                    state.components,
                    "Components",
                    Action::TogglePanel(PanelId::Components),
                ),
                (state.tags, "Tags", Action::TogglePanel(PanelId::Tags)),
                (state.shadows, "Shadows", Action::ToggleShadows),
                (
                    state.texture_position,
                    "Texture Position",
                    Action::TogglePanel(PanelId::TexturePosition),
                ),
            ] {
                if menu_check_item(ui, label, open).clicked() {
                    chosen = Some(action);
                    ui.close();
                }
            }
            if let Some(layout) = toolbars {
                ui.separator();
                toolbars_submenu(
                    ui,
                    layout,
                    &mut toolbars_changed,
                    &mut customize_toolbars,
                    &mut reset_toolbars,
                );
            }
            if menu_item(ui, None, "Reset Panels...", "", false).clicked() {
                chosen = Some(Action::ResetPanels);
                ui.close();
            }
            ui.separator();
            if menu_item(ui, None, "Model Info...", "", false).clicked() {
                chosen = Some(Action::ModelInfo);
                ui.close();
            }
        });
        top_menu(ui, "Tools", |ui| {
            for (group_index, group) in TOOL_GROUPS.iter().enumerate() {
                if group_index > 0 {
                    ui.separator();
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
                    if menu_item(
                        ui,
                        Some(Icon::Tool(*tool)),
                        label,
                        tool_shortcut(*tool),
                        state.tool == *tool,
                    )
                    .clicked()
                    {
                        chosen = Some(Action::SelectTool(*tool));
                        ui.close();
                    }
                }
            }
            ui.separator();
            let fit_check = ui
                .add_enabled_ui(state.can_fit_check || state.fit_check, |ui| {
                    menu_check_item(ui, "Fit Check", state.fit_check)
                })
                .inner;
            if fit_check.clicked() {
                chosen = Some(Action::FitCheck);
                ui.close();
            }
            let (grow, shrink) = ui
                .add_enabled_ui(state.can_offset, |ui| {
                    (
                        menu_item(ui, None, "Grow by Clearance", "", false),
                        menu_item(ui, None, "Shrink by Clearance", "", false),
                    )
                })
                .inner;
            if grow.clicked() {
                chosen = Some(Action::GrowByClearance);
                ui.close();
            }
            if shrink.clicked() {
                chosen = Some(Action::ShrinkByClearance);
                ui.close();
            }
            let text = ui
                .add_enabled_ui(state.can_text, |ui| {
                    menu_item(ui, None, "3D Text...", "", false)
                })
                .inner;
            if text.clicked() {
                chosen = Some(Action::Text3d);
                ui.close();
            }
            if menu_item(ui, None, "Cut List...", "", false).clicked() {
                chosen = Some(Action::CutList);
                ui.close();
            }
            if menu_item(ui, None, "Stock...", "", false).clicked() {
                chosen = Some(Action::Stock);
                ui.close();
            }
            if menu_item(ui, None, "Library...", "Ctrl+Shift+L", false).clicked() {
                chosen = Some(Action::Library);
                ui.close();
            }
            if menu_item(ui, None, "Print Setup...", "", false).clicked() {
                chosen = Some(Action::PrintSetup);
                ui.close();
            }
        });
        top_menu(ui, "Help", |ui| {
            if menu_item(ui, None, "User Guide", "F1", false).clicked() {
                chosen = Some(Action::UserGuide);
                ui.close();
            }
            if crate::update_ui::supported() {
                let label = if state.update_channel {
                    "Check for Updates..."
                } else {
                    "Check for Updates... (not set up)"
                };
                let item = ui
                    .add_enabled_ui(state.update_channel, |ui| {
                        menu_item(ui, None, label, "", false)
                    })
                    .inner;
                if item.clicked() {
                    chosen = Some(Action::CheckForUpdates);
                    ui.close();
                }
            }
            if crate::app_menu::show_in_window(
                crate::app_menu::installed(ui.ctx()),
                crate::app_menu::AppMenuItem::About,
            ) && menu_item(ui, None, "About Drydock...", "", false).clicked()
            {
                chosen = Some(Action::About);
                ui.close();
            }
        });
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

    MenuOutcome {
        action: chosen,
        toolbars_changed,
        customize_toolbars,
        reset_toolbars,
    }
}
