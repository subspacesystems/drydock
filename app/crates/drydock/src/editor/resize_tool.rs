// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool while the selection is boards and panels: handles at their lined-up ends that
//! change their stored lengths or widths (`docs/specs/m21-stock-scale-tool.md`). The box is
//! `scale_tool`'s.

use super::pushpull_tool::closest_on_line;
use super::*;
use crate::panel_tool;
use drydock_kernel::board_ends::AlignedEnds;
use drydock_kernel::board_resize::PartAxis;
use drydock_kernel::tools::resize::{Resize, ResizeError};

/// The status-bar hint before a handle is grabbed.
pub const HINT_START: &str = "Drag a handle to resize the part.";
/// The status-bar hint during a drag.
pub const HINT_DRAG: &str = "Click the new end, or type how much and press Enter. Esc cancels.";

impl Editor {
    /// Scale: the handles offered instead of the box, in the open body's coordinates
    /// (`tools::resize::grips` of the selection). Empty for other tools.
    pub fn resize_grips(&self, model: &Model) -> Vec<AlignedEnds> {
        if self.tool != Tool::Scale {
            return Vec::new();
        }
        drydock_kernel::tools::resize::grips(model, &self.selection)
    }

    /// Whether the Scale tool works on ends of stock parts rather than on the box: there are
    /// `resize_grips`, or one of them is being dragged. Never during a drag of the box.
    pub fn resizes(&self, model: &Model) -> bool {
        if self.tool != Tool::Scale || self.scale.stage() == ScaleStage::Drag {
            return false;
        }
        self.resize.drag().is_some() || !self.resize_grips(model).is_empty()
    }

    /// Scale: the index in `resize_grips` of the handle under the cursor, while nothing is
    /// being dragged.
    pub fn resize_hover(&self) -> Option<usize> {
        self.resize_hover.filter(|_| self.tool == Tool::Scale)
    }

    /// Scale: the resize the drag of stock parts' ends shows.
    pub fn resize_drag(&self) -> Option<&Resize> {
        self.resize.drag()
    }

