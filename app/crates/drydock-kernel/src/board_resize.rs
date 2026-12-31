// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Resizing a placed board or panel from one end: the stored length (a panel's width too)
//! changes, not the instance's scale, and the end that is held stays where it is.
//!
//! Behaviour: `docs/specs/m21-stock-resize-kernel.md`. Definition axes and end cuts: `board`.
//!
//! Changes are lengths in the coordinates of the body the part is placed in. The change is
//! applied once: nothing about it is stored, and the new size is a plain number.

use glam::{DMat4, DVec3};

use crate::board::PartParams;
use crate::model::{InstanceId, Model, ModelEdit, ModelError};

/// The size a resize changes. A board has only `Length`; a panel has both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartAxis {
    /// Along the definition's +x.
    Length,
    /// Along the definition's +y.
    Width,
}

/// What stays where it is while a part is resized. An end is the plane across the axis through
/// the part's farthest point there: for a cut end, its long point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hold {
    /// The end at 0 on the axis stays; the other end moves.
    Start,
    /// The end at the full length (or width) stays; the end at 0 moves.
    End,
    /// The middle stays; each end moves by half the change.
    Center,
}

/// One resize of a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartResize {
    pub axis: PartAxis,
    pub hold: Hold,
    /// Added to the real length or width (`Model::part_size`): positive is longer. The total
    /// change, whatever is held.
    pub change: f64,
}

impl PartResize {
    pub fn new(axis: PartAxis, hold: Hold, change: f64) -> Self {
        Self { axis, hold, change }
    }
}

impl Model {
    /// The part's real (length, width, thickness) where it is placed: `board_size` of its
    /// values, each times the length of that column of the instance's transform, so a part that
    /// was scaled by hand gives the size it really has. Errors: `UnknownInstance`, `NotBoard`.
    pub fn part_size(&self, instance: InstanceId) -> Result<DVec3, ModelError> {
        let _ = instance;
        unimplemented!("m21-stock-resize-kernel")
    }

    /// `set_board_params` for values that are the part's real sizes on the axes marked in
    /// `real` (x, y, z of the definition: a board's length, rip width and planed thickness, a
    /// panel's length and width): those columns of the instance's transform become unit
    /// length, so `part_size` on them is what `params` say. The other columns, and the
    /// translation, stay. One edit; errors (nothing changes) as `set_board_params`.
    pub fn set_real_board_params(
        &mut self,
        instance: InstanceId,
        params: &PartParams,
        real: [bool; 3],
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let _ = (instance, params, real, log);
        unimplemented!("docs/specs/m21-stock-scale-stale.md")
    }

    /// The values and the transform the part would have after `resize`, for a preview; the
    /// model isn't changed. Its present values and transform when the change is at most
    /// `geom::LINEAR_TOL` either way. Errors, in order: `UnknownInstance`; `NotBoard`;
    /// `BadBoard` for `PartAxis::Width` on a board or a change that isn't finite; then as
    /// `board_size` for the new values.
    pub fn resized_part(
        &self,
        instance: InstanceId,
        resize: &PartResize,
    ) -> Result<(PartParams, DMat4), ModelError> {
        let _ = (instance, resize);
        unimplemented!("m21-stock-resize-kernel")
    }

    /// Resize one placed part: only this instance changes, its stored length or width with it.
    /// Appends nothing when the change is at most `geom::LINEAR_TOL` either way. Which
    /// definition it gets, and what happens to paint: see the spec. Errors (nothing changes):
    /// as `resized_part`.
    pub fn resize_part(
        &mut self,
        instance: InstanceId,
        resize: &PartResize,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let _ = (instance, resize, log);
        unimplemented!("m21-stock-resize-kernel")
    }
}
