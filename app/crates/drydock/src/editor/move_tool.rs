// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::copy::copy_selection;
use drydock_kernel::tools::translate::{MoveError, MoveStage};

fn move_error_message(error: &MoveError) -> &'static str {
    match error {
        MoveError::Parse(_) => "Not a length",
        MoveError::NotStarted => "Click a start point first",
        MoveError::NoDirection => "Move the cursor to show the direction",
        MoveError::Empty => "Select something to move",
        MoveError::NotFinite | MoveError::Transform(_) => "Can't move that",
    }
}

/// The copied entities that keep the kinds of the selection they came from. A face copy
/// also brings its boundary edges out of the copy, but selecting those too would grow the
/// selection beyond what the user had chosen.
fn copied_selection(original: &[Entity], copied: Vec<Entity>) -> Vec<Entity> {
    copied
        .into_iter()
        .filter(|entity| {
            original
                .iter()
                .any(|old| std::mem::discriminant(old) == std::mem::discriminant(entity))
        })
        .collect()
}

impl Editor {
    /// Move: the tool, for drawing the from point (`docs/specs/m3-app-move.md`). `None` for
    /// other tools.
    pub fn move_tool(&self) -> Option<&MoveTool> {
        (self.tool == Tool::Move).then_some(&self.translate)
    }

    /// Whether the Move tool copies instead of moving (`docs/specs/m4-app-move-copy.md`).
    pub fn move_copy(&self) -> bool {
        self.move_copy
    }

    /// Turn Move's copy mode on or off. Switching tools turns it off.
    pub fn set_move_copy(&mut self, on: bool) {
        self.move_copy = on;
    }

    pub(super) fn move_move(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) {
        let Some(inf) = self.infer_move_at(model, view, cursor) else {
            self.hint = None;
            return;
        };
        self.update_edge_reference(model, view, cursor, &inf);
        self.hint = Some(inf);
        let unit = model.length_format().input_unit();
        let body = self.body(model);
        let mut target = Target {
            model,
            body,
            undo: &mut self.undo,
            unit,
        };
        let _ = self
            .translate
            .handle(Input::Move(inf.point), &self.selection, &mut target);
    }

    pub(super) fn click_move(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) -> bool {
        let before = self.undo.undo_count();
        let before_anchor = self.translate.from();
        let was_from = self.translate.stage() == MoveStage::From;
        if was_from && self.selection.is_empty() {
            let Some(entity) = self.pick_at(model, view, cursor) else {
                self.message = Some("Select something to move".to_string());
                return false;
            };
            self.selection = click::apply_click(
                &self.selection,
                Some(entity),
                click_mods(Modifiers::default()),
            );
        }
        let Some(inf) = self.infer_move_at(model, view, cursor) else {
            self.hint = None;
            return false;
        };
        self.hint = Some(inf);
        if !was_from && self.move_copy {
            {
                let unit = model.length_format().input_unit();
                let body = self.body(model);
                let mut target = Target {
                    model,
                    body,
                    undo: &mut self.undo,
                    unit,
                };
                let _ = self
                    .translate
                    .handle(Input::Move(inf.point), &self.selection, &mut target);
            }
            if let Some(offset) = self.translate.offset()
                && offset.length() > TOL
            {
                let matrix = DMat4::from_translation(offset);
                let body = self.body(model);
                match copy_selection(model, body, &self.selection, matrix, &mut self.undo, "Copy") {
                    Ok(entities) => {
                        let selection = copied_selection(&self.selection, entities);
                        self.selection = selection;
                        self.translate = MoveTool::new();
                        self.move_segments.clear();
                        self.message = None;
                        self.arrow_lock = None;
                        self.shift_lock = None;
                        self.clear_point_lock();
                        self.drop_edge_reference_if_anchor_changed(before_anchor);
                        return self.undo.undo_count() != before;
                    }
                    Err(_) => {
                        self.message = Some("Can't copy that".to_string());
                        return false;
                    }
                }
            }
        }
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.translate
                .handle(Input::Click(inf.point), &self.selection, &mut target)
        };
        match result {
            Ok(()) => {
                self.message = None;
                self.arrow_lock = None;
                self.shift_lock = None;
                self.clear_point_lock();
                if was_from {
                    self.move_segments = self.collect_rotate_segments(model);
                }
            }
            Err(error) => self.message = Some(move_error_message(&error).to_string()),
        }
        self.drop_edge_reference_if_anchor_changed(before_anchor);
        let changed = self.undo.undo_count() != before;
        if changed {
            self.prune(model);
        }
        changed
    }

    pub(super) fn enter_move(&mut self, text: String, model: &mut Model) -> bool {
        let before = self.undo.undo_count();
        let before_anchor = self.translate.from();
        let before_offset = self.translate.last_offset(&self.undo);
        if self.move_copy && self.translate.stage() == MoveStage::To {
            let value = match units::parse_length(&text, model.length_format().input_unit()) {
                Ok(value) => value,
                Err(error) => {
                    self.message = Some(move_error_message(&MoveError::Parse(error)).to_string());
                    return false;
                }
            };
            let Some(offset) = self.translate.offset() else {
                self.message = Some(move_error_message(&MoveError::NoDirection).to_string());
                return false;
            };
            if offset.length() <= TOL {
                self.message = Some(move_error_message(&MoveError::NoDirection).to_string());
                return false;
            }
            if value.abs() <= TOL {
                self.message = None;
                return false;
            }
            let matrix = DMat4::from_translation(offset.normalize() * value);
            let body = self.body(model);
            match copy_selection(model, body, &self.selection, matrix, &mut self.undo, "Copy") {
                Ok(entities) => {
                    let selection = copied_selection(&self.selection, entities);
                    self.selection = selection;
                    self.translate = MoveTool::new();
                    self.move_segments.clear();
                    self.message = None;
                    self.arrow_lock = None;
                    self.shift_lock = None;
                    self.clear_point_lock();
                    self.drop_edge_reference_if_anchor_changed(before_anchor);
                    return self.undo.undo_count() != before;
                }
                Err(_) => {
                    self.message = Some("Can't copy that".to_string());
                    return false;
                }
            }
        }
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.translate
                .handle(Input::Typed(text), &self.selection, &mut target)
        };
        match result {
            Ok(()) => {
                self.message = None;
                self.arrow_lock = None;
                self.shift_lock = None;
                self.clear_point_lock();
            }
            Err(error) => self.message = Some(move_error_message(&error).to_string()),
        }
        self.drop_edge_reference_if_anchor_changed(before_anchor);
        let after_offset = self.translate.last_offset(&self.undo);
        let retyped = before_offset.zip(after_offset).is_some_and(|(a, b)| a != b);
        let changed = self.undo.undo_count() != before || retyped;
        if changed {
            self.prune(model);
        }
        changed
    }

    pub(super) fn idle_move(&mut self) {
        self.clear_edge_reference();
        self.clear_point_reference();
        let mut model = Model::new();
        let mut undo = UndoStack::new();
        let mut target = Target {
            model: &mut model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Inch,
        };
        let _ = self.translate.handle(Input::Cancel, &[], &mut target);
        self.move_segments.clear();
    }
}
