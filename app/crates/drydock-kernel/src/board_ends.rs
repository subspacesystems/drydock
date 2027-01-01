// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Ends of several placed boards and panels that line up, and resizing those parts together:
//! every lined-up end moves by the same distance and the opposite ends stay put.
//!
//! Behaviour: `docs/specs/m21-stock-ends-kernel.md`. Resizing one part: `board_resize`.
//!
//! Only the parts the caller names are looked at or changed. Nothing about the ends or the
//! resize is stored.

use std::collections::HashSet;

use glam::DVec3;

use crate::board::PartParams;
use crate::board_resize::{Hold, PartAxis, PartResize, resized_transform};
use crate::geom::LINEAR_TOL;
use crate::model::{BodyId, InstanceId, Model, ModelEdit, ModelError};

/// Ends line up when they are at most this far apart (m), measured square to them. More than
/// `geom::LINEAR_TOL`, because parts that share a definition may each be that much off.
pub const ALIGN_TOL: f64 = 1e-4;

/// Two directions are the same when their unit vectors differ by at most this; two are square
/// when the dot product of their unit vectors is at most this either way.
pub const ALIGN_ANGLE_TOL: f64 = 1e-6;

/// One end of a placed part: the plane across `axis` at 0 or at the full real size, so for a
/// cut end the plane through its long point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PartEnd {
    pub instance: InstanceId,
    pub axis: PartAxis,
    /// The opposite end, the one that stays when this end moves: `Hold::Start` when this is
    /// the end at the full size, `Hold::End` when it is the end at 0. Never `Hold::Center`.
    pub hold: Hold,
}

/// A side where one end of every part lines up. Points and directions are in the coordinates
/// of the body the parts are placed in.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignedEnds {
    /// Unit vector square to the ends, pointing out of the parts: moving the ends this way
    /// makes every part longer (or wider).
    pub out: DVec3,
    /// The middle of the smallest box around all the ends that is square to the first part.
    pub center: DVec3,
    /// One end of each part, in the order the parts were given.
    pub ends: Vec<PartEnd>,
}

impl AlignedEnds {
    /// The resize of each part, for `Model::resized_part` (a preview) and
    /// `Model::resize_parts`. `change` is added to every part's real size: positive is longer.
    /// The opposite ends stay, or with `about_center` each part's own middle does.
    pub fn resizes(&self, change: f64, about_center: bool) -> Vec<(InstanceId, PartResize)> {
        self.ends
            .iter()
            .map(|end| {
                let hold = if about_center { Hold::Center } else { end.hold };
                (end.instance, PartResize::new(end.axis, hold, change))
            })
            .collect()
    }
}

