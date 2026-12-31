// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Ends of several placed boards and panels that line up, and resizing those parts together:
//! every lined-up end moves by the same distance and the opposite ends stay put.
//!
//! Behaviour: `docs/specs/m21-stock-ends-kernel.md`. Resizing one part: `board_resize`.
//!
//! Only the parts the caller names are looked at or changed. Nothing about the ends or the
//! resize is stored.

use glam::DVec3;

use crate::board_resize::{Hold, PartAxis, PartResize};
use crate::model::{InstanceId, Model, ModelEdit, ModelError};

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
        let _ = (change, about_center);
        unimplemented!("m21-stock-ends-kernel")
    }
}

impl Model {
    /// The sides where all of `parts` line up; empty when there is none. A part given twice
    /// counts once. Empty also when `parts` is empty, or when any of them is unknown, not a
    /// board or panel, in another body than the first, or skewed (its axes as placed aren't
    /// square to each other). In the order of the first part's ends: the end at its full
    /// length, the end at 0, then for a panel the same two of its width.
    pub fn aligned_ends(&self, parts: &[InstanceId]) -> Vec<AlignedEnds> {
        let _ = parts;
        unimplemented!("m21-stock-ends-kernel")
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
        let _ = (resizes, log);
        unimplemented!("m21-stock-ends-kernel")
    }
}
