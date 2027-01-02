// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::board_scale::{is_part, part_lines};
use drydock_kernel::model::ModelError;
use drydock_kernel::tools::scale::{ScaleError, bounds, handles};
use drydock_kernel::transform::TransformError;

/// Scale, when a selected board or panel can't have the size the box gives it.
const PART_REFUSED_TEXT: &str =
    "A panel would outgrow its sheet, or a board be too short for its cuts";

fn scale_error_message(error: &ScaleError) -> &'static str {
    match error {
        ScaleError::Parse(_) => "Not a scale factor",
        ScaleError::WrongCount => "Wrong number of factors",
        ScaleError::ZeroFactor => "Can't scale to nothing",
        ScaleError::NotStarted => "Click a handle first",
        ScaleError::Empty => "Select something to scale",
        ScaleError::NoHandle => "Click a handle to scale",
        ScaleError::Transform(TransformError::Model(ModelError::BadBoard)) => PART_REFUSED_TEXT,
        ScaleError::NotFinite | ScaleError::Transform(_) => "Can't scale that",
    }
}

pub(super) fn format_factors(factors: DVec3) -> String {
    if (factors.x - factors.y).abs() <= 1e-9 && (factors.y - factors.z).abs() <= 1e-9 {
        format!("{:.3}", factors.x)
    } else {
        format!("{:.3}, {:.3}, {:.3}", factors.x, factors.y, factors.z)
    }
}

impl Editor {
    /// Scale: the tool, for drawing the box and its handles (`docs/specs/m3-app-scale-flip.md`).
    /// `None` for other tools.
    pub fn scale_tool(&self) -> Option<&ScaleTool> {
        (self.tool == Tool::Scale).then_some(&self.scale)
    }

    /// Scale: the handle under the cursor while no scale is in progress.
    pub fn scale_hover(&self) -> Option<Handle> {
        if self.tool == Tool::Scale {
            self.scale_hover
        } else {
            None
        }
    }

    /// Flip the selection about the plane through the centre of its bounding box that is
    /// perpendicular to axis `axis` (0 red, 1 green, 2 blue). True when the model changed.
    pub fn flip(&mut self, axis: usize, model: &mut Model) -> bool {
        if self.freeform.is_some() {
            return false;
        }
        if axis >= 3 || self.scale_dragging() {
            return false;
        }
        if self.selection.is_empty() {
            self.message = Some("Select something to flip".to_string());
            return false;
        }
        let Some(bounds) = bounds(model, self.body(model), &self.selection) else {
            self.message = Some("Select something to flip".to_string());
            return false;
        };
        if let BodyId::Definition(definition) = self.body(model)
            && model.is_parametric(definition)
        {
            let panel = matches!(model.board_params(definition), Some(PartParams::Panel(_)));
            self.freeform = Some(crate::freeform::HeldFreeform {
                question: crate::freeform::FreeformQuestion {
                    definition,
                    panel,
                    several: None,
                },
                action: crate::freeform::HeldAction::Flip(axis),
            });
            return false;
        }
        let center = bounds.center();
        let factors = match axis {
            0 => DVec3::new(-1.0, 1.0, 1.0),
            1 => DVec3::new(1.0, -1.0, 1.0),
            _ => DVec3::new(1.0, 1.0, -1.0),
        };
        let matrix = DMat4::from_translation(center)
            * DMat4::from_scale(factors)
            * DMat4::from_translation(-center);
        match transform::transform(
            model,
            self.body(model),
            &self.selection,
            matrix,
            &mut self.undo,
            "Flip",
        ) {
            Ok(()) => {
                self.message = None;
                self.prune(model);
                true
            }
            Err(_) => {
                self.message = Some("Can't flip that".to_string());
                false
            }
        }
    }

