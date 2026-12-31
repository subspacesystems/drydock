// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool on placed boards and panels: grab an end where their ends line up, then click
//! (or type how much to add or take off) to change the parts' stored lengths or widths.
//!
//! Behaviour: `docs/specs/m21-stock-scale-tool.md`. The ends: `board_ends`; the resize:
//! `board_resize`.
//!
//! Points, directions and amounts are in the coordinates of the body the parts are placed in.
//! Only the selected parts change, one end is dragged at a time, and the amount is used once:
//! nothing about it is stored in the model.

use std::collections::HashSet;

use glam::{DMat4, DVec3};

use crate::board::{PartParams, board_shape};
use crate::board_ends::AlignedEnds;
use crate::geom::LINEAR_TOL;
use crate::model::{Model, ModelEdit, ModelError, UndoStack};
use crate::select::Entity;
use crate::units::{ParseError, parse_length};

use super::Target;

/// The undo step's name.
pub const LABEL: &str = "Resize";

/// Why the tool refused an input. The model and the undo stack are unchanged, and a drag in
/// progress goes on with the amount it had.
#[derive(Clone, Debug, PartialEq)]
pub enum ResizeError {
    /// The typed text is not a length.
    Parse(ParseError),
    /// A typed amount needs a drag in progress, or a resize just finished.
    NotStarted,
    /// The clicked point is not finite.
    NotFinite,
    /// The part can't be that much longer (or wider): a panel would outgrow its sheet.
    TooLong,
    /// The part can't be that much shorter (or narrower).
    TooShort,
    /// Another refusal of the kernel.
    Model(ModelError),
}

/// A resize of `grip`'s parts by `change`, positive longer (or wider): what `Model::part_size`
/// gains, so the total change also about the centre.
#[derive(Clone, Debug, PartialEq)]
pub struct Resize {
    pub grip: AlignedEnds,
    pub about_center: bool,
    pub change: f64,
}

impl Resize {
    /// Where the dragged end is after this resize: `grip.center`, moved along `grip.out` by the
    /// change, or by half of it about the centre.
    pub fn end(&self) -> DVec3 {
        let half = if self.about_center { 0.5 } else { 1.0 };
        self.grip.center + self.grip.out * (self.change * half)
    }

    /// The lines to preview: the clean shape each part would have, where it would be
    /// (`Model::resized_part`), as `outline` gives it. Empty when any part refuses the change.
    pub fn preview(&self, model: &Model) -> Vec<(DVec3, DVec3)> {
        let mut lines = Vec::new();
        for (instance, resize) in self.grip.resizes(self.change, self.about_center) {
            let Ok((params, transform)) = model.resized_part(instance, &resize) else {
                return Vec::new();
            };
            lines.extend(outline(model, &params, transform));
        }
        lines
    }
}

/// The edges of the clean boards or panels `params` make, placed by `transform`: every edge
/// once, end cuts and trim profiles included. Empty when the model refuses `params`.
pub fn outline(model: &Model, params: &PartParams, transform: DMat4) -> Vec<(DVec3, DVec3)> {
    let Some(item) = model.stock_item(params.stock()) else {
        return Vec::new();
    };
    let Ok(size) = model.board_size(params) else {
        return Vec::new();
    };
    let (corners, faces) = board_shape(size, params, item);
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    for face in &faces {
        for i in 0..face.len() {
            let a = face[i];
            let b = face[(i + 1) % face.len()];
            let key = if a < b { (a, b) } else { (b, a) };
            if seen.insert(key) {
                lines.push((
                    transform.transform_point3(corners[a]),
                    transform.transform_point3(corners[b]),
                ));
            }
        }
    }
    lines
}

/// The ends the Scale tool offers instead of its box: those of the boards and panels when
/// `selection` is one or more instances and nothing else (`Model::aligned_ends`), else none.
/// Nothing but the selection decides this.
pub fn grips(model: &Model, selection: &[Entity]) -> Vec<AlignedEnds> {
    if selection.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::with_capacity(selection.len());
    for entity in selection {
        let Entity::Instance(instance) = entity else {
            return Vec::new();
        };
        parts.push(*instance);
    }
    model.aligned_ends(&parts)
}

/// The resize in progress, and the one just finished while typing can still change it.
#[derive(Clone, Debug, Default)]
pub struct ResizeTool {
    drag: Option<Drag>,
    last: Option<Last>,
}

#[derive(Clone, Debug)]
struct Drag {
    resize: Resize,
    /// The change the cursor asked for, accepted or not; its sign gives typing's direction.
    asked: f64,
}

#[derive(Clone, Debug)]
struct Last {
    resize: Resize,
    state: u64,
}

