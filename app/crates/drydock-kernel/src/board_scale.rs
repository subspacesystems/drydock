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

use std::collections::HashSet;

use glam::{DMat4, DVec3};

use crate::board::PartParams;
use crate::board_resize::{PartAxis, column, set_column, with_axis_length};
use crate::model::{BodyId, InstanceId, Model, ModelError, UndoStack};
use crate::select::{Entity, instance_segments};
use crate::tools::resize::outline;
use crate::transform::{TransformError, rollback, transform_edit};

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
        let (params, transform, _) = self.scaled_part_with_change(instance, matrix)?;
        Ok((params, transform))
    }

    fn scaled_part_with_change(
        &self,
        instance: InstanceId,
        matrix: DMat4,
    ) -> Result<(PartParams, DMat4, bool), ModelError> {
        let location = self
            .instance_location(instance)
            .ok_or(ModelError::UnknownInstance(instance))?;
        let placed = self
            .body(location)
            .and_then(|body| body.instance(instance))
            .ok_or(ModelError::UnknownInstance(instance))?;
        let definition = placed.definition;
        let old_params = self
            .board_params(definition)
            .ok_or(ModelError::NotBoard(definition))?
            .clone();
        let before = placed.transform;
        let after = matrix * before;

        let changed_length = scale_changes_axis(column(before, 0), column(after, 0));
        let changed_width = matches!(old_params, PartParams::Panel(_))
            && scale_changes_axis(column(before, 1), column(after, 1));
        let changed = changed_length || changed_width;

        let mut params = old_params.clone();
        let mut transform = after;
        if changed_length {
            let old_length = match &old_params {
                PartParams::Board(board) => board.length,
                PartParams::Panel(panel) => panel.length,
            };
            let after_column = column(after, 0);
            params = with_axis_length(
                &params,
                PartAxis::Length,
                old_length * after_column.length(),
            );
            set_column(&mut transform, 0, after_column / after_column.length());
        }
        if changed_width {
            let PartParams::Panel(panel) = &old_params else {
                unreachable!();
            };
            let after_column = column(after, 1);
            params = with_axis_length(
                &params,
                PartAxis::Width,
                panel.width * after_column.length(),
            );
            set_column(&mut transform, 1, after_column / after_column.length());
        }
        if changed {
            self.board_size(&params)?;
        }
        Ok((params, transform, changed))
    }
}

fn scale_changes_axis(before: DVec3, after: DVec3) -> bool {
    let ratio = after.length() / before.length();
    (ratio - 1.0).abs() > STRETCH_TOL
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
    let mut parts = Vec::new();
    let mut seen = HashSet::new();
    for &entity in selection {
        if !is_part(model, entity) {
            continue;
        }
        let Entity::Instance(instance) = entity else {
            unreachable!();
        };
        if !seen.insert(instance) {
            continue;
        }
        parts.push((instance, model.scaled_part_with_change(instance, matrix)));
    }

    let Some(mut edit) = transform_edit(model, body, selection, matrix)? else {
        return Ok(());
    };

    for (_, result) in &parts {
        if let Err(error) = result {
            rollback(model, &edit);
            return Err(TransformError::Model(error.clone()));
        }
    }

    let mut requests = Vec::new();
    let mut transforms = Vec::new();
    for (instance, result) in &parts {
        let (params, transform, changed) = result.as_ref().expect("checked above");
        if *changed {
            requests.push((*instance, params.clone()));
            transforms.push((*instance, *transform));
        }
    }

    let outcome = (|| -> Result<(), ModelError> {
        if !requests.is_empty() {
            model.set_parts_params(&requests, &mut edit)?;
            for (instance, transform) in transforms {
                let location = model
                    .instance_location(instance)
                    .ok_or(ModelError::UnknownInstance(instance))?;
                let mut placed = model
                    .body(location)
                    .and_then(|body| body.instance(instance))
                    .cloned()
                    .ok_or(ModelError::UnknownInstance(instance))?;
                if placed.transform != transform {
                    placed.transform = transform;
                    model.set_instance(location, instance, placed, &mut edit)?;
                }
            }
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        rollback(model, &edit);
        return Err(TransformError::Model(error));
    }

    undo.push(label, edit);
    Ok(())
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
    let mut lines = Vec::new();
    let mut seen = HashSet::new();
    for &entity in selection {
        if !is_part(model, entity) {
            continue;
        }
        let Entity::Instance(instance) = entity else {
            unreachable!();
        };
        if !seen.insert(instance) {
            continue;
        }
        match model.scaled_part_with_change(instance, matrix) {
            Ok((params, transform, true)) => {
                lines.extend(outline(model, &params, transform));
            }
            Ok(_) | Err(_) => {
                for (a, b) in instance_segments(model, body, instance) {
                    lines.push((matrix.transform_point3(a), matrix.transform_point3(b)));
                }
            }
        }
    }
    lines
}
