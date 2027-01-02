// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Inference on large models (`docs/specs/m17-infer-speed.md`). That the answers are unchanged
//! is checked in `infer_speed_props.rs`.

use std::sync::mpsc;
use std::time::Duration;

use drydock_kernel::editpath::EditPath;
use drydock_kernel::infer::*;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec2, DVec3};

/// Runs `f` on a thread and fails when it takes over a minute. The limit is far from both
/// sides: in a debug build these take a few seconds, and took many minutes with a test of
/// every candidate against every face.
fn within_a_minute<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(f()));
    receive
        .recv_timeout(Duration::from_secs(60))
        .expect("done within a minute")
}

/// An `n` × `n` grid of unit squares at height `z`, sharing their edges.
fn grid(n: usize, z: f64, ctx: &mut Context, log: &mut Edit) {
    let mut corners = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            corners.push(ctx.insert_vertex(DVec3::new(x as f64, y as f64, z), log));
        }
    }
    let at = |x: usize, y: usize| corners[y * (n + 1) + x];
    let mut along_x = Vec::new();
    let mut along_y = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            if x < n {
                along_x.push(ctx.insert_edge(at(x, y), at(x + 1, y), log).unwrap());
            }
            if y < n {
                along_y.push(ctx.insert_edge(at(x, y), at(x, y + 1), log).unwrap());
            }
        }
    }
    for y in 0..n {
        for x in 0..n {
            let uses = vec![
                EdgeUse::forward(along_x[y * n + x]),
                EdgeUse::forward(along_y[y * (n + 1) + x + 1]),
                EdgeUse::backward(along_x[(y + 1) * n + x]),
                EdgeUse::backward(along_y[y * (n + 1) + x]),
            ];
            let face = Face {
                outer: Loop { uses },
                inner: Vec::new(),
            };
            ctx.insert_face(face, log).unwrap();
        }
    }
}

/// One square at height `z` over the whole grid and far beyond it.
fn lid(n: usize, z: f64, ctx: &mut Context, log: &mut Edit) -> FaceId {
    let (lo, hi) = (-200.0, n as f64 + 200.0);
    let corners = [(lo, lo), (hi, lo), (hi, hi), (lo, hi)]
        .map(|(x, y)| ctx.insert_vertex(DVec3::new(x, y, z), log));
    let uses = (0..4).map(|i| {
        let edge = ctx.insert_edge(corners[i], corners[(i + 1) % 4], log);
        EdgeUse::forward(edge.unwrap())
    });
    let outer = Loop {
        uses: uses.collect(),
    };
    let inner = Vec::new();
    ctx.insert_face(Face { outer, inner }, log).unwrap()
}

/// Looks straight down at (x, y), `zoom` pixels per meter.
fn down<R>(x: f64, y: f64, zoom: f64, ask: impl FnOnce(&Probe) -> R) -> R {
    let project = move |p: DVec3| Some(DVec2::new(p.x, p.y) * zoom);
    ask(&Probe {
        cursor: DVec2::new(x, y) * zoom,
        origin: DVec3::new(x, y, 50.0),
        dir: DVec3::NEG_Z,
        parallel: true,
        project: &project,
        radius: 10.0,
        anchor: None,
        axes: [DVec3::X, DVec3::Y, DVec3::Z],
        centers: &[],
        lock: None,
    })
}

const N: usize = 60;

/// Three grids of 3,600 squares, and a lid over them when `covered`.
fn stack(covered: bool) -> Context {
    let mut ctx = Context::new();
    let mut log = Edit::new();
    for layer in 0..3 {
        grid(N, f64::from(layer), &mut ctx, &mut log);
    }
    if covered {
        lid(N, 5.0, &mut ctx, &mut log);
    }
    ctx
}

fn with_root(ctx: Context) -> Model {
    let mut model = Model::new();
    model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), |root, _| *root = ctx)
        .unwrap();
    model
}

/// `ctx` as a component, placed twice.
fn with_copies(ctx: Context) -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    let info = DefinitionInfo {
        name: "Stack".to_string(),
        group: false,
    };
    let definition = model.add_definition(info, &mut log);
    model
        .edit_geometry(BodyId::Definition(definition), &mut log, |body, _| {
            *body = ctx;
        })
        .unwrap();
    for i in 0..2 {
        let x = i as f64 * (N as f64 + 5.0);
        let instance = Instance {
            definition,
            transform: DMat4::from_translation(DVec3::new(x, 0.0, 0.0)),
            name: String::new(),
            material: None,
        };
        model
            .add_instance(BodyId::Root, instance, &mut log)
            .unwrap();
    }
    model
}

/// Zoomed out, the whole grid is within the snap radius, and all of it is behind the lid.
fn all_behind_the_lid(model: Model) -> (Option<Inference>, Option<Entity>) {
    within_a_minute(move || {
        let middle = N as f64 / 2.0 + 0.25;
        down(middle, middle, 0.2, |probe| {
            let path = EditPath::root();
            (
                infer_in(&model, &path, true, probe),
                pick_in(&model, &path, true, probe),
            )
        })
    })
}

