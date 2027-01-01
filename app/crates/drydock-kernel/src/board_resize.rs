// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Resizing a placed board or panel from one end: the stored length (a panel's width too)
//! changes, not the instance's scale, and the end that is held stays where it is.
//!
//! Behaviour: `docs/specs/m21-stock-resize-kernel.md`. Definition axes and end cuts: `board`.
//!
//! Changes are lengths in the coordinates of the body the part is placed in. The change is
//! applied once: nothing about it is stored, and the new size is a plain number.

use std::collections::HashSet;

use glam::{DMat4, DVec3};

use crate::board::{PartParams, board_shape, params_match};
use crate::geom::LINEAR_TOL;
use crate::model::{
    BodyId, DefinitionId, FaceMaterials, InstanceId, Model, ModelEdit, ModelError, ModelRecord,
};
use crate::stock_items::StockRecord;

/// A set of copies that get the same new values in `Model::set_parts_params`.
struct Unit {
    definition: DefinitionId,
    new_params: PartParams,
    instances: Vec<InstanceId>,
}

/// The definition a unit's first instance sits on now, or the one it was requested from.
fn unit_definition(model: &Model, unit: &Unit) -> DefinitionId {
    model
        .instance_location(unit.instances[0])
        .and_then(|location| {
            model
                .body(location)
                .and_then(|body| body.instance(unit.instances[0]))
        })
        .map(|placed| placed.definition)
        .unwrap_or(unit.definition)
}

/// The definitions about to change. Only definitions of undone units count: each must have every
/// instance of it, in any body, belonging to an undone unit (so no copy stays on it), and no
/// undone unit on it may have new values matching its present ones. `now` gives each unit's
/// definition (`None` for a done one).
fn definitions_about_to_change(
    model: &Model,
    units: &[Unit],
    done: &[bool],
    now: &[Option<DefinitionId>],
) -> HashSet<DefinitionId> {
    let in_undone_unit: HashSet<InstanceId> = units
        .iter()
        .enumerate()
        .filter(|(index, _)| !done[*index])
        .flat_map(|(_, unit)| unit.instances.iter().copied())
        .collect();
    model
        .board_definitions()
        .filter(|&(definition, params)| {
            now.contains(&Some(definition))
                && model
                    .instances_of(definition)
                    .iter()
                    .all(|(_, id)| in_undone_unit.contains(id))
                && !units.iter().enumerate().any(|(index, unit)| {
                    !done[index]
                        && now[index] == Some(definition)
                        && params_match(&unit.new_params, params)
                })
        })
        .map(|(definition, _)| definition)
        .collect()
}

fn axis_index(axis: PartAxis) -> usize {
    match axis {
        PartAxis::Length => 0,
        PartAxis::Width => 1,
    }
}

pub(crate) fn column(transform: DMat4, index: usize) -> DVec3 {
    match index {
        0 => transform.x_axis.truncate(),
        1 => transform.y_axis.truncate(),
        2 => transform.z_axis.truncate(),
        _ => unreachable!(),
    }
}

pub(crate) fn set_column(transform: &mut DMat4, index: usize, value: DVec3) {
    let value = value.extend(0.0);
    match index {
        0 => transform.x_axis = value,
        1 => transform.y_axis = value,
        2 => transform.z_axis = value,
        _ => unreachable!(),
    }
}