    pub(super) fn move_scale(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) {
        if self.resizes(model) {
            self.move_resize(model, view, cursor, mods);
            return;
        }
        self.resize_hover = None;
        self.scale.set_about_center(mods.ctrl);
        self.scale.set_invert_uniform(mods.shift);
        if self.scale.stage() == ScaleStage::Pick {
            self.scale_hover = self.hovered_handle(model, view, cursor);
            self.hint = None;
            return;
        }
        self.scale_hover = None;
        let Some(inf) = self.infer_scale_at(model, view, cursor) else {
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
        let _ = self
            .scale
            .handle(Input::Move(inf.point), &self.selection, &mut target);
        self.preview_scaled_parts(model);
    }

    pub(super) fn click_scale(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
        count: u32,
    ) -> bool {
        if self.resizes(model) {
            return self.click_resize(model, view, cursor, mods);
        }
        if self.scale.stage() == ScaleStage::Pick
            && let BodyId::Definition(definition) = self.body(model)
            && model.is_parametric(definition)
            && self.hovered_handle(model, view, cursor).is_some()
        {
            let panel = matches!(model.board_params(definition), Some(PartParams::Panel(_)));
            self.freeform = Some(crate::freeform::HeldFreeform {
                question: crate::freeform::FreeformQuestion {
                    definition,
                    panel,
                    several: None,
                },
                action: crate::freeform::HeldAction::Click {
                    view: *view,
                    cursor,
                    mods,
                    count,
                },
            });
            return false;
        }
        self.scale.set_about_center(mods.ctrl);
        self.scale.set_invert_uniform(mods.shift);
        if self.scale.stage() == ScaleStage::Pick {
            if self.selection.is_empty() {
                self.message = Some("Select something to scale".to_string());
                return false;
            }
            let Some(handle) = self.hovered_handle(model, view, cursor) else {
                self.message = Some("Click a handle to scale".to_string());
                return false;
            };
            match self
                .scale
                .grab(handle, model, self.body(model), &self.selection)
            {
                Ok(()) => {
                    self.message = None;
                    let rest: Vec<Entity> = self
                        .selection
                        .iter()
                        .copied()
                        .filter(|&entity| !is_part(model, entity))
                        .collect();
                    self.scale_segments = self.collect_segments(model, &rest);
                    self.preview_scaled_parts(model);
                    self.scale_hover = None;
                }
                Err(error) => self.message = Some(scale_error_message(&error).to_string()),
            }
            return false;
        }
        let Some(inf) = self.infer_scale_at(model, view, cursor) else {
            self.hint = None;
            return false;
        };
        self.hint = Some(inf);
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
            self.scale
                .handle(Input::Click(inf.point), &self.selection, &mut target)
        };
        match result {
            Ok(()) => self.message = None,
            Err(error) => self.message = Some(scale_error_message(&error).to_string()),
        }
        let changed = self.undo.undo_count() != before;
        if changed {
            self.prune(model);
        }
        changed
    }

    pub(super) fn enter_scale(&mut self, text: String, model: &mut Model) -> bool {
        if self.resizes(model) {
            return self.enter_resize(&text, model);
        }
        let before = self.undo.undo_count();
        let before_factors = self.scale.last_factors(&self.undo);
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.scale
                .handle(Input::Typed(text), &self.selection, &mut target)
        };
        match result {
            Ok(()) => self.message = None,
            Err(error) => self.message = Some(scale_error_message(&error).to_string()),
        }
        let after_factors = self.scale.last_factors(&self.undo);
        let retyped = before_factors
            .zip(after_factors)
            .is_some_and(|(a, b)| a != b);
        let changed = self.undo.undo_count() != before || retyped;
        if changed {
            self.prune(model);
        }
        changed
    }

    /// Whether a drag of the Scale tool is in progress, on the box or on a stock part.
    pub fn scale_dragging(&self) -> bool {
        self.resize.drag().is_some() || self.scale.stage() == ScaleStage::Drag
    }

    pub(super) fn idle_scale(&mut self) {
        self.resize.cancel();
        self.resize_segments.clear();
        let mut model = Model::new();
        let mut undo = UndoStack::new();
        let mut target = Target {
            model: &mut model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Inch,
        };
        let _ = self.scale.handle(Input::Cancel, &[], &mut target);
        self.scale_segments.clear();
        self.scale_part_lines.clear();
    }

    /// The box's preview for the boards and panels in the selection: their real shape, since
    /// their end cuts don't stretch with the box.
    fn preview_scaled_parts(&mut self, model: &Model) {
        self.scale_part_lines = match self.scale.matrix() {
            Some(matrix) => part_lines(model, self.body(model), &self.selection, matrix),
            None => Vec::new(),
        };
    }

    fn hovered_handle(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Handle> {
        if self.selection.is_empty() {
            return None;
        }
        let bounds = bounds(model, self.body(model), &self.selection)?;
        let projector = view.projector();
        let mut best: Option<(f64, Handle)> = None;
        for handle in handles(&bounds) {
            let Some(point) = projector.project(self.to_world(bounds.point(handle))) else {
                continue;
            };
            let distance = point.distance(cursor);
            if distance <= SNAP_RADIUS_PX && best.is_none_or(|(nearest, _)| distance < nearest) {
                best = Some((distance, handle));
            }
        }
        best.map(|(_, handle)| handle)
    }

    fn infer_scale_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Inference> {
        self.infer_with(model, view, cursor, self.scale.fixed_point(), None)
    }
}