#[test]
fn thousands_of_hidden_points_in_reach() {
    let ctx = stack(true);
    let cover = ctx.faces().last().unwrap().0;
    let (inferred, picked) = all_behind_the_lid(with_root(ctx));
    let inferred = inferred.unwrap();
    assert_eq!(inferred.snap, Snap::OnFace(cover));
    assert_eq!(inferred.point.z, 5.0);
    assert_eq!(picked, Some(Entity::Face(cover)));
}

#[test]
fn thousands_of_hidden_points_in_reach_in_a_component() {
    let ctx = stack(true);
    let cover = ctx.faces().last().unwrap().0;
    let model = with_copies(ctx);
    let first = model.root().instances().next().unwrap().0;
    let (inferred, picked) = all_behind_the_lid(model);
    assert_eq!(inferred.unwrap().snap, Snap::OnFace(cover));
    assert_eq!(picked, Some(Entity::Instance(first)));
}

/// Zoomed out over the open stack: thousands of points in reach, and nothing in front of the
/// top layer's.
#[test]
fn thousands_of_visible_points_in_reach() {
    let model = with_root(stack(false));
    let inferred = within_a_minute(move || {
        down(30.1, 30.2, 0.2, |probe| {
            infer_in(&model, &EditPath::root(), true, probe)
        })
    });
    let inferred = inferred.unwrap();
    assert!(matches!(inferred.snap, Snap::Endpoint(_)));
    assert_eq!(inferred.point, DVec3::new(30.0, 30.0, 2.0));
}

/// Moving over loose geometry in the root: only the first move after an edit reads the model.
#[test]
fn moves_over_loose_geometry() {
    let model = with_root(stack(false));
    let kinds = within_a_minute(move || {
        let mut kinds = [0; 2];
        for i in 0..500 {
            let x = 5.55 + 0.1 * f64::from(i);
            let hit = down(x, 20.5, 100.0, |probe| {
                infer_in(&model, &EditPath::root(), true, probe)
            });
            match hit.unwrap().snap {
                Snap::OnFace(_) => kinds[0] += 1,
                Snap::Midpoint(_) => kinds[1] += 1,
                other => panic!("{other:?} at {x}"),
            }
        }
        kinds
    });
    assert_eq!(kinds, [400, 100]);
}

/// Two components of three layers each, one shifted against the other so that every edge of one
/// crosses edges of the other: 21,600 crossings.
fn crossed() -> Model {
    let mut model = with_copies(stack(false));
    let (id, mut second) = {
        let (id, instance) = model.root().instances().last().unwrap();
        (id, instance.clone())
    };
    second.transform = DMat4::from_translation(DVec3::new(0.3, 0.3, 0.0));
    model
        .set_instance(BodyId::Root, id, second, &mut ModelEdit::new())
        .unwrap();
    model
}

/// Moving over thousands of crossing edges: the pairs are neither tried one by one nor looked for
/// again on every move (`docs/specs/m22-snap-intersection.md`).
#[test]
fn moves_over_thousands_of_crossings() {
    let model = crossed();
    within_a_minute(move || {
        for i in 0..200 {
            let x = f64::from(i % 50);
            let y = f64::from(i / 50);
            // A red edge of the shifted copy crosses a green one of the other at (x, y + 0.3).
            let hit = down(x + 1.05, y + 1.27, 100.0, |probe| {
                infer_in(&model, &EditPath::root(), true, probe)
            });
            let hit = hit.unwrap();
            assert!(matches!(hit.snap, Snap::Intersection(..)), "{hit:?}");
            assert!(hit.point.distance(DVec3::new(x + 1.0, y + 1.3, 2.0)) < 1e-9);
        }
    });
}

/// Moving with a reference edge and point: a few more looks at every edge, not at every pair, and
/// no second copy of the model (`docs/specs/m22-snap-from-point-kernel.md`).
#[test]
fn moves_with_a_reference() {
    let model = with_copies(stack(false));
    let reference = Reference {
        edge: Some([DVec3::ZERO, DVec3::new(4.0, 3.0, 0.0)]),
        point: Some(DVec3::new(20.3, 7.5, 2.0)),
        point_lock: None,
    };
    within_a_minute(move || {
        for i in 0..200 {
            // Along the green axis from the point, 25 pixels from the nearest edges.
            let y = 20.25 + 0.5 * f64::from(i % 40);
            let hit = down(20.32, y, 100.0, |probe| {
                let probe = Probe {
                    anchor: Some(DVec3::new(3.1, 2.7, 2.0)),
                    ..*probe
                };
                infer_with_reference(&model, &EditPath::root(), true, &probe, &reference)
            });
            let hit = hit.unwrap();
            assert_eq!(
                (hit.snap, hit.from_point),
                (Snap::Along, Some(1)),
                "{hit:?}"
            );
        }
    });
}