pub(crate) fn stretch(axis_column: DVec3) -> (f64, DVec3) {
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

pub(crate) fn with_axis_length(params: &PartParams, axis: PartAxis, length: f64) -> PartParams {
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
        let location = self
            .instance_location(instance)
            .ok_or(ModelError::UnknownInstance(instance))?;
        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<(), ModelError> {
            self.set_board_params(instance, params, &mut local)?;
            let mut updated = self
                .body(location)
                .and_then(|body| body.instance(instance))
                .cloned()
                .ok_or(ModelError::UnknownInstance(instance))?;
            let mut transform = updated.transform;
            let mut changed = false;
            for (index, &is_real) in real.iter().enumerate() {
                if !is_real {
                    continue;
                }
                let axis_column = column(transform, index);
                let (stretch, unit) = stretch(axis_column);
                if stretch != 1.0 && stretch != 0.0 {
                    set_column(&mut transform, index, unit);
                    changed = true;
                }
            }
            if changed {
                updated.transform = transform;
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

    /// Give each instance its new values without touching transforms: the definition rules of
    /// `resize_part` and `resize_parts`. Requests must not list an instance twice. Appends the
    /// changes to `log`; on error it undoes its own changes and appends nothing to `log`.
    pub(crate) fn set_parts_params(
        &mut self,
        requests: &[(InstanceId, PartParams)],
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let mut units: Vec<Unit> = Vec::new();
        for (instance, new_params) in requests {
            let Some(location) = self.instance_location(*instance) else {
                return Err(ModelError::UnknownInstance(*instance));
            };
            let definition = self
                .body(location)
                .and_then(|body| body.instance(*instance))
                .map(|placed| placed.definition)
                .ok_or(ModelError::UnknownInstance(*instance))?;
            if let Some(unit) = units.iter_mut().find(|unit| {
                unit.definition == definition && params_match(&unit.new_params, new_params)
            }) {
                unit.instances.push(*instance);
            } else {
                units.push(Unit {
                    definition,
                    new_params: new_params.clone(),
                    instances: vec![*instance],
                });
            }
        }

        let mut done = vec![false; units.len()];
        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<(), ModelError> {
            while done.iter().any(|&d| !d) {
                // What each undone unit sits on now, and which undone unit it waits for: one
                // whose definition's present values match the unit's new ones.
                let now: Vec<Option<DefinitionId>> = units
                    .iter()
                    .enumerate()
                    .map(|(index, unit)| (!done[index]).then(|| unit_definition(self, unit)))
                    .collect();
                let waits: Vec<Option<usize>> = units
                    .iter()
                    .enumerate()
                    .map(|(index, unit)| {
                        if done[index] {
                            return None;
                        }
                        (0..units.len()).find(|&other| {
                            !done[other]
                                && other != index
                                && now[other] != now[index]
                                && self
                                    .board_params(now[other].expect("an undone unit"))
                                    .is_some_and(|params| params_match(params, &unit.new_params))
                        })
                    })
                    .collect();

                let batch = match waits
                    .iter()
                    .enumerate()
                    .find(|&(index, wait)| !done[index] && wait.is_none())
                    .map(|(index, _)| index)
                {
                    // The first undone unit that doesn't wait.
                    Some(index) => vec![index],
                    None => {
                        // If all wait: the first whose new values are found on a definition
                        // that is not about to change. It joins that one.
                        let about = definitions_about_to_change(self, &units, &done, &now);
                        match units.iter().enumerate().find(|&(index, unit)| {
                            !done[index]
                                && self
                                    .find_board_definition_skipping(&unit.new_params, &about)
                                    .is_some()
                        }) {
                            Some((index, _)) => vec![index],
                            // If there is none: a ring. From the first undone unit, go to the
                            // unit it waits for, and on, until a unit comes up a second time;
                            // the units from there on are the ring (those before it only lead
                            // into it). Do all of the ring, one after the other, before going
                            // back to the first.
                            None => {
                                let start = (0..units.len())
                                    .find(|&index| !done[index])
                                    .expect("an undone unit");
                                let mut trail = Vec::new();
                                let mut at = start;
                                loop {
                                    match trail.iter().position(|&earlier| earlier == at) {
                                        Some(first) => break trail[first..].to_vec(),
                                        None => {
                                            trail.push(at);
                                            at = waits[at].expect("every unit waits here");
                                        }
                                    }
                                }
                            }
                        }
                    }
                };

                for index in batch {
                    let unit = &units[index];
                    let first_instance = unit.instances[0];
                    let location = self
                        .instance_location(first_instance)
                        .ok_or(ModelError::UnknownInstance(first_instance))?;
                    let definition = self
                        .body(location)
                        .and_then(|body| body.instance(first_instance))
                        .map(|placed| placed.definition)
                        .ok_or(ModelError::UnknownInstance(first_instance))?;
                    let all_in_unit = {
                        let instances = self.instances_of(definition);
                        let ids: HashSet<InstanceId> =
                            instances.iter().map(|&(_, id)| id).collect();
                        ids.len() == unit.instances.len()
                            && unit.instances.iter().all(|instance| ids.contains(instance))
                    };
                    let old_params = self
                        .board_params(definition)
                        .ok_or(ModelError::NotBoard(definition))?
                        .clone();
                    let profile = self
                        .stock_item(old_params.stock())
                        .and_then(|item| item.profile.clone());
                    let untouched = self.board_shape_is_untouched(definition, profile.as_deref());
                    // The definitions about to change, worked out anew for this unit. A unit
                    // never joins one, other than its own: every lookup passes those over.
                    let now: Vec<Option<DefinitionId>> = units
                        .iter()
                        .enumerate()
                        .map(|(other, unit)| (!done[other]).then(|| unit_definition(self, unit)))
                        .collect();
                    let mut skip = definitions_about_to_change(self, &units, &done, &now);
                    skip.remove(&definition);
                    let existing = self.find_board_definition_skipping(&unit.new_params, &skip);
                    if all_in_unit && untouched && existing.is_none() {
                        let new_params = unit.new_params.clone();
                        let new_size = self.board_size(&new_params)?;
                        let corners = {
                            let item = self
                                .stock_item(new_params.stock())
                                .ok_or(ModelError::MissingStock(new_params.stock()))?;
                            board_shape(new_size, &new_params, item).0
                        };
                        let record = ModelRecord::Stock(StockRecord::SetBoard {
                            definition,
                            from: Some(old_params),
                            to: Some(new_params),
                        });
                        self.apply(&record)?;
                        local.records.push(record);
                        self.move_board_corners(definition, corners, &mut local)?;
                    } else {
                        for &instance in &unit.instances {
                            self.set_part_params_one(
                                instance,
                                &unit.new_params,
                                &skip,
                                &mut local,
                            )?;
                        }
                    }
                    done[index] = true;
                    // Left behind: a definition that holds a guide can't be removed when its
                    // last instance leaves; it would keep its values and match another
                    // definition. When the definition the unit had still has values but no
                    // instances, turn it freeform if another undone unit's new values match
                    // it, or another definition does.
                    if let Some(params) = self
                        .board_params(definition)
                        .cloned()
                        .filter(|_| self.instances_of(definition).is_empty())
                    {
                        let matched =
                            units.iter().enumerate().any(|(other, unit)| {
                                !done[other] && params_match(&unit.new_params, &params)
                            }) || self.board_definitions().any(|(other, other_params)| {
                                other != definition && params_match(other_params, &params)
                            });
                        if matched {
                            self.turn_freeform(definition, &mut local)?;
                        }
                    }
                }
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

    fn set_part_params_one(
        &mut self,
        instance: InstanceId,
        requested: &PartParams,
        skip: &HashSet<DefinitionId>,
        local: &mut ModelEdit,
    ) -> Result<(), ModelError> {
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
        let profile = self
            .stock_item(old_params.stock())
            .and_then(|item| item.profile.clone());
        let untouched = self.board_shape_is_untouched(definition, profile.as_deref());
        let existing = self.find_board_definition_skipping(requested, skip);
        let only_instance = self.instances_of(definition).len() == 1;
        if existing.is_some() {
            self.set_board_params_skipping(instance, requested, local, skip)?;
        } else if only_instance && untouched {
            let new_size = self.board_size(requested)?;
            let corners = {
                let item = self
                    .stock_item(requested.stock())
                    .expect("stock checked by resized_part");
                board_shape(new_size, requested, item).0
            };
            let record = ModelRecord::Stock(StockRecord::SetBoard {
                definition,
                from: Some(old_params.clone()),
                to: Some(requested.clone()),
            });
            self.apply(&record)?;
            local.records.push(record);
            self.move_board_corners(definition, corners, local)?;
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
            self.set_board_params_skipping(instance, requested, local, skip)?;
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
                        self.set_face_materials(new_body, face, materials, local)?;
                    }
                }
            }
        }
        Ok(())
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
        let old_params = self
            .board_params(placed.definition)
            .ok_or(ModelError::NotBoard(placed.definition))?
            .clone();
        let old_size = self.board_size(&old_params)?;
        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<(), ModelError> {
            self.set_parts_params(&[(instance, requested)], &mut local)?;
            let location = self
                .instance_location(instance)
                .ok_or(ModelError::UnknownInstance(instance))?;
            let placed_now = self
                .body(location)
                .and_then(|body| body.instance(instance))
                .cloned()
                .ok_or(ModelError::UnknownInstance(instance))?;
            let final_params = self
                .board_params(placed_now.definition)
                .ok_or(ModelError::NotBoard(placed_now.definition))?
                .clone();
            let final_size = self.board_size(&final_params)?;
            let final_transform = resized_transform(
                placed.transform,
                old_size,
                final_size,
                resize.axis,
                resize.hold,
            );
            if final_transform != placed_now.transform {
                let mut updated = placed_now;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::BoardParams;
    use crate::stock_items::StockItem;

    fn placed_definition(model: &Model, instance: InstanceId) -> DefinitionId {
        model
            .instance_location(instance)
            .and_then(|location| model.body(location))
            .and_then(|body| body.instance(instance))
            .map(|placed| placed.definition)
            .expect("the instance is placed")
    }

    #[test]
    fn a_part_joins_an_unused_definition_of_its_new_size() {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        let stock = model
            .add_stock_item(StockItem::board("2x4", 0.0381, 0.0889), &mut log)
            .unwrap();
        let first = model
            .add_board(
                BodyId::Root,
                &BoardParams::new(stock, 1.0).into(),
                DMat4::IDENTITY,
                &mut log,
            )
            .unwrap();
        let second = model
            .add_board(
                BodyId::Root,
                &BoardParams::new(stock, 2.0).into(),
                DMat4::from_translation(DVec3::new(4.0, 0.0, 0.0)),
                &mut log,
            )
            .unwrap();
        let definition = placed_definition(&model, second);
        model
            .remove_instance(BodyId::Root, second, &mut log)
            .unwrap();
        // The definition of the undone unit stays, with its values, although nothing sits on it.
        assert!(model.board_params(definition).is_some());
        model
            .resize_part(
                first,
                &PartResize::new(PartAxis::Length, Hold::Start, 1.0),
                &mut log,
            )
            .unwrap();
        assert_eq!(placed_definition(&model, first), definition);
        assert_eq!(model.board_definitions().count(), 1);
    }
}
