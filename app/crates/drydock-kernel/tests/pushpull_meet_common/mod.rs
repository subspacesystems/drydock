// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Fixtures for an extrude that ends on a facing surface
//! (`docs/specs/m23-extrude-meet-face.md`).

#![allow(dead_code)]

use drydock_kernel::model::*;
use drydock_kernel::pushpull::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::topology::*;
use drydock_kernel::units::Unit;
use glam::DVec3;

fn root(model: &Model) -> &Context {
    model.root().geometry()
}

/// A box `lo..hi` of its own, fronts outward, each corner mapped by `at`. Returns bottom, top,
/// front (-y), back, left (-x), right (+x).
pub fn block(model: &mut Model, lo: DVec3, hi: DVec3, at: impl Fn(DVec3) -> DVec3) -> [FaceId; 6] {
    let p = |x: f64, y: f64, z: f64| at(DVec3::new(x, y, z));
    let points = [
        p(lo.x, lo.y, lo.z),
        p(hi.x, lo.y, lo.z),
        p(hi.x, hi.y, lo.z),
        p(lo.x, hi.y, lo.z),
        p(lo.x, lo.y, hi.z),
        p(hi.x, lo.y, hi.z),
        p(hi.x, hi.y, hi.z),
        p(lo.x, hi.y, hi.z),
    ];
    let loops = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [1, 2, 6, 5],
    ];
    model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), |ctx, log| {
            let vs = points.map(|p| ctx.insert_vertex(p, log));
            loops.map(|l| {
                let uses = (0..4)
                    .map(|i| {
                        let (a, b) = (vs[l[i]], vs[l[(i + 1) % 4]]);
                        let e = match ctx.edge_between(a, b) {
                            Some(e) => e,
                            None => ctx.insert_edge(a, b, log).unwrap(),
                        };
                        if ctx.edge(e).unwrap().ends[0] == a {
                            EdgeUse::forward(e)
                        } else {
                            EdgeUse::backward(e)
                        }
                    })
                    .collect();
                let face = Face {
                    outer: Loop { uses },
                    inner: Vec::new(),
                };
                ctx.insert_face(face, log).unwrap()
            })
        })
        .unwrap()
}

/// Draw the closed outline `points`, as the Line tool does: it splits the faces it lies on.
pub fn outline(model: &mut Model, points: &[DVec3]) {
    let n = points.len();
    let segments: Vec<_> = (0..n).map(|i| (points[i], points[(i + 1) % n])).collect();
    let mut undo = UndoStack::new();
    let mut target = Target {
        model,
        body: BodyId::Root,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &segments, "Line").unwrap();
}

/// The one face whose interior holds `p`, fronting `n`.
pub fn face_at(model: &Model, p: DVec3, n: DVec3) -> FaceId {
    let found = faces_at(model, p, n);
    assert_eq!(found.len(), 1, "faces at {p} fronting {n}: {found:?}");
    found[0]
}

/// The faces fronting `n` whose interior holds `p`.
pub fn faces_at(model: &Model, p: DVec3, n: DVec3) -> Vec<FaceId> {
    let c = root(model);
    c.faces()
        .filter(|(f, face)| {
            let plane = c.face_plane(*f).unwrap();
            plane.normal.dot(n) > 0.999_999
                && plane.signed_distance(p).abs() < 1e-5
                && inside(&c.loop_points(&face.outer), p, n)
                && face.inner.iter().all(|l| !inside(&c.loop_points(l), p, n))
        })
        .map(|(f, _)| f)
        .collect()
}

/// Winding number of the loop around `p`, seen along `n`.
fn inside(points: &[DVec3], p: DVec3, n: DVec3) -> bool {
    let turn: f64 = (0..points.len())
        .map(|i| {
            let (a, b) = (points[i] - p, points[(i + 1) % points.len()] - p);
            n.dot(a.cross(b)).atan2(a.dot(b))
        })
        .sum();
    turn.abs() > 3.0
}

/// Edges with two faces that lie in one plane and front the same way: seams left behind.
pub fn seams(c: &Context) -> Vec<EdgeId> {
    c.edges()
        .filter(|(e, _)| {
            let f = c.faces_of_edge(*e);
            f.len() == 2 && {
                let (a, b) = (c.face_plane(f[0]).unwrap(), c.face_plane(f[1]).unwrap());
                a.normal.dot(b.normal) > 0.999_999_9 && a.signed_distance(b.point).abs() < 1e-5
            }
        })
        .map(|(e, _)| e)
        .collect()
}

/// An edge that runs through `p`, other than by an end there.
pub fn edge_through(c: &Context, p: DVec3) -> bool {
    c.edges().any(|(_, e)| {
        let [a, b] = e.ends.map(|v| c.vertex(v).unwrap().position);
        let t = (p - a).dot(b - a) / (b - a).length_squared();
        t > 1e-6 && t < 1.0 - 1e-6 && a.lerp(b, t).distance(p) < 1e-5
    })
}

/// Every edge borders exactly two faces, nothing overlaps and the geometry is valid.
pub fn check_solid(c: &Context) -> Result<(), String> {
    let bad = c.validate();
    if !bad.is_empty() {
        return Err(format!("{bad:?}"));
    }
    let over = c.face_overlaps();
    if !over.is_empty() {
        return Err(format!("overlaps {over:?}"));
    }
    for (e, _) in c.edges() {
        let f = c.faces_of_edge(e);
        if f.len() != 2 {
            return Err(format!("{e:?} borders {f:?}"));
        }
    }
    Ok(())
}

/// Push `face`, check the faces it reports exist, and that undo and redo are exact.
pub fn push(model: &mut Model, face: FaceId, distance: f64) -> Result<PushPulled, PushPullError> {
    let before = model.clone();
    let mut undo = UndoStack::new();
    let result = push_pull(model, BodyId::Root, face, distance, &mut undo, "Extrude");
    let Ok(pulled) = &result else {
        assert_eq!(*model, before, "a refusal changes nothing");
        assert_eq!(undo.undo_count(), 0);
        return result;
    };
    for f in pulled.sides.iter().chain([&pulled.cap]) {
        assert!(root(model).face(*f).is_some(), "{f:?} is reported but gone");
    }
    let after = model.clone();
    assert_eq!(undo.undo_count(), 1);
    undo.undo(model).unwrap();
    assert_eq!(*model, before, "undo is exact");
    undo.redo(model).unwrap();
    assert_eq!(*model, after, "redo is exact");
    result
}
