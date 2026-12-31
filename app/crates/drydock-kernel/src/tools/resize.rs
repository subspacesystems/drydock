// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool on a placed board or panel: grab one of its ends, then click (or type how
//! much to add or take off) to change the part's stored length or width.
//!
//! Behaviour: `docs/specs/m21-stock-scale-tool.md`. The ends: `board_ends`; the resize:
//! `board_resize`.
//!
//! Points, directions and amounts are in the coordinates of the body the part is placed in.
//! Only the selected part changes, one end is dragged at a time, and the amount is used once:
//! nothing about it is stored in the model.

use glam::{DMat4, DVec3};

use crate::board::PartParams;
use crate::board_ends::AlignedEnds;
use crate::model::{Model, ModelError, UndoStack};
use crate::select::Entity;
use crate::units::ParseError;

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
        unimplemented!("m21-stock-scale-tool")
    }

    /// The lines to preview: the clean shape each part would have, where it would be
    /// (`Model::resized_part`), as `outline` gives it. Empty when a part refuses the change.
    pub fn preview(&self, model: &Model) -> Vec<(DVec3, DVec3)> {
        let _ = model;
        unimplemented!("m21-stock-scale-tool")
    }
}

/// The edges of the clean board or panel `params` make, placed by `transform`: every edge
/// once, end cuts and trim profiles included. Empty when the model refuses `params`.
pub fn outline(model: &Model, params: &PartParams, transform: DMat4) -> Vec<(DVec3, DVec3)> {
    let _ = (model, params, transform);
    unimplemented!("m21-stock-scale-tool")
}

/// The ends the Scale tool offers instead of its box: those of the board or panel when
/// `selection` is exactly one of them (`Model::aligned_ends`), else none. Nothing but the
/// selection decides this.
pub fn grips(model: &Model, selection: &[Entity]) -> Vec<AlignedEnds> {
    let _ = (model, selection);
    unimplemented!("m21-stock-scale-tool")
}

/// The resize in progress, and the one just finished while typing can still change it.
#[derive(Clone, Debug, Default)]
pub struct ResizeTool {}

impl ResizeTool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start dragging `grip`, with no change yet. The last resize is forgotten.
    pub fn grab(&mut self, grip: AlignedEnds) {
        let _ = grip;
        unimplemented!("m21-stock-scale-tool")
    }

    /// The resize the drag shows, `None` when nothing is being dragged.
    pub fn drag(&self) -> Option<&Resize> {
        unimplemented!("m21-stock-scale-tool")
    }

    /// The resize just finished, while a typed amount can still change it: it is on top of
    /// `undo`, there is nothing to redo, and nothing is being dragged.
    pub fn last(&self, undo: &UndoStack) -> Option<&Resize> {
        let _ = undo;
        unimplemented!("m21-stock-scale-tool")
    }

    /// The cursor is at `point`. The dragged end follows it along the grip's `out`; about the
    /// centre the other end moves as far the other way. Past what the model accepts, the
    /// change stays the last accepted one.
    pub fn move_to(&mut self, point: DVec3, about_center: bool, model: &Model) {
        let _ = (point, about_center, model);
        unimplemented!("m21-stock-scale-tool")
    }

    /// A click at `point`: finish the drag there, one undo step `LABEL`. Without a drag, or
    /// with a change of at most `LINEAR_TOL` either way, nothing happens (a drag goes on).
    pub fn click(
        &mut self,
        point: DVec3,
        about_center: bool,
        target: &mut Target,
    ) -> Result<(), ResizeError> {
        let _ = (point, about_center, target);
        unimplemented!("m21-stock-scale-tool")
    }

    /// Text from the measurement box: a length to add when the drag makes the part longer, to
    /// take off when it makes it shorter; with a minus sign the other way round. Before the
    /// cursor has moved it adds. Right after a resize it replaces that resize's amount.
    pub fn typed(&mut self, text: &str, target: &mut Target) -> Result<(), ResizeError> {
        let _ = (text, target);
        unimplemented!("m21-stock-scale-tool")
    }

    /// Esc: drop the drag. The last resize can still be retyped.
    pub fn cancel(&mut self) {
        unimplemented!("m21-stock-scale-tool")
    }
}
