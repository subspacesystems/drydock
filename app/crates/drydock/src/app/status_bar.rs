// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The `App` glue for the window's status bar (`docs/specs/m17-split-app-panels.md`).

use drydock::chrome;
use drydock::editor::Editor;
use drydock::files::file_name;
use drydock::fit_check::FitCheck;
use drydock::input::Tool;
use drydock::shortcuts;
use drydock::texture_handles;
use drydock::update_ui::UpdateUi;
use drydock_view::Projection;
use eframe::egui::{self, Color32};

use super::App;

/// The colour of error labels in the status bar.
const ERROR_COLOR: Color32 = Color32::from_rgb(200, 60, 50);

impl App {
    pub(super) fn status_bar(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        ui.horizontal(|ui| {
            match (&self.loading, &self.model) {
                (Some(loading), _) => {
                    ui.label(format!("Loading {}...", file_name(loading.path())));
                }
                (None, Some(model)) => {
                    ui.label(file_name(&model.path));
                }
                (None, None) => {
                    let shortcut = shortcuts::shortcut_text(shortcuts::os(ui.ctx()), "Ctrl+O");
                    ui.label(format!("No model - {shortcut} to open"));
                }
            }
            if let Some(model) = &self.model {
                ui.separator();
                if let Some(message) = self.editor.as_ref().and_then(Editor::message) {
                    ui.colored_label(ERROR_COLOR, message);
                }
                if let Some((note, selection, undo_state)) = &self.repair_note
                    && self
                        .editor
                        .as_ref()
                        .is_some_and(|editor| editor.selection() == selection.as_slice())
                    && self.undo_state() == *undo_state
                {
                    ui.separator();
                    ui.label(note);
                }
                if let Some(error) = &model.kernel_error {
                    ui.separator();
                    ui.colored_label(ERROR_COLOR, error);
                }
            }
            if let Some(message) = self.fit.as_ref().map(FitCheck::message) {
                ui.separator();
                ui.label(message);
            }
            if self.fit.is_some() {
                let current = self.view.clearance_m;
                if let Some(meters) = chrome::clearance_field(ui, &mut self.clearance_text, current)
                {
                    let effect = self.view.set_clearance_mm(meters * 1000.0);
                    self.fit_effect(effect, frame);
                }
            }
            if let Some((message, selection)) = &self.fit_note
                && self
                    .editor
                    .as_ref()
                    .is_some_and(|editor| editor.selection() == selection.as_slice())
            {
                ui.separator();
                ui.label(message);
            }
            if let Some(note) = &self.texture_note {
                ui.separator();
                ui.label(note);
            }
            if let Some(note) = &self.export_note {
                ui.separator();
                ui.label(note);
            }
            if let Some(text) = self.updates.as_ref().and_then(UpdateUi::status_text) {
                ui.separator();
                ui.label(text);
            }
            if let Some(report) = self.print_setup.report(self.editor.as_ref()) {
                ui.separator();
                ui.label(&report.message);
            }
            if let Some(saved) = &self.saved {
                ui.separator();
                ui.label(format!("Saved {saved}"));
            }
            if !self.warnings.is_empty() {
                ui.separator();
                ui.label(chrome::texture_warnings_label(self.warnings.len()))
                    .on_hover_text(self.warnings.join("\n"));
            }
            // The editor's message is drawn above; don't show the same text twice.
            if let Some(error) = &self.error
                && self.editor.as_ref().and_then(Editor::message) != Some(error.as_str())
            {
                ui.separator();
                ui.colored_label(ERROR_COLOR, error);
            }
            if let Some(handles) = self
                .editor
                .as_ref()
                .zip(
                    self.model
                        .as_ref()
                        .and_then(|document| document.kernel.as_ref()),
                )
                .and_then(|(editor, model)| editor.texture_handles(model))
            {
                ui.separator();
                ui.label(texture_handles::help_text(&handles));
            }
            if self.editor.as_ref().is_some_and(Editor::pasting) {
                ui.separator();
                ui.label("Click to place the paste (Esc cancels)");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(match self.view.camera.projection {
                    Projection::Perspective => "Perspective",
                    Projection::Parallel => "Parallel",
                });
                ui.separator();
                if let Some((editor, kernel)) = self.editor.as_ref().zip(
                    self.model
                        .as_ref()
                        .and_then(|document| document.kernel.as_ref()),
                ) {
                    let measurement = editor.measurement(kernel).map(|(label, value)| {
                        let label =
                            chrome::measurement_label(label, editor.tool(), editor.move_copy());
                        (label, value)
                    });
                    let typed = editor.typed();
                    if measurement.is_some() || !typed.is_empty() {
                        let measurement = measurement
                            .as_ref()
                            .map(|(label, value)| (*label, value.as_str()));
                        chrome::status_measurement(ui, measurement, typed);
                        ui.separator();
                    }
                }
                let armed = self.editor.as_ref().is_some_and(Editor::eyedropper_armed);
                ui.label(match self.view.tool {
                    _ if armed => "Eyedropper",
                    Tool::Orbit => "Orbit",
                    Tool::Pan => "Pan",
                    Tool::Zoom => "Zoom",
                    Tool::Select => "Select",
                    Tool::Line => "Line",
                    Tool::Rectangle => "Rectangle",
                    Tool::Circle => "Circle",
                    Tool::Arc => "Arc",
                    Tool::Arc3 => "3-Point Arc",
                    Tool::Board => "Board",
                    Tool::Panel => "Panel",
                    Tool::PushPull => "Extrude",
                    Tool::Rotate => "Rotate",
                    Tool::Move => "Move",
                    Tool::Scale => "Scale",
                    Tool::Tape => "Tape Measure",
                    Tool::Erase => "Erase",
                    Tool::Paint => "Paint Bucket",
                    Tool::Offset => "Offset",
                    Tool::FollowMe => "Follow Me",
                    Tool::Library => "Library",
                });
                if self.view.tool == Tool::Move {
                    ui.separator();
                    let hint = format!(
                        "{}: copy",
                        shortcuts::tool_modifier_name(shortcuts::os(ui.ctx()))
                    );
                    chrome::status_hint(ui, &hint);
                }
                if self.view.tool == Tool::FollowMe
                    && let Some(hint) = self.editor.as_ref().and_then(Editor::follow_hint)
                {
                    ui.separator();
                    chrome::status_hint(ui, hint);
                }
                if self.view.tool == Tool::Board
                    && let Some(hint) = self
                        .editor
                        .as_ref()
                        .zip(
                            self.model
                                .as_ref()
                                .and_then(|document| document.kernel.as_ref()),
                        )
                        .and_then(|(editor, model)| editor.board_hint(model))
                {
                    ui.separator();
                    chrome::status_hint(ui, hint);
                }
                if self.view.tool == Tool::Scale
                    && let Some(hint) = self
                        .editor
                        .as_ref()
                        .zip(
                            self.model
                                .as_ref()
                                .and_then(|document| document.kernel.as_ref()),
                        )
                        .and_then(|(editor, model)| editor.resize_hint(model))
                {
                    ui.separator();
                    chrome::status_hint(ui, hint);
                }
                if self.view.tool == Tool::Panel
                    && let Some(hint) = self
                        .editor
                        .as_ref()
                        .zip(
                            self.model
                                .as_ref()
                                .and_then(|document| document.kernel.as_ref()),
                        )
                        .and_then(|(editor, model)| editor.panel_hint(model))
                {
                    ui.separator();
                    chrome::status_hint(ui, hint);
                }
            });
        });
    }
}