impl ResizeTool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start dragging `grip`, with no change yet. The last resize is forgotten.
    pub fn grab(&mut self, grip: AlignedEnds) {
        self.drag = Some(Drag {
            resize: Resize {
                grip,
                about_center: false,
                change: 0.0,
            },
            asked: 0.0,
        });
        self.last = None;
    }

    /// The resize the drag shows, `None` when nothing is being dragged.
    pub fn drag(&self) -> Option<&Resize> {
        self.drag.as_ref().map(|drag| &drag.resize)
    }

    /// The resize just finished, while a typed amount can still change it: it is on top of
    /// `undo`, there is nothing to redo, and nothing is being dragged.
    pub fn last(&self, undo: &UndoStack) -> Option<&Resize> {
        if self.drag.is_some() || undo.redo_count() != 0 {
            return None;
        }
        let last = self.last.as_ref()?;
        (last.state == undo.state()).then_some(&last.resize)
    }

    /// The cursor is at `point`. The dragged end follows it along the grip's `out`; about the
    /// centre the other end moves as far the other way. Past what the model accepts, the
    /// change stays the last accepted one.
    pub fn move_to(&mut self, point: DVec3, about_center: bool, model: &Model) {
        if !point.is_finite() {
            return;
        }
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let distance = (point - drag.resize.grip.center).dot(drag.resize.grip.out);
        let asked = if about_center {
            distance * 2.0
        } else {
            distance
        };
        drag.asked = asked;
        drag.resize.about_center = about_center;
        let accepted = drag
            .resize
            .grip
            .resizes(asked, about_center)
            .iter()
            .all(|(instance, resize)| model.resized_part(*instance, resize).is_ok());
        if accepted {
            drag.resize.change = asked;
        }
    }

    /// A click at `point`: finish the drag there, one undo step `LABEL`. Without a drag, or
    /// with a change of at most `LINEAR_TOL` either way, nothing happens (a drag goes on).
    pub fn click(
        &mut self,
        point: DVec3,
        about_center: bool,
        target: &mut Target,
    ) -> Result<(), ResizeError> {
        if self.drag.is_none() {
            return Ok(());
        }
        if !point.is_finite() {
            return Err(ResizeError::NotFinite);
        }
        self.move_to(point, about_center, target.model);
        let Some(drag) = self.drag.as_ref() else {
            return Ok(());
        };
        let resize = Resize {
            grip: drag.resize.grip.clone(),
            about_center,
            change: drag.asked,
        };
        if resize.change.abs() <= LINEAR_TOL {
            return Ok(());
        }
        self.commit(resize, target)
    }

    /// Text from the measurement box: a length to add when the drag makes the parts longer, to
    /// take off when it makes them shorter; with a minus sign the other way round. Before the
    /// cursor has moved it adds. Right after a resize it replaces that resize's amount.
    pub fn typed(&mut self, text: &str, target: &mut Target) -> Result<(), ResizeError> {
        let amount = parse_length(text, target.unit).map_err(ResizeError::Parse)?;
        if let Some(drag) = self.drag.as_ref() {
            let direction = if drag.asked < 0.0 { -1.0 } else { 1.0 };
            let resize = Resize {
                grip: drag.resize.grip.clone(),
                about_center: drag.resize.about_center,
                change: amount * direction,
            };
            if resize.change.abs() <= LINEAR_TOL {
                return Ok(());
            }
            return self.commit(resize, target);
        }
        let Some(last) = self.last(target.undo).cloned() else {
            return Err(ResizeError::NotStarted);
        };
        let direction = if last.change < 0.0 { -1.0 } else { 1.0 };
        let change = amount * direction;
        if change.abs() <= LINEAR_TOL {
            return Ok(());
        }
        target
            .undo
            .undo(target.model)
            .map_err(ResizeError::Model)?
            .ok_or(ResizeError::NotStarted)?;
        let resize = Resize {
            grip: last.grip.clone(),
            about_center: last.about_center,
            change,
        };
        let resizes = resize.grip.resizes(resize.change, resize.about_center);
        let mut log = ModelEdit::new();
        match target.model.resize_parts(&resizes, &mut log) {
            Ok(()) => {
                target.undo.push(LABEL, log);
                let state = target.undo.state();
                self.last = Some(Last { resize, state });
                Ok(())
            }
            Err(error) => {
                let _ = target.undo.redo(target.model);
                Err(resize_error(change, error))
            }
        }
    }

    /// Esc: drop the drag. The last resize can still be retyped.
    pub fn cancel(&mut self) {
        self.drag = None;
    }

    fn commit(&mut self, resize: Resize, target: &mut Target) -> Result<(), ResizeError> {
        let resizes = resize.grip.resizes(resize.change, resize.about_center);
        let mut log = ModelEdit::new();
        target
            .model
            .resize_parts(&resizes, &mut log)
            .map_err(|error| resize_error(resize.change, error))?;
        target.undo.push(LABEL, log);
        let state = target.undo.state();
        self.drag = None;
        self.last = Some(Last { resize, state });
        Ok(())
    }
}

fn resize_error(change: f64, error: ModelError) -> ResizeError {
    match error {
        ModelError::BadBoard if change < 0.0 => ResizeError::TooShort,
        ModelError::BadBoard => ResizeError::TooLong,
        other => ResizeError::Model(other),
    }
}
