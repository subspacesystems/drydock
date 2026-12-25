// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Drawing into a plane that already holds a lot (`docs/specs/m17-sticky-speed.md`).
//! That the result is unchanged is checked in `sticky_speed_props.rs`.

use std::sync::mpsc;
use std::time::Duration;

use drydock_kernel::model::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::topology::*;
use drydock_kernel::units::Unit;
use glam::DVec3;

fn v(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.0)
}

/// Runs `f` on a thread with `stack` bytes of stack, and fails when it takes over a minute.
/// The limit is far from both sides: these take a second or two in a debug build, and took
/// many minutes with a test of every face against every region.
fn within_a_minute<R: Send + 'static>(stack: usize, f: impl FnOnce() -> R + Send + 'static) -> R {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || send.send(f()))
        .unwrap();
    receive
        .recv_timeout(Duration::from_secs(60))
        .expect("done within a minute")
}

/// An `n` × `n` grid of unit squares sharing their edges, made without `add_edge`.
fn grid(n: usize, ctx: &mut Context, log: &mut Edit) {
    let mut corners = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            corners.push(ctx.insert_vertex(v(x as f64, y as f64), log));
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

const SQUARES: usize = 100;
const BIG_STACK: usize = 256 << 20;

#[test]
fn a_short_line_into_ten_thousand_squares_is_quick() {
    let (faces, chain) = within_a_minute(BIG_STACK, || {
        let mut ctx = Context::new();
        let mut log = Edit::new();
        grid(SQUARES, &mut ctx, &mut log);
        let chain = ctx.add_edge(v(50.0, 50.0), v(51.0, 51.0), &mut log);
        (ctx.face_count(), chain.unwrap())
    });
    assert_eq!(faces, SQUARES * SQUARES + 1);
    let split = FaceId((50 * SQUARES + 50) as u64);
    let origins: Vec<_> = chain.faces.iter().map(|(_, old)| *old).collect();
    assert_eq!(origins, [Some(split); 2]);
}

#[test]
fn a_line_across_ten_thousand_squares_is_quick() {
    let (faces, chain) = within_a_minute(BIG_STACK, || {
        let mut ctx = Context::new();
        let mut log = Edit::new();
        grid(SQUARES, &mut ctx, &mut log);
        let chain = ctx.add_edge(v(0.0, 50.5), v(SQUARES as f64, 50.5), &mut log);
        (ctx.face_count(), chain.unwrap())
    });
    assert_eq!(faces, SQUARES * SQUARES + SQUARES);
    assert_eq!(chain.edges.len(), SQUARES);
    // Every square of the row in two, in the order of the old faces.
    let origins: Vec<_> = chain.faces.iter().map(|(_, old)| old.unwrap().0).collect();
    let row = (50 * SQUARES) as u64;
    let expected: Vec<u64> = (0..2 * SQUARES as u64).map(|i| row + i / 2).collect();
    assert_eq!(origins, expected);
}

/// Many separate outlines in one plane, as text or an imported drawing has.
#[test]
fn a_line_among_separate_squares_is_quick() {
    const SIDE: usize = 60;
    let (faces, made) = within_a_minute(BIG_STACK, || {
        let mut ctx = Context::new();
        let mut log = Edit::new();
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (x, y) = (2.0 * x as f64, 2.0 * y as f64);
                let corners = [v(x, y), v(x + 1.0, y), v(x + 1.0, y + 1.0), v(x, y + 1.0)]
                    .map(|p| ctx.insert_vertex(p, &mut log));
                let uses = (0..4)
                    .map(|i| {
                        let e = ctx.insert_edge(corners[i], corners[(i + 1) % 4], &mut log);
                        EdgeUse::forward(e.unwrap())
                    })
                    .collect();
                let face = Face {
                    outer: Loop { uses },
                    inner: Vec::new(),
                };
                ctx.insert_face(face, &mut log).unwrap();
            }
        }
        let chain = ctx.add_edge(v(60.0, 60.0), v(61.0, 61.0), &mut log);
        (ctx.face_count(), chain.unwrap().faces.len())
    });
    assert_eq!((faces, made), (SIDE * SIDE + 1, 2));
}

/// A drawing with a long outline: following it must not take stack for every vertex.
#[test]
fn drawing_on_a_very_long_outline_does_not_run_out_of_stack() {
    const CORNERS: usize = 30_000;
    let faces = within_a_minute(1 << 20, || {
        let mut ctx = Context::new();
        let mut log = Edit::new();
        let corners: Vec<VertexId> = (0..CORNERS)
            .map(|i| {
                let angle = std::f64::consts::TAU * i as f64 / CORNERS as f64;
                ctx.insert_vertex(v(angle.cos(), angle.sin()) * 1000.0, &mut log)
            })
            .collect();
        let uses = (0..CORNERS)
            .map(|i| {
                let e = ctx.insert_edge(corners[i], corners[(i + 1) % CORNERS], &mut log);
                EdgeUse::forward(e.unwrap())
            })
            .collect();
        let face = Face {
            outer: Loop { uses },
            inner: Vec::new(),
        };
        ctx.insert_face(face, &mut log).unwrap();
        ctx.add_edge(v(1000.0, 0.0), v(-1000.0, 0.0), &mut log)
            .unwrap();
        ctx.face_count()
    });
    assert_eq!(faces, 2);
}

/// A model with a square and, apart from it, two edges that cross without a vertex.
fn model_with_a_fault() -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    model
        .edit_geometry(BodyId::Root, &mut log, |ctx, log| {
            grid(1, ctx, log);
            for (a, b) in [(v(10.0, 0.0), v(12.0, 2.0)), (v(10.0, 2.0), v(12.0, 0.0))] {
                let (a, b) = (ctx.insert_vertex(a, log), ctx.insert_vertex(b, log));
                ctx.insert_edge(a, b, log).unwrap();
            }
        })
        .unwrap();
    model
}

fn target<'a>(model: &'a mut Model, undo: &'a mut UndoStack) -> Target<'a> {
    Target {
        model,
        body: BodyId::Root,
        undo,
        unit: Unit::Meter,
    }
}

/// `draw_segments` only refuses faults the line itself makes, also when it checks the state
/// before the line only if there is a fault after it.
#[test]
fn faults_that_were_there_before_do_not_stop_a_line() {
    let mut model = model_with_a_fault();
    let before = model.clone();
    let faults = model.validate();
    assert!(!faults.is_empty());
    let mut undo = UndoStack::new();
    let line = [(v(0.0, 0.0), v(1.0, 1.0))];
    let chains = draw_segments(&mut target(&mut model, &mut undo), &line, "Line").unwrap();
    assert_eq!(chains[0].faces.len(), 2);
    assert_eq!(model.validate(), faults);
    assert!(undo.undo(&mut model).is_ok());
    assert_eq!(model.body(BodyId::Root), before.body(BodyId::Root));
}
