// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Cut list: the parts of a model (component and group instances with faces of their own),
//! their sizes, names and materials, grouped into rows with quantities
//! (`docs/specs/m14-cutlist.md`).

use glam::DVec3;

use crate::model::{DefinitionId, InstanceId, MaterialId, Model};

/// What a cut list covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Every instance in the root body.
    Model,
    /// These root-level instances (and everything inside them). Ids that are not instances
    /// of the root body are ignored; repeats count once; the order doesn't matter.
    Instances(Vec<InstanceId>),
}

/// One part: an instance whose definition has faces of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The instance's name, or its definition's name when the instance's is empty.
    pub name: String,
    pub definition: DefinitionId,
    /// The instances from a root-level instance down to this part's own instance (last).
    pub path: Vec<InstanceId>,
    /// The material covering the most of the part's own face area on the front side.
    pub material: Option<MaterialId>,
    /// Length, width and thickness in meters (`x >= y >= z`).
    pub size: DVec3,
}

/// Parts with the same name, material and size, counted.
#[derive(Clone, Debug, PartialEq)]
pub struct CutRow {
    pub name: String,
    pub material: Option<MaterialId>,
    /// Length, width and thickness in meters (`x >= y >= z`).
    pub size: DVec3,
    pub quantity: usize,
}

/// The parts in `scope`, in walk order (depth first, ascending instance id at each level).
pub fn parts(model: &Model, scope: &Scope) -> Vec<Part> {
    let _ = (model, scope);
    unimplemented!()
}

/// The parts in `scope` grouped into rows, in cut list order.
pub fn cut_list(model: &Model, scope: &Scope) -> Vec<CutRow> {
    let _ = (model, scope);
    unimplemented!()
}
