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

/// One line of the materials list. Every number is raw, in meters, square meters or board feet;
/// unit formatting belongs to the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialLine {
    /// Board stock (also rows with no material, as `material: None`).
    Boards {
        material: Option<MaterialId>,
        /// Sum of quantity x length x width x thickness in inches / 144.
        board_feet: f64,
        /// `(thickness, total length)` in meters: the sum of quantity x length of the rows of
        /// that thickness, thicknesses within `LINEAR_TOL` merged (listed as the smallest of
        /// the group), ascending.
        length_by_thickness: Vec<(f64, f64)>,
    },
    /// Sheet stock of one thickness.
    Sheets {
        material: MaterialId,
        /// The group's thickness in meters (the smallest of the group).
        thickness: f64,
        /// `ceil(area / sheet area)`; 0 when no part fits.
        sheets: usize,
        /// Total face area (length x width x quantity) in square meters of the parts that fit.
        area: f64,
        /// Names of rows whose part is larger than the sheet in both orientations; they are
        /// left out of `area` and `sheets`. Ascending, no repeats.
        oversize_parts: Vec<String>,
    },
}

/// The materials list for cut list `rows` (see `docs/specs/m14-materials-list.md`).
pub fn materials_list(model: &Model, rows: &[CutRow]) -> Vec<MaterialLine> {
    let _ = (model, rows);
    unimplemented!()
}
