// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Generated models and cursor positions for the speed example (`docs/specs/m17-bench.md`).
//! Nothing here is random: the same size always gives the same model, ids included.

use drydock::editor::{SNAP_RADIUS_PX, Viewport};
use drydock_kernel::infer::Probe;
use drydock_kernel::model::{BodyId, DefinitionInfo, Instance, Model, ModelEdit};
use drydock_kernel::topology::{Context, EdgeUse, Edit, Face, Loop};
use drydock_view::{Camera, Projection};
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
    let n = size.squares;
    for layer in 0..size.layers {
        let z = layer as f64 * LAYER_GAP;
        let mut vs = Vec::with_capacity((n + 1) * (n + 1));
        for y in 0..=n {
            for x in 0..=n {
                vs.push(ctx.insert_vertex(DVec3::new(x as f64, y as f64, z), log));
            }
        }
        let at = |x: usize, y: usize| y * (n + 1) + x;
        let mut horizontal = Vec::with_capacity(n * (n + 1));
        for y in 0..=n {
            for x in 0..n {
                horizontal.push(
                    ctx.insert_edge(vs[at(x, y)], vs[at(x + 1, y)], log)
                        .unwrap(),
                );
            }
        }
        let mut vertical = Vec::with_capacity(n * (n + 1));
        for y in 0..n {
            for x in 0..=n {
                vertical.push(
                    ctx.insert_edge(vs[at(x, y)], vs[at(x, y + 1)], log)
                        .unwrap(),
                );
            }
        }
        for y in 0..n {
            for x in 0..n {
                let bottom = horizontal[y * n + x];
                let top = horizontal[(y + 1) * n + x];
                let left = vertical[y * (n + 1) + x];
                let right = vertical[y * (n + 1) + x + 1];
                // Even layers look up, odd ones down, so the overhang tint has faces to tint.
                let uses = if layer % 2 == 0 {
                    vec![
                        EdgeUse::forward(bottom),
                        EdgeUse::forward(right),
                        EdgeUse::backward(top),
                        EdgeUse::backward(left),
                    ]
                } else {
                    vec![
                        EdgeUse::forward(left),
                        EdgeUse::forward(top),
                        EdgeUse::backward(right),
                        EdgeUse::backward(bottom),
                    ]
                };
                ctx.insert_face(
                    Face {
                        outer: Loop { uses },
                        inner: Vec::new(),
                    },
                    log,
                )
                .unwrap();
            }
        }
    }
}

/// The stack as loose geometry in the root body.
pub fn stacked(size: &Size) -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    model
        .edit_geometry(BodyId::Root, &mut log, |ctx, log| fill(ctx, size, log))
        .unwrap();
    model
}

/// The stack as one component, with `copies` instances side by side along x, one meter apart,
/// the first at the origin. The root body has no geometry of its own.
pub fn placed(size: &Size) -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    let definition = model.add_definition(
        DefinitionInfo {
            name: "Stack".to_string(),
            group: false,
        },
        &mut log,
    );
    model
        .edit_geometry(BodyId::Definition(definition), &mut log, |ctx, log| {
            fill(ctx, size, log)
        })
        .unwrap();
    for i in 0..size.copies {
        let transform =
            DMat4::from_translation(DVec3::new(i as f64 * (size.squares + 1) as f64, 0.0, 0.0));
        model
            .add_instance(
                BodyId::Root,
                Instance {
                    definition,
                    transform,
                    name: format!("Stack {}", i + 1),
                    material: None,
                },
                &mut log,
            )
            .unwrap();
    }
    model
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
    let m = size.squares / 2;
    let (x, y) = match hover {
        Hover::Corner => (m as f64, m as f64),
        Hover::Edge => (m as f64 + 0.25, m as f64),
        Hover::Face => (m as f64 + 0.5, m as f64 + 0.5),
        Hover::Ground => (-2.0, -2.0),
    };
    Probe {
        cursor: DVec2::new(x, y) * PIXELS_PER_METER,
        origin: DVec3::new(x, y, top(size) + 1.0),
        dir: DVec3::new(0.0, 0.0, -1.0),
        parallel: true,
        project: &project,
        radius: SNAP_RADIUS_PX,
        anchor: None,
        axes: [DVec3::X, DVec3::Y, DVec3::Z],
        centers: &[],
        lock: None,
    }
}

/// The real camera and the pixel its target appears at for the camera-projection hover
/// cases: straight down on the middle of the middle square of the top layer, 1920 by 1080.
pub fn camera_view(size: &Size, parallel: bool) -> (Viewport, DVec2) {
    let m = size.squares / 2;
    let target = DVec3::new(m as f64 + 0.5, m as f64 + 0.5, top(size));
    let view = Viewport {
        camera: Camera {
            target,
            distance: size.squares as f64,
            yaw: -std::f64::consts::FRAC_PI_2,
            pitch: std::f64::consts::FRAC_PI_2,
            fov_y: std::f64::consts::PI / 4.0,
            projection: if parallel {
                Projection::Parallel
            } else {
                Projection::Perspective
            },
        },
        size_px: (1920.0, 1080.0),
    };
    let cursor = view.project(target).expect("the target is in view");
    (view, cursor)
}

/// Height of the top layer, where the lines are drawn.
fn top(size: &Size) -> f64 {
    (size.layers - 1) as f64 * LAYER_GAP
}

/// A diagonal of the middle square of the top layer: one new edge, one face split in two.
pub fn short_line(size: &Size) -> (DVec3, DVec3) {
    let m = size.squares / 2;
    let z = top(size);
    (
        DVec3::new(m as f64, m as f64, z),
        DVec3::new(m as f64 + 1.0, m as f64 + 1.0, z),
    )
}

/// Across the whole top layer through the middle of a row of squares, from outer edge to outer
/// edge: splits `squares` faces and `squares + 1` edges.
pub fn long_line(size: &Size) -> (DVec3, DVec3) {
    let m = size.squares / 2;
    let z = top(size);
    (
        DVec3::new(0.0, m as f64 + 0.5, z),
        DVec3::new(size.squares as f64, m as f64 + 0.5, z),
    )
}
