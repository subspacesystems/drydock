// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::tools::rotate::RotateError;

/// True when the inferred point is not snapped to a vertex, edge or axis line, so tools may
/// round it (Rotate's 15 degree steps).
fn free_point(inf: &Inference) -> bool {
    matches!(inf.snap, Snap::OnFace(_) | Snap::Ground | Snap::Along)
}

fn rotate_error_message(error: &RotateError) -> String {
    match error {
        RotateError::Parse(_) => "Not an angle".to_string(),
        RotateError::NotStarted => "Click the center first".to_string(),
        RotateError::Empty => "Select something to rotate".to_string(),
        RotateError::NotFinite => "Can't rotate that".to_string(),
        // The reason is shown until the refusals are understood well enough to word them.
        RotateError::Transform(why) => format!("Can't rotate that ({why:?})"),
    }
}

impl Editor {
    /// Rotate: the tool, for drawing the protractor (`docs/specs/m3-app-rotate.md`). `None`
    /// for other tools.
    pub fn rotate_tool(&self) -> Option<&RotateTool> {
        (self.tool == Tool::Rotate).then_some(&self.rotate)
    }

    pub(super) fn move_rotate(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) {
        let (origin, dir) = self.body_ray(view, cursor);
        if self.rotate.stage() == RotateStage::Center {
            self.pick_rotate_plane(model, origin, dir);
        }
        let Some(inf) = self.infer_rotate_at(model, view, cursor) else {
            self.hint = None;
            return;
        };
        let point = self.rotate_input_point(inf, origin, dir);
        self.hint = Some(Inference { point, ..inf });
        self.rotate.set_angle_snap(free_point(&inf));
        let unit = model.length_format().input_unit();
        let body = self.body(model);
        let mut target = Target {
            model,
            body,
            undo: &mut self.undo,
            unit,
        };
        let _ = self
            .rotate
            .handle(Input::Move(point), &self.selection, &mut target);
    }

    pub(super) fn click_rotate(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> bool {
        let before = self.undo.undo_count();
        let was_center = self.rotate.stage() == RotateStage::Center;
        let (origin, dir) = self.body_ray(view, cursor);
        if was_center {
            self.pick_rotate_plane(model, origin, dir);
            if self.selection.is_empty() {
                let Some(entity) = self.pick_at(model, view, cursor) else {
                    self.message = Some("Select something to rotate".to_string());
                    return false;
                };
                self.selection = click::apply_click(
                    &self.selection,
                    Some(entity),
                    click_mods(Modifiers::default()),
                );
            }
        }
        let Some(inf) = self.infer_rotate_at(model, view, cursor) else {
            self.hint = None;
            return false;
        };
        let point = self.rotate_input_point(inf, origin, dir);
        self.hint = Some(Inference { point, ..inf });
        self.rotate.set_angle_snap(free_point(&inf));
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.rotate
                .handle(Input::Click(point), &self.selection, &mut target)
        };
        match result {
            Ok(()) => {
                self.message = None;
                if was_center {
                    self.rotate_segments = self.collect_rotate_segments(model);
                }
            }
            Err(error) => self.message = Some(rotate_error_message(&error)),
        }
        let changed = self.undo.undo_count() != before;
        if changed {
            self.prune(model);
        }
        changed
    }

    pub(super) fn enter_rotate(&mut self, text: String, model: &mut Model) -> bool {
        let before = self.undo.undo_count();
        let before_angle = self.rotate.last_angle(&self.undo);
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.rotate
                .handle(Input::Typed(text), &self.selection, &mut target)
        };
        match result {
            Ok(()) => self.message = None,
            Err(error) => self.message = Some(rotate_error_message(&error)),
        }
        let after_angle = self.rotate.last_angle(&self.undo);
        let retyped = before_angle.zip(after_angle).is_some_and(|(a, b)| a != b);
        let changed = self.undo.undo_count() != before || retyped;
        if changed {
            self.prune(model);
        }
        changed
    }

    pub(super) fn idle_rotate(&mut self) {
        let mut model = Model::new();
        let mut undo = UndoStack::new();
        let mut target = Target {
            model: &mut model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Inch,
        };
        let _ = self.rotate.handle(Input::Cancel, &[], &mut target);
        self.rotate_segments.clear();
    }

    fn pick_rotate_plane(&mut self, model: &Model, origin: DVec3, dir: DVec3) {
        let plane = self.picked_plane(model, origin, dir);
        self.rotate.set_plane(plane);
    }

    fn rotate_input_point(&self, inf: Inference, origin: DVec3, dir: DVec3) -> DVec3 {
        if let Some(center) = self.rotate.center() {
            return Self::plane_input_point(inf, origin, dir, center, self.rotate.plane());
        }
        inf.point
    }

    fn infer_rotate_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Inference> {
        self.infer_with(model, view, cursor, self.rotate.center(), None)
    }
}
