// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The `App` glue for the toolbars and docked and floating panels
//! (`docs/specs/m17-split-app-panels.md`).

use drydock::components_panel::{ComponentAction, components_panel};
use drydock::dock::{
    self, PanelEvent, PanelId, Side as DockSide, apply_drop, drop_destination, panel_header,
};
use drydock::editor::TextureOp;
use drydock::entity_info::{InfoAction, entity_info_panel};
use drydock::floating::{floating_panel_window, raise_floating_panel};
use drydock::library_panel::LibraryTab;
use drydock::materials_panel::{MaterialAction, materials_panel};
use drydock::shadows_panel::{self, ShadowsEvent};
use drydock::solid_ui::repair_message;
use drydock::tags_panel::{TagAction, default_tag_name, tags_panel};
use drydock::texture_panel::texture_position_section;
use drydock::toolbars::{self, Edge, Placement, ToolbarEvent};
use drydock_kernel::model::BodyId;
use drydock_kernel::paint::Side;
use drydock_kernel::select::Entity;
use drydock_kernel::sun::ShadowSettings;
use drydock_kernel::topology::FaceId;
use eframe::egui::{self, Color32, Rect, pos2};

use super::App;

impl App {
    /// Draw the docked panels and floating toolbars; returns what the user did with them.
    pub(super) fn draw_toolbars(&mut self, ui: &mut egui::Ui) -> Vec<ToolbarEvent> {
        let layout = self.toolbars.clone();
        let current = self.view.tool;
        let mut events = Vec::new();
        let mut rects: Vec<(usize, Rect)> = Vec::new();
        let mut dragging: Option<(usize, Rect)> = None;
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let indices = layout.docked(edge);
            if indices.is_empty() {
                continue;
            }
            let vertical = matches!(edge, Edge::Left | Edge::Right);
            let panel = toolbars::edge_panel(edge, &ui.style().clone());
            panel.show(ui, |ui| {
                let strips = |ui: &mut egui::Ui| {
                    for &index in &indices {
                        let response = toolbars::toolbar_strip_response(
                            ui,
                            &layout.toolbars()[index],
                            index,
                            current,
                            vertical,
                        );
                        rects.push((index, response.rect));
                        if response.dragging {
                            dragging = Some((index, response.rect));
                        }
                        if let Some(event) = response.event {
                            events.push(event);
                        }
                    }
                };
                if vertical {
                    ui.vertical(strips);
                } else {
                    ui.horizontal(strips);
                }
            });
        }
        for index in layout.floating() {
            let Placement::Floating { x, y } = layout.toolbars()[index].placement else {
                continue;
            };
            egui::Area::new(egui::Id::new(("toolbar-area", index)))
                .fixed_pos(egui::pos2(x, y))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(2))
                        .fill(ui.visuals().window_fill)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .show(ui, |ui| {
                            let response = toolbars::toolbar_strip_response(
                                ui,
                                &layout.toolbars()[index],
                                index,
                                current,
                                false,
                            );
                            rects.push((index, response.rect));
                            if response.dragging {
                                dragging = Some((index, response.rect));
                            }
                            if let Some(event) = response.event {
                                events.push(event);
                            }
                        });
                });
        }
        self.toolbar_rects = rects;

        if let Some((index, rect)) = dragging
            && let Some(pointer) = ui.ctx().input(|input| input.pointer.latest_pos())
        {
            let size = rect.size();
            let window = ui.ctx().content_rect();
            let outline = match toolbars::drop_target(pointer, window) {
                Some(edge) => {
                    let member_rects =
                        toolbars::edge_rects(&self.toolbars, &self.toolbar_rects, index, edge);
                    let at = toolbars::insertion_index(edge, &member_rects, pointer);
                    toolbars::drop_outline(edge, &member_rects, at, window, size)
                }
                None => Rect::from_min_size(pointer, size),
            };
            ui.ctx()
                .layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("toolbar-drop-outline"),
                ))
                .rect_stroke(
                    outline,
                    0.0,
                    egui::Stroke::new(1.5, ui.visuals().selection.bg_fill),
                    egui::StrokeKind::Inside,
                );
        }
        events
    }

    /// Save the toolbar layout if there is a file for it; write errors are ignored.
    pub(super) fn save_toolbars(&self) {
        if let Some(file) = &self.toolbars_file {
            let _ = self.toolbars.save(file);
        }
    }

    /// Save the panel layout if there is a file for it; write errors are ignored.
    pub(super) fn save_panels(&self) {
        if let Some(file) = &self.dock_file {
            let _ = self.dock.save(file);
        }
    }

    /// Reveal a panel from the View menu, bringing a floating panel to the front.
    pub(super) fn reveal_panel(&mut self, id: PanelId, ctx: &egui::Context) {
        self.dock.reveal(id);
        if matches!(self.dock.panel(id).place, dock::Place::Floating { .. }) {
            raise_floating_panel(ctx, id);
        }
        self.save_panels();
    }

    /// Draw the docking columns and floating panels, apply what their headers and contents
    /// asked for, and save the layout when it changed.
    pub(super) fn draw_panels(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        let layout = self.dock.clone();
        let mut stacks = self.stacks.clone();
        let mut events = Vec::new();
        let mut rects: Vec<(PanelId, Rect)> = Vec::new();
        let mut columns: Vec<(DockSide, Rect)> = Vec::new();
        let mut actions = Vec::new();
        let mut changed = false;
        ctx.data_mut(|data| data.remove::<PanelId>(egui::Id::new("dock-dragging")));

        for side in [DockSide::Left, DockSide::Right] {
            let ids = layout.docked(side);
            if ids.is_empty() {
                continue;
            }
            let stack = match side {
                DockSide::Left => 0,
                DockSide::Right => 1,
            };
            let rows = &mut stacks[stack];
            dock::sync_stack_rows(rows, &layout, &ids);
            let panel = match side {
                DockSide::Left => egui::Panel::left("panels-left"),
                DockSide::Right => egui::Panel::right("panels-right"),
            };
            let response = panel
                .resizable(true)
                .default_size(layout.width(side))
                .min_size(dock::MIN_WIDTH)
                .max_size(dock::MAX_WIDTH)
                .show(ui, |ui| {
                    let available = ui.available_height();
                    let heights = dock::stack_heights(available, rows);
                    egui::ScrollArea::vertical()
                        .id_salt(("panel-column", side))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let mut drawn: Vec<(PanelId, Rect)> = Vec::new();
                            for (index, &id) in ids.iter().enumerate() {
                                let collapsed = layout.panel(id).collapsed;
                                let height = heights[index].max(dock::HEADER_HEIGHT);
                                let row = ui.allocate_ui_with_layout(
                                    egui::vec2(ui.available_width(), height),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        if let Some(event) = panel_header(ui, id, collapsed, true) {
                                            events.push(event);
                                        }
                                        if !collapsed {
                                            let body_height =
                                                (height - dock::HEADER_HEIGHT).max(0.0);
                                            egui::ScrollArea::vertical()
                                                .id_salt(("panel-body", id))
                                                .max_height(body_height)
                                                .auto_shrink([false, false])
                                                .show(ui, |ui| {
                                                    // Rows are sibling uis with one id;
                                                    // give each panel's state its own.
                                                    ui.push_id(("panel", id), |ui| {
                                                        actions.extend(self.panel_body(ui, id));
                                                    });
                                                });
                                        }
                                    },
                                );
                                drawn.push((id, row.response.rect));
                                rects.push((id, row.response.rect));
                            }

                            for index in 0..ids.len().saturating_sub(1) {
                                if rows[index].collapsed || rows[index + 1].collapsed {
                                    continue;
                                }
                                let rect = drawn[index].1;
                                let splitter = Rect::from_min_max(
                                    pos2(rect.left(), rect.bottom() - 2.0),
                                    pos2(rect.right(), rect.bottom() + 2.0),
                                );
                                let response = ui.interact(
                                    splitter,
                                    egui::Id::new(("panel-split", ids[index])),
                                    egui::Sense::drag(),
                                );
                                if response.hovered() || response.dragged() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                                }
                                if response.dragged() {
                                    let delta = ui.input(|input| input.pointer.delta().y);
                                    dock::drag_splitter(rows, &heights, index, delta);
                                }
                            }
                        });
                });
            let rect = response.response.rect;
            columns.push((side, rect));
            let width = rect.width();
            if (width - self.dock.width(side)).abs() > 0.5 {
                self.dock.set_width(side, width);
                changed = true;
            }
        }
        self.stacks = stacks;

        for id in layout.floating() {
            let dock::Place::Floating { x, y, w, h } = layout.panel(id).place else {
                continue;
            };
            let stored = Rect::from_min_size(pos2(x, y), egui::vec2(w, h));
            let outcome = floating_panel_window(ctx, id, stored, |ui| {
                actions.extend(self.panel_body(ui, id));
            });
            events.extend(outcome.events);
            if outcome.dock {
                self.dock.dock(id, DockSide::Right, usize::MAX);
                changed = true;
            } else if let Some(rect) = outcome.rect
                && dock::float_changed(stored, rect)
            {
                self.dock.float(id, rect);
                changed = true;
            }
        }

        if ctx
            .data(|data| data.get_temp::<PanelId>(egui::Id::new("dock-dragging")))
            .is_some()
            && let Some(pointer) = ctx.input(|input| input.pointer.latest_pos())
        {
            let screen = ctx.content_rect();
            if let Some(side) = self.dock.drop_side(screen, pointer) {
                let rect = dock::drop_tint_rect(side, screen, &columns);
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("dock-drop-tint"),
                ))
                .rect_filled(
                    rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(230, 140, 25, 32),
                );
            }
        }

        for action in actions {
            match action {
                PanelAction::Info(action) => self.apply_info_action(action, ctx, frame),
                PanelAction::Material(action) => self.apply_material_action(action, ctx, frame),
                PanelAction::Component(ComponentAction::Import) => {
                    self.open_import_dialog(ctx, frame)
                }
                PanelAction::Component(ComponentAction::BrowseLibrary) => {
                    self.open_library(ctx, Some(LibraryTab::Components))
                }
                PanelAction::Component(ComponentAction::Place(id)) => {
                    let started =
                        if let (Some(editor), Some(document)) = (&mut self.editor, &self.model) {
                            match document.kernel.as_ref() {
                                Some(model) => editor.place_definition(model, id),
                                None => false,
                            }
                        } else {
                            false
                        };
                    if started {
                        self.refresh_document(ctx, frame);
                    } else {
                        self.dirty = true;
                    }
                }
                PanelAction::Tag(action) => {
                    let changed = if let (Some(editor), Some(document)) =
                        (&mut self.editor, &mut self.model)
                    {
                        match document.kernel.as_mut() {
                            Some(model) => match action {
                                TagAction::Add => {
                                    let name = default_tag_name(model);
                                    editor.add_tag(model, &name).is_some()
                                }
                                TagAction::Rename(id, name) => editor.rename_tag(model, id, &name),
                                TagAction::SetVisible(id, visible) => {
                                    editor.set_tag_visible(model, id, visible)
                                }
                                TagAction::Delete(id) => editor.remove_tag(model, id),
                                TagAction::Assign(tag) => editor.assign_selection_tag(model, tag),
                            },
                            None => false,
                        }
                    } else {
                        false
                    };
                    if changed {
                        self.refresh_document(ctx, frame);
                    } else {
                        self.dirty = true;
                    }
                }
                PanelAction::Texture(face, side, op) => {
                    let changed = if let (Some(editor), Some(document)) =
                        (&mut self.editor, &mut self.model)
                    {
                        match document.kernel.as_mut() {
                            Some(model) => editor.position_texture(model, face, side, op),
                            None => false,
                        }
                    } else {
                        false
                    };
                    if changed {
                        self.refresh_document(ctx, frame);
                    }
                }
                PanelAction::Handles(action) => {
                    if let (Some(editor), Some(document)) = (&mut self.editor, &self.model) {
                        match action {
                            Some((face, side)) => {
                                if let Some(model) = document.kernel.as_ref() {
                                    editor.start_texture_handles(model, face, side);
                                }
                            }
                            None => editor.end_texture_handles(),
                        }
                    }
                }
                PanelAction::Shadow(event, settings) => {
                    self.apply_shadow_event(event, settings, ctx, frame);
                }
            }
        }

        for event in events {
            match event {
                PanelEvent::ToggleCollapsed(id) => {
                    let collapsed = self.dock.panel(id).collapsed;
                    self.dock.set_collapsed(id, !collapsed);
                }
                PanelEvent::Close(id) => {
                    self.dock.set_open(id, false);
                    if id == PanelId::Shadows {
                        self.shadows_preview = None;
                    }
                }
                PanelEvent::Dropped { id, pos } => {
                    let screen = ctx.content_rect();
                    let middles = dock::drop_middles(&self.dock, screen, pos, id, &rects);
                    let target = drop_destination(&self.dock, screen, pos, &middles);
                    apply_drop(&mut self.dock, id, target, pos);
                    if id == PanelId::Shadows && !self.dock.is_open(id) {
                        self.shadows_preview = None;
                    }
                }
            }
            changed = true;
        }

        if changed {
            self.save_panels();
        }
    }

    /// The contents under a panel's header.
    fn panel_body(&mut self, ui: &mut egui::Ui, id: PanelId) -> Vec<PanelAction> {
        let mut actions = Vec::new();
        match id {
            PanelId::EntityInfo => {
                let (Some(editor), Some(document)) = (&self.editor, &self.model) else {
                    ui.label("No model");
                    return actions;
                };
                let Some(model) = document.kernel.as_ref() else {
                    ui.label("No model");
                    return actions;
                };
                let body = editor.path().body(model).unwrap_or(BodyId::Root);
                self.entity_info.set_context(model, editor.path());
                if let Some(action) =
                    entity_info_panel(ui, &mut self.entity_info, model, body, editor.selection())
                {
                    actions.push(PanelAction::Info(action));
                }
            }
            PanelId::Materials => {
                let (Some(editor), Some(document)) = (&self.editor, &self.model) else {
                    ui.label("No model");
                    return actions;
                };
                let Some(model) = document.kernel.as_ref() else {
                    ui.label("No model");
                    return actions;
                };
                let current = editor.material();
                self.materials.eyedropper_armed = editor.eyedropper_armed();
                if let Some(action) = materials_panel(ui, &mut self.materials, model, current) {
                    actions.push(PanelAction::Material(action));
                }
            }
            PanelId::Components => {
                let (Some(_editor), Some(document)) = (&self.editor, &self.model) else {
                    ui.label("No model");
                    return actions;
                };
                let Some(model) = document.kernel.as_ref() else {
                    ui.label("No model");
                    return actions;
                };
                if let Some(action) = components_panel(ui, &mut self.components, model) {
                    actions.push(PanelAction::Component(action));
                }
            }
            PanelId::Tags => {
                let (Some(editor), Some(document)) = (&self.editor, &self.model) else {
                    ui.label("No model");
                    return actions;
                };
                let Some(model) = document.kernel.as_ref() else {
                    ui.label("No model");
                    return actions;
                };
                self.tags.selected = editor
                    .selection()
                    .iter()
                    .filter(|entity| matches!(entity, Entity::Instance(_)))
                    .count();
                if let Some(action) = tags_panel(ui, &mut self.tags, model) {
                    actions.push(PanelAction::Tag(action));
                }
            }
            PanelId::Shadows => {
                let Some(document) = &self.model else {
                    ui.label("No model");
                    return actions;
                };
                let Some(model) = document.kernel.as_ref() else {
                    ui.label("No model");
                    return actions;
                };
                let mut settings = self
                    .shadows_preview
                    .unwrap_or_else(|| model.shadow_settings());
                let event = shadows_panel::shadows_panel(ui, &mut settings);
                if event != ShadowsEvent::None {
                    actions.push(PanelAction::Shadow(event, settings));
                }
            }
            PanelId::TexturePosition => {
                let (Some(editor), Some(document)) = (&self.editor, &self.model) else {
                    ui.label("No model");
                    return actions;
                };
                let Some(model) = document.kernel.as_ref() else {
                    ui.label("No model");
                    return actions;
                };
                let target = self.texture_target(model);
                let texture_on = editor.texture_handles(model).is_some();
                let (op, toggled) = texture_position_section(
                    ui,
                    &mut self.texture,
                    target.is_some(),
                    texture_on,
                    model.length_format().input_unit(),
                );
                if toggled {
                    actions.push(PanelAction::Handles(if texture_on { None } else { target }));
                }
                if let Some(op) = op
                    && let Some((face, side)) = target
                {
                    actions.push(PanelAction::Texture(face, side, op));
                }
            }
        }
        actions
    }

    /// Apply a rename or repair from the Entity Info panel.
    fn apply_info_action(
        &mut self,
        action: InfoAction,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        let mut changed = false;
        let mut note = None;
        let mut failed = false;
        if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model)
            && let Some(model) = document.kernel.as_mut()
        {
            match action {
                InfoAction::RenameDefinition(id, name) => {
                    changed = editor.rename_definition(model, id, &name);
                }
                InfoAction::RenameInstance(id, name) => {
                    changed = editor.rename_instance(model, id, &name);
                }
                InfoAction::SetTag(tag) => {
                    changed = editor.assign_selection_tag(model, tag);
                }
                InfoAction::SetMadeFrom(definition, stock) => {
                    changed = editor.set_made_from(model, definition, stock);
                }
                InfoAction::SetBoard(instance, params) => {
                    changed = editor.set_board_params(model, instance, &params);
                }
                InfoAction::SetBoardReal(instance, params, real) => {
                    changed = editor.set_real_board_params(model, instance, &params, real);
                }
                InfoAction::Repair(id) => match editor.repair_instance(model, id) {
                    Ok(report) => {
                        note = Some((
                            repair_message(&report),
                            editor.selection().to_vec(),
                            editor.undo_stack().state(),
                        ));
                        changed = report.changed();
                    }
                    Err(_) => failed = true,
                },
            }
        }
        if failed {
            self.repair_note = None;
        }
        if let Some(note) = note {
            self.repair_note = Some(note);
        }
        if changed {
            self.refresh_document(ctx, frame);
        }
    }

    /// Preview or commit a change from the Shadows panel.
    fn apply_shadow_event(
        &mut self,
        event: ShadowsEvent,
        settings: ShadowSettings,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        match event {
            ShadowsEvent::Preview => self.shadows_preview = Some(settings),
            ShadowsEvent::Commit => {
                self.shadows_preview = None;
                let changed =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) if settings != model.shadow_settings() => {
                                editor.set_shadow_settings(model, settings)
                            }
                            Some(_) => false,
                            None => false,
                        }
                    } else {
                        false
                    };
                if changed {
                    self.refresh_document(ctx, frame);
                }
            }
            ShadowsEvent::None => {}
        }
    }
}

/// What a panel's contents asked the app to do.
enum PanelAction {
    Info(InfoAction),
    Material(MaterialAction),
    Component(ComponentAction),
    Texture(FaceId, Side, TextureOp),
    Handles(Option<(FaceId, Side)>),
    Shadow(ShadowsEvent, ShadowSettings),
    Tag(TagAction),
}
