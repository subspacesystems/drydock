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

use crate::board::{PartParams, board_shape};
use crate::geom::LINEAR_TOL;
use crate::model::{BodyId, FaceMaterials, InstanceId, Model, ModelEdit, ModelError, ModelRecord};
use crate::stock_items::StockRecord;

fn axis_index(axis: PartAxis) -> usize {
    match axis {
        PartAxis::Length => 0,
        PartAxis::Width => 1,
    }
}

fn column(transform: DMat4, index: usize) -> DVec3 {
    match index {
        0 => transform.x_axis.truncate(),
        1 => transform.y_axis.truncate(),
        _ => unreachable!(),
    }
}

fn set_column(transform: &mut DMat4, index: usize, value: DVec3) {
    let value = value.extend(0.0);
    match index {
        0 => transform.x_axis = value,
        1 => transform.y_axis = value,
        _ => unreachable!(),
    }
}

fn stretch(axis_column: DVec3) -> (f64, DVec3) {
    let length = axis_column.length();
    let stretch = if (length - 1.0).abs() <= 1e-9 {
        1.0
    } else {
        length
    };
    let unit = if stretch == 1.0 {
        axis_column
    } else {
        axis_column / length
    };
    (stretch, unit)
}

fn with_axis_length(params: &PartParams, axis: PartAxis, length: f64) -> PartParams {
    let mut params = params.clone();
    match (&mut params, axis) {
        (PartParams::Board(board), PartAxis::Length) => board.length = length,
        (PartParams::Panel(panel), PartAxis::Length) => panel.length = length,
        (PartParams::Panel(panel), PartAxis::Width) => panel.width = length,
        (PartParams::Board(_), PartAxis::Width) => unreachable!(),
    }
    params
}

pub(crate) fn resized_transform(
    transform: DMat4,
    old_size: DVec3,
    new_size: DVec3,
    axis: PartAxis,
    hold: Hold,
) -> DMat4 {
    let index = axis_index(axis);
    let axis_column = column(transform, index);
    let (stretch, unit) = stretch(axis_column);
    let old_real = old_size[index] * stretch;
    let new_real = new_size[index];
    let factor = match hold {
        Hold::Start => 0.0,
        Hold::End => 1.0,
        Hold::Center => 0.5,
    };
    let shift = unit * ((old_real - new_real) * factor);
    let mut out = transform;
    set_column(&mut out, index, unit);
    out.w_axis = (out.w_axis.truncate() + shift).extend(out.w_axis.w);
    out
}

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
        let location = self
            .instance_location(instance)
            .ok_or(ModelError::UnknownInstance(instance))?;
        let placed = self
            .body(location)
            .and_then(|body| body.instance(instance))
            .ok_or(ModelError::UnknownInstance(instance))?;
        let params = self
            .board_params(placed.definition)
            .ok_or(ModelError::NotBoard(placed.definition))?;
        let size = self.board_size(params)?;
        let scale = DVec3::new(
            placed.transform.x_axis.truncate().length(),
            placed.transform.y_axis.truncate().length(),
            placed.transform.z_axis.truncate().length(),
        );
        Ok(size * scale)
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
        if (resize.axis == PartAxis::Width && matches!(old_params, PartParams::Board(_)))
            || !resize.change.is_finite()
        {
            return Err(ModelError::BadBoard);
        }
        if resize.change.abs() <= LINEAR_TOL {
            return Ok((old_params, placed.transform));
        }
        let index = axis_index(resize.axis);
        let old_size = self.board_size(&old_params)?;
        let axis_column = column(placed.transform, index);
        let (stretch, _) = stretch(axis_column);
        let new_length = old_size[index] * stretch + resize.change;
        let new_params = with_axis_length(&old_params, resize.axis, new_length);
        let new_size = self.board_size(&new_params)?;
        let transform = resized_transform(
            placed.transform,
            old_size,
            new_size,
            resize.axis,
            resize.hold,
        );
        Ok((new_params, transform))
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
        let (requested, _) = self.resized_part(instance, resize)?;
        if resize.change.abs() <= LINEAR_TOL {
            return Ok(());
        }
        let location = self
            .instance_location(instance)
            .ok_or(ModelError::UnknownInstance(instance))?;
        let placed = self
            .body(location)
            .and_then(|body| body.instance(instance))
            .cloned()
            .ok_or(ModelError::UnknownInstance(instance))?;
        let definition = placed.definition;
        let old_params = self
            .board_params(definition)
            .ok_or(ModelError::NotBoard(definition))?
            .clone();
        let old_size = self.board_size(&old_params)?;
        let profile = self
            .stock_item(old_params.stock())
            .and_then(|item| item.profile.clone());
        let untouched = self.board_shape_is_untouched(definition, profile.as_deref());
        let existing = self.find_board_definition(&requested);
        let only_instance = self.instances_of(definition).len() == 1;
        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<(), ModelError> {
            let final_definition = if let Some(target) = existing {
                self.set_board_params(instance, &requested, &mut local)?;
                target
            } else if only_instance && untouched {
                let new_size = self.board_size(&requested)?;
                let corners = {
                    let item = self
                        .stock_item(requested.stock())
                        .expect("stock checked by resized_part");
                    board_shape(new_size, &requested, item).0
                };
                let record = ModelRecord::Stock(StockRecord::SetBoard {
                    definition,
                    from: Some(old_params.clone()),
                    to: Some(requested.clone()),
                });
                self.apply(&record)?;
                local.records.push(record);
                self.move_board_corners(definition, corners, &mut local)?;
                definition
            } else {
                let old_materials = if untouched {
                    let body = BodyId::Definition(definition);
                    self.body(body)
                        .map(|body| {
                            body.geometry()
                                .faces()
                                .map(|(face, _)| body.face_materials(face))
                                .collect::<Vec<FaceMaterials>>()
                        })
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                self.set_board_params(instance, &requested, &mut local)?;
                let new_definition = self
                    .body(location)
                    .and_then(|body| body.instance(instance))
                    .map(|instance| instance.definition)
                    .ok_or(ModelError::UnknownInstance(instance))?;
                if untouched {
                    let new_body = BodyId::Definition(new_definition);
                    let new_faces: Vec<_> = self
                        .body(new_body)
                        .ok_or(ModelError::MissingBody(new_body))?
                        .geometry()
                        .faces()
                        .map(|(face, _)| face)
                        .collect();
                    for (materials, face) in old_materials.into_iter().zip(new_faces) {
                        if materials != FaceMaterials::default() {
                            self.set_face_materials(new_body, face, materials, &mut local)?;
                        }
                    }
                }
                new_definition
            };
            let final_params = self
                .board_params(final_definition)
                .ok_or(ModelError::NotBoard(final_definition))?
                .clone();
            let final_size = self.board_size(&final_params)?;
            let final_transform = resized_transform(
                placed.transform,
                old_size,
                final_size,
                resize.axis,
                resize.hold,
            );
            if final_transform != placed.transform {
                let mut updated = self
                    .body(location)
                    .and_then(|body| body.instance(instance))
                    .cloned()
                    .ok_or(ModelError::UnknownInstance(instance))?;
                updated.transform = final_transform;
                self.set_instance(location, instance, updated, &mut local)?;
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {
                log.records.extend(local.records);
                Ok(())
            }
            Err(error) => {
                let _ = self.apply_edit(&local.inverse());
                Err(error)
            }
        }
    }
}