    /// Scale: the status-bar hint for stock parts, `HINT_START` or `HINT_DRAG`; `None` when
    /// the box is offered, and for other tools.
    pub fn resize_hint(&self, model: &Model) -> Option<&'static str> {
        self.resizes(model).then(|| {
            if self.resize.drag().is_some() {
                HINT_DRAG
            } else if self.selection().len() > 1 {
                "Drag a handle to resize the parts."
            } else {
                HINT_START
            }
        })
    }

    /// The measurement box's label and value for stock parts.
    pub(super) fn resize_measurement(&self, model: &Model) -> (&'static str, String) {
        let dragged = self.resize.drag().is_some();
        let resize = self.resize.drag().or_else(|| self.resize.last(&self.undo));
        let Some(resize) = resize else {
            return ("Resize", String::new());
        };
        let Some(end) = resize.grip.ends.first() else {
            return ("Resize", String::new());
        };
        let shorter = resize.change < 0.0;
        let width_only = resize
            .grip
            .ends
            .iter()
            .all(|end| end.axis == PartAxis::Width);
        let label = match (width_only, shorter) {
            (false, false) => "Longer by",
            (false, true) => "Shorter by",
            (true, false) => "Wider by",
            (true, true) => "Narrower by",
        };
        let format = model.length_format();
        let change = units::format_with(resize.change.abs(), format);
        if resize.grip.ends.len() > 1 {
            return (label, change);
        }
        let Ok(size) = model.part_size(end.instance) else {
            return (label, change);
        };
        let index = match end.axis {
            PartAxis::Length => 0,
            PartAxis::Width => 1,
        };
        let new_size = size[index] + if dragged { resize.change } else { 0.0 };
        (
            label,
            format!("{} ({})", change, units::format_with(new_size, format)),
        )
    }

    /// `pointer_move` while `resizes`.
    pub(super) fn move_resize(
        &mut self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) {
        if self.resize.drag().is_none() {
            self.resize_hover = self.resize_hover_at(model, view, cursor);
            self.hint = None;
            self.resize_segments.clear();
            return;
        }
        self.resize_hover = None;
        let Some(point) = self.resize_pointer(model, view, cursor) else {
            return;
        };
        self.resize.move_to(point, mods.ctrl, model);
        self.resize_segments = self
            .resize
            .drag()
            .map(|drag| drag.preview(model))
            .unwrap_or_default();
    }

    /// `click` while `resizes`: grab the handle under the cursor, or finish the drag. True when
    /// the model changed.
    pub(super) fn click_resize(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) -> bool {
        if self.resize.drag().is_none() {
            let Some(index) = self.resize_hover_at(model, view, cursor) else {
                self.message = Some("Click a handle to scale".to_string());
                return false;
            };
            let grip = self.resize_grips(model)[index].clone();
            self.resize.grab(grip);
            self.scale = ScaleTool::new();
            self.scale_hover = None;
            self.scale_segments.clear();
            self.resize_hover = None;
            self.resize_segments.clear();
            self.hint = None;
            self.message = None;
            return false;
        }
        let Some(point) = self.resize_pointer(model, view, cursor) else {
            return false;
        };
        let before = self.undo.state();
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.resize.click(point, mods.ctrl, &mut target)
        };
        match result {
            Ok(()) => self.message = None,
            Err(error) => {
                let message = self.resize_error_message(&error);
                self.message = Some(message);
            }
        }
        let changed = self.undo.state() != before;
        self.resize_segments = self
            .resize
            .drag()
            .map(|drag| drag.preview(model))
            .unwrap_or_default();
        if changed {
            self.hint = None;
            self.prune(model);
        }
        changed
    }

    /// Enter with typed text while `resizes`. True when the model changed.
    pub(super) fn enter_resize(&mut self, text: &str, model: &mut Model) -> bool {
        let before = self.undo.state();
        let result = {
            let unit = model.length_format().input_unit();
            let body = self.body(model);
            let mut target = Target {
                model,
                body,
                undo: &mut self.undo,
                unit,
            };
            self.resize.typed(text, &mut target)
        };
        match result {
            Ok(()) => self.message = None,
            Err(error) => {
                let message = self.resize_error_message(&error);
                self.message = Some(message);
            }
        }
        let changed = self.undo.state() != before;
        self.resize_segments = self
            .resize
            .drag()
            .map(|drag| drag.preview(model))
            .unwrap_or_default();
        if changed {
            self.hint = None;
            self.prune(model);
        }
        changed
    }

    fn resize_hover_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<usize> {
        let grips = self.resize_grips(model);
        let projector = view.projector();
        let mut best: Option<(f64, usize)> = None;
        for (index, grip) in grips.iter().enumerate() {
            let Some(point) = projector.project(self.to_world(grip.center)) else {
                continue;
            };
            let distance = point.distance(cursor);
            if distance <= SNAP_RADIUS_PX && best.is_none_or(|(nearest, _)| distance < nearest) {
                best = Some((distance, index));
            }
        }
        best.map(|(_, index)| index)
    }

    fn resize_pointer(&mut self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<DVec3> {
        let grip = self.resize.drag()?.grip.clone();
        if let Some(inf) = self.infer_with(model, view, cursor, None, None)
            && matches!(
                inf.snap,
                Snap::Endpoint(_) | Snap::Midpoint(_) | Snap::Intersection(..) | Snap::OnEdge(_)
            )
        {
            self.hint = Some(inf);
            return Some(inf.point);
        }
        self.hint = None;
        let (origin, dir) = self.body_ray(view, cursor);
        let t = closest_on_line(grip.center, grip.out, origin, dir)?;
        Some(grip.center + grip.out * t)
    }

    fn resize_error_message(&self, error: &ResizeError) -> String {
        match error {
            ResizeError::Parse(_) => "Not a length".to_string(),
            ResizeError::NotStarted => "Click a handle first".to_string(),
            ResizeError::TooLong => panel_tool::TOO_BIG_TEXT.to_string(),
            ResizeError::TooShort => {
                let width = self
                    .resize
                    .drag()
                    .or_else(|| self.resize.last(&self.undo))
                    .is_some_and(|resize| {
                        !resize.grip.ends.is_empty()
                            && resize
                                .grip
                                .ends
                                .iter()
                                .all(|end| end.axis == PartAxis::Width)
                    });
                if width {
                    "Can't make it that narrow".to_string()
                } else {
                    "Can't make it that short".to_string()
                }
            }
            ResizeError::NotFinite | ResizeError::Model(_) => "Can't resize that".to_string(),
        }
    }
}
