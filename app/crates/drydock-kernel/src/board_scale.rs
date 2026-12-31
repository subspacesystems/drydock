// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Box scaling with boards and panels in the selection: what the scale does to a part's length,
//! and a panel's width, goes into its stored size, so Entity Info and the cut list follow.
//! Everything else is scaled as `transform` does it.
//!
//! Behaviour: `docs/specs/m21-stock-scale-box.md`. Resizing a part by one end: `board_resize`.
//!
//! Matrices are in the coordinates of the body the selection is in. Only the selected parts
//! change, and nothing about the scale is stored.

use glam::{DMat4, DVec3};

use crate::board::PartParams;
use crate::model::{BodyId, InstanceId, Model, ModelError, UndoStack};
use crate::select::Entity;
use crate::transform::TransformError;

/// A scale changes a part along an axis when it makes that column of its transform longer or
/// shorter by more than this share of what it was.
pub const STRETCH_TOL: f64 = 1e-9;

impl Model {
    /// The values and the transform a board or panel gets when a selection it is in is scaled
    /// by `matrix`; the model isn't changed. The transform is `matrix` times the present one,
    /// except that along each axis the scale changes (the length, a panel's width) the whole
    /// stretch is in the values instead and the column has length 1. The present values when it
    /// changes neither. Errors, in order: `UnknownInstance`; `NotBoard`; then as `board_size`
    /// for the new values, when they are new.
    pub fn scaled_part(
        &self,
        instance: InstanceId,
        matrix: DMat4,
    ) -> Result<(PartParams, DMat4), ModelError> {
        let _ = (instance, matrix);
        unimplemented!("m21-stock-scale-box")
    }
}

/// `transform::transform`, but each selected board and panel gets the values and the transform
/// of `Model::scaled_part`. One undo step labelled `label`. Errors (nothing changes): those of
/// `transform`, then `TransformError::Model` with the first part's refusal, in the order of
/// `selection`.
pub fn scale_selection(
    model: &mut Model,
    body: BodyId,
    selection: &[Entity],
    matrix: DMat4,
    undo: &mut UndoStack,
    label: &str,
) -> Result<(), TransformError> {
    let _ = (model, body, selection, matrix, undo, label);
    unimplemented!("m21-stock-scale-box")
}

/// Whether `entity` is a placed board or panel.
pub fn is_part(model: &Model, entity: Entity) -> bool {
    matches!(entity, Entity::Instance(i) if model.part_size(i).is_ok())
}

/// The lines to preview for the boards and panels in `selection` while it is scaled by
/// `matrix`; other entities give none. A part that gets new values: the clean shape it would
/// have, where it would be (`tools::resize::outline`). One that keeps its values, or that the
/// model refuses: its present lines (`select::instance_segments`) moved by `matrix`.
pub fn part_lines(
    model: &Model,
    body: BodyId,
    selection: &[Entity],
    matrix: DMat4,
) -> Vec<(DVec3, DVec3)> {
    let _ = (model, body, selection, matrix);
    unimplemented!("m21-stock-scale-box")
}
