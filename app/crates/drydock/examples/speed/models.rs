// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Generated models and cursor positions for the speed example (`docs/specs/m17-bench.md`).
//! Nothing here is random: the same size always gives the same model, ids included.

// Only while this is a skeleton: delete this with the last `unimplemented!`.
#![allow(unused)]

use drydock_kernel::infer::Probe;
use drydock_kernel::model::{BodyId, DefinitionInfo, Instance, Model, ModelEdit};
use drydock_kernel::topology::{Context, EdgeUse, Edit, Face, Loop};
use glam::{DMat4, DVec2, DVec3};

/// Height between two layers, meters.
pub const LAYER_GAP: f64 = 0.5;

/// Screen pixels per meter in every probe.
pub const PIXELS_PER_METER: f64 = 100.0;

/// How big the generated models are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// Unit squares along each side of a layer. At least 2.
    pub squares: usize,
    /// Layers stacked `LAYER_GAP` apart, the lowest at z = 0. At least 1.
    pub layers: usize,
    /// Instances in the `placed` model. At least 1.
    pub copies: usize,
}

impl Size {
    /// The smallest useful run: seconds, even in a debug build.
    pub const QUICK: Size = Size {
        squares: 6,
        layers: 3,
        copies: 3,
    };
    /// The size the recorded timings use.
    pub const FULL: Size = Size {
        squares: 30,
        layers: 12,
        copies: 4,
    };
}

/// Adds the stack to an empty context: `layers` separate grids of `squares` × `squares` unit
/// squares with corners at (0, 0) and (`squares`, `squares`), neighbors sharing their edges.
/// The lowest layer's faces look up, the next one's down, and so on, so that the overhang tint
/// has faces to tint.
/// Uses `insert_vertex`, `insert_edge` and `insert_face`, not `add_edge`, which would take
/// minutes at full size.
fn fill(ctx: &mut Context, size: &Size, log: &mut Edit) {
    unimplemented!("m17-bench")
}

/// The stack as loose geometry in the root body.
pub fn stacked(size: &Size) -> Model {
    unimplemented!("m17-bench")
}

/// The stack as one component, with `copies` instances side by side along x, one meter apart,
/// the first at the origin. The root body has no geometry of its own.
pub fn placed(size: &Size) -> Model {
    unimplemented!("m17-bench")
}

/// What the cursor is over, seen straight down on the middle of the (first) stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hover {
    /// A corner of the middle square, in every layer at once.
    Corner,
    /// A quarter of the way along an edge of the middle square, clear of its ends and middle.
    Edge,
    /// The center of the middle square: no edge in reach.
    Face,
    /// Beside the model, over the ground.
    Ground,
}

impl Hover {
    pub const ALL: [Hover; 4] = [Hover::Corner, Hover::Edge, Hover::Face, Hover::Ground];
}

fn project(p: DVec3) -> Option<DVec2> {
    Some(DVec2::new(p.x, p.y) * PIXELS_PER_METER)
}

/// The probe the app would make for `hover`: a parallel view straight down, the app's snap
/// radius, no anchor and no lock.
pub fn probe(hover: Hover, size: &Size) -> Probe<'static> {
    unimplemented!("m17-bench")
}

/// Height of the top layer, where the lines are drawn.
fn top(size: &Size) -> f64 {
    (size.layers - 1) as f64 * LAYER_GAP
}

/// A diagonal of the middle square of the top layer: one new edge, one face split in two.
pub fn short_line(size: &Size) -> (DVec3, DVec3) {
    unimplemented!("m17-bench")
}

/// Across the whole top layer through the middle of a row of squares, from outer edge to outer
/// edge: splits `squares` faces and `squares + 1` edges.
pub fn long_line(size: &Size) -> (DVec3, DVec3) {
    unimplemented!("m17-bench")
}