impl Model {
    /// The sides where all of `parts` line up; empty when there is none. A part given twice
    /// counts once. Empty also when `parts` is empty, or when any of them is unknown, not a
    /// board or panel, in another body than the first, or skewed (its axes as placed aren't
    /// square to each other). In the order of the first part's ends: the end at its full
    /// length, the end at 0, then for a panel the same two of its width.
    pub fn aligned_ends(&self, parts: &[InstanceId]) -> Vec<AlignedEnds> {
        let mut seen = HashSet::new();
        let mut unique = Vec::new();
        for &id in parts {
            if seen.insert(id) {
                unique.push(id);
            }
        }
        if unique.is_empty() {
            return Vec::new();
        }

        struct End {
            axis: PartAxis,
            hold: Hold,
            out: DVec3,
            point: DVec3,
        }
        struct Part {
            instance: InstanceId,
            location: BodyId,
            transform: glam::DMat4,
            size: DVec3,
            columns: [DVec3; 3],
            ends: Vec<End>,
        }

        let mut data = Vec::with_capacity(unique.len());
        for &id in &unique {
            let Some(location) = self.instance_location(id) else {
                return Vec::new();
            };
            let Some(placed) = self.body(location).and_then(|body| body.instance(id)) else {
                return Vec::new();
            };
            let definition = placed.definition;
            let Some(params) = self.board_params(definition).cloned() else {
                return Vec::new();
            };
            let Ok(size) = self.board_size(&params) else {
                return Vec::new();
            };
            if let Some(first) = data.first() {
                let first: &Part = first;
                if location != first.location {
                    return Vec::new();
                }
            }
            let columns = [
                placed.transform.x_axis.truncate(),
                placed.transform.y_axis.truncate(),
                placed.transform.z_axis.truncate(),
            ];
            let mut units = [DVec3::ZERO; 3];
            for (k, column) in columns.iter().enumerate() {
                let length = column.length();
                if length == 0.0 || !length.is_finite() {
                    return Vec::new();
                }
                units[k] = *column / length;
            }
            for i in 0..3 {
                for j in (i + 1)..3 {
                    if units[i].dot(units[j]).abs() > ALIGN_ANGLE_TOL {
                        return Vec::new();
                    }
                }
            }
            let origin = placed.transform.w_axis.truncate();
            let mut ends = vec![
                End {
                    axis: PartAxis::Length,
                    hold: Hold::Start,
                    out: units[0],
                    point: origin + columns[0] * size.x,
                },
                End {
                    axis: PartAxis::Length,
                    hold: Hold::End,
                    out: -units[0],
                    point: origin,
                },
            ];
            if matches!(params, PartParams::Panel(_)) {
                ends.push(End {
                    axis: PartAxis::Width,
                    hold: Hold::Start,
                    out: units[1],
                    point: origin + columns[1] * size.y,
                });
                ends.push(End {
                    axis: PartAxis::Width,
                    hold: Hold::End,
                    out: -units[1],
                    point: origin,
                });
            }
            data.push(Part {
                instance: id,
                location,
                transform: placed.transform,
                size,
                columns: units,
                ends,
            });
        }

        let first = &data[0];
        let mut result = Vec::new();
        for candidate in &first.ends {
            let mut ends = Vec::with_capacity(data.len());
            let mut positions = Vec::with_capacity(data.len());
            let mut corners = Vec::with_capacity(4 * data.len());
            let mut matched = true;
            for part in &data {
                let Some(end) = part
                    .ends
                    .iter()
                    .find(|end| (end.out - candidate.out).length() <= ALIGN_ANGLE_TOL)
                else {
                    matched = false;
                    break;
                };
                ends.push(PartEnd {
                    instance: part.instance,
                    axis: end.axis,
                    hold: end.hold,
                });
                positions.push(end.point.dot(candidate.out));
                let axis = match end.axis {
                    PartAxis::Length => 0,
                    PartAxis::Width => 1,
                };
                let along = if end.hold == Hold::Start {
                    part.size[axis]
                } else {
                    0.0
                };
                let other: Vec<usize> = (0..3).filter(|&k| k != axis).collect();
                for mask in 0..4 {
                    let mut corner = [0.0; 3];
                    corner[axis] = along;
                    corner[other[0]] = if mask & 1 == 0 {
                        0.0
                    } else {
                        part.size[other[0]]
                    };
                    corner[other[1]] = if mask & 2 == 0 {
                        0.0
                    } else {
                        part.size[other[1]]
                    };
                    corners.push(part.transform.transform_point3(DVec3::from_array(corner)));
                }
            }
            if !matched {
                continue;
            }
            let lo = positions.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = positions.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if hi - lo > ALIGN_TOL {
                continue;
            }
            let mut bounds = [(f64::INFINITY, f64::NEG_INFINITY); 3];
            for point in &corners {
                for (k, bound) in bounds.iter_mut().enumerate() {
                    let value = point.dot(first.columns[k]);
                    bound.0 = bound.0.min(value);
                    bound.1 = bound.1.max(value);
                }
            }
            let mut center = DVec3::ZERO;
            for (k, bound) in bounds.iter().enumerate() {
                center += first.columns[k] * ((bound.0 + bound.1) * 0.5);
            }
            result.push(AlignedEnds {
                out: candidate.out,
                center,
                ends,
            });
        }
        result
    }

    /// Resize several parts as one edit: each ends up with the size and place `resize_part`
    /// gives it, and no other instance changes. Copies of one definition that are all resized
    /// alike keep it. Changes of at most `geom::LINEAR_TOL` are left out. Errors (nothing
    /// changes, nothing is appended): `BadBoard` when an instance is listed twice, else the
    /// first part's error in the order given, as `resized_part`.
    pub fn resize_parts(
        &mut self,
        resizes: &[(InstanceId, PartResize)],
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let mut seen = HashSet::new();
        for &(instance, _) in resizes {
            if !seen.insert(instance) {
                return Err(ModelError::BadBoard);
            }
        }

        let mut resolved = Vec::new();
        for &(instance, resize) in resizes {
            let (params, _) = self.resized_part(instance, &resize)?;
            resolved.push((instance, resize, params));
        }
        resolved.retain(|&(_, resize, _)| resize.change.abs() > LINEAR_TOL);

        struct Part {
            instance: InstanceId,
            resize: PartResize,
            transform: glam::DMat4,
            old_size: DVec3,
        }
        let mut parts = Vec::new();
        let mut requests = Vec::new();
        for (instance, resize, params) in resolved {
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
                .ok_or(ModelError::NotBoard(placed.definition))?;
            let old_size = self.board_size(old_params)?;
            parts.push(Part {
                instance,
                resize,
                transform: placed.transform,
                old_size,
            });
            requests.push((instance, params));
        }

        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<(), ModelError> {
            self.set_parts_params(&requests, &mut local)?;
            for part in &parts {
                let location = self
                    .instance_location(part.instance)
                    .ok_or(ModelError::UnknownInstance(part.instance))?;
                let placed = self
                    .body(location)
                    .and_then(|body| body.instance(part.instance))
                    .cloned()
                    .ok_or(ModelError::UnknownInstance(part.instance))?;
                let final_params = self
                    .board_params(placed.definition)
                    .ok_or(ModelError::NotBoard(placed.definition))?
                    .clone();
                let final_size = self.board_size(&final_params)?;
                let final_transform = resized_transform(
                    part.transform,
                    part.old_size,
                    final_size,
                    part.resize.axis,
                    part.resize.hold,
                );
                if final_transform != placed.transform {
                    let mut updated = placed;
                    updated.transform = final_transform;
                    self.set_instance(location, part.instance, updated, &mut local)?;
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
}
