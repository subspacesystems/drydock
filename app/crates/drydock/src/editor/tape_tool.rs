// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::tools::tape::TapeError;

fn tape_error_message(error: &TapeError) -> &'static str {
    match error {
        TapeError::Parse(_) => "Not a length",
        TapeError::NotStarted => "Click a start point first",
        TapeError::NotParallel => "Start on an edge to place a guide",
        TapeError::NotFinite => "Can't measure that",
        TapeError::NoDirection => "Move the cursor to show the side",
        TapeError::BadLength => "Length must be more than zero",
        TapeError::Model(_) => "Can't add that guide",
    }
}

impl Editor {
    /// Tape: the tool, for drawing the start point (`docs/specs/m3-app-tape.md`). `None` for
    /// other tools.
    pub fn tape_tool(&self) -> Option<&TapeTool> {
        (self.tool == Tool::Tape).then_some(&self.tape)
    }

    /// Tape: the point-guide modifier (Ctrl in the window): while on, a click at the start
    /// stage leaves a guide point. Kept across `set_tool`.
    pub fn set_point_guides(&mut self, on: bool) {
        self.tape_point_guides = on;
    }

    pub(super) fn move_tape(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) {
        self.refresh_hover_edge(model, view, cursor);
        let Some(inf) = self.infer_tape_at(model, view, cursor) else {
            self.hint = None;
            return;
        };
        self.hint = Some(inf);
        let unit = model.length_format().input_unit();
        let body = self.body(model);
        let mut target = Target {
            model,
            body,
            undo: &mut self.undo,
            unit,
        };
        let _ = self.tape.handle(Input::Move(inf.point), &mut target);
    }

    pub(super) fn click_tape(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) -> bool {
        let before = self.undo.undo_count();
        self.refresh_hover_edge(model, view, cursor);
        self.tape.set_point_guides(self.tape_point_guides);
        let Some(inf) = self.infer_tape_at(model, view, cursor) else {
            self.hint = None;
            return false;
        };
        self.hint = Some(inf);
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.tape.handle(Input::Click(inf.point), &mut target)
        };
        match result {
            Ok(()) => self.message = None,
            Err(error) => self.message = Some(tape_error_message(&error).to_string()),
        }
        self.undo.undo_count() != before
    }

    pub(super) fn enter_tape(&mut self, text: String, model: &mut Model) -> bool {
        let before = self.undo.undo_count();
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.tape.handle(Input::Typed(text), &mut target)
        };
        match result {
            Ok(()) => self.message = None,
            Err(error) => self.message = Some(tape_error_message(&error).to_string()),
        }
        self.undo.undo_count() != before
    }

    pub(super) fn idle_tape(&mut self) {
        let mut model = Model::new();
        let mut undo = UndoStack::new();
        let mut target = Target {
            model: &mut model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Inch,
        };
        let _ = self.tape.handle(Input::Cancel, &mut target);
    }

    fn refresh_hover_edge(&mut self, model: &Model, view: &Viewport, cursor: DVec2) {
        if self.tape.stage() != TapeStage::Start {
            return;
        }
        let edge = match self.pick_at(model, view, cursor) {
            Some(Entity::Edge(id)) => {
                let Some(body) = model.body(self.body(model)) else {
                    self.tape.set_hover_edge(None);
                    return;
                };
                let ctx = body.geometry();
                ctx.edge(id).and_then(|edge| {
                    let a = ctx.vertex(edge.ends[0])?;
                    let b = ctx.vertex(edge.ends[1])?;
                    Some((a.position, b.position))
                })
            }
            _ => None,
        };
        self.tape.set_hover_edge(edge);
    }

    fn infer_tape_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Inference> {
        self.infer_with(model, view, cursor, self.tape.start(), None)
    }
}
