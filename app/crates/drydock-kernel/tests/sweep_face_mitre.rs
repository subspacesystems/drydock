// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Sharp and near-flat joints on an open path (`docs/specs/m14-sweep-mitre-volume.md`): a
//! small square centred on the path and square to its first segment sweeps to a closed solid
//! of flat faces whose volume is the square's area times the path's length, the same either
//! way along the path. Side faces merge across a joint only when they are truly coplanar.

use drydock_kernel::model::*;
use drydock_kernel::topology::Context;
use glam::DVec3;

mod pushpull_common;
use pushpull_common::*;
mod sweep_face_common;
use sweep_face_common::*;

/// The open path from `t` along each step (length, direction not yet normalised), and its
/// total length.
fn stepped(t: DVec3, steps: &[(f64, DVec3)]) -> (Vec<DVec3>, f64) {
    let mut pts = vec![t];
    let mut length = 0.0;
    for (len, dir) in steps {
        let next = *pts.last().unwrap() + dir.normalize() * *len;
        pts.push(next);
        length += len;
    }
    (pts, length)
}

/// The 0.1 x 0.1 square centred on the path's start, square to its first segment, turned by
/// `spin` about it (as `sweep_face_props::a_centred_profile_sweeps_area_times_length` builds
/// it).
fn centred_square(pts: &[DVec3], spin: f64) -> [DVec3; 4] {
    let d0 = (pts[1] - pts[0]).normalize();
    let (u0, w0) = basis(d0);
    let (u, w) = (
        u0 * spin.cos() + w0 * spin.sin(),
        -u0 * spin.sin() + w0 * spin.cos(),
    );
    rect_points(pts[0], u, w, -0.05, 0.05, -0.05, 0.05)
}

/// Every point of every loop of every face lies within `tol` of that face's plane.
fn faces_flat(c: &Context, tol: f64) -> bool {
    c.faces().all(|(f, _)| {
        let plane = c.face_plane(f).unwrap();
        let n = plane.normal.normalize();
        face_loops(c, f)
            .iter()
            .flatten()
            .all(|q| (*q - plane.point).dot(n).abs() <= tol)
    })
}

/// Sweeps the centred square along `pts` and checks the result: valid topology, every face
/// flat within 1e-9, a clean solid (no open edges) of volume 0.01 x `length` within 1e-9,
/// one undo step, and the same faces when swept along the reversed path. Returns how many
/// side faces the sweep left.
fn check(pts: &[DVec3], length: f64, spin: f64) -> usize {
    let profile = centred_square(pts, spin);
    let p = path(pts, false);
    let mut m = Model::new();
    let mut undo = UndoStack::new();
    let f = mesh(&mut m, &profile, &[&[&[0, 1, 2, 3]]])[0];
    let s = sweep(&mut m, &mut undo, f, &p).unwrap();
    assert!(s.sides.len() <= 4 * (pts.len() - 1), "{s:?}");
    assert!(ctx(&m).validate().is_empty(), "{:?}", ctx(&m).validate());
    assert!(faces_flat(ctx(&m), 1e-9), "a face is not flat: {s:?}");
    let r = solid(ctx(&m));
    assert!(r.is_clean(), "{r:?}");
    let volume = r.volume.unwrap();
    let expected = 0.01 * length;
    assert!((volume - expected).abs() <= 1e-9, "{volume} vs {expected}");
    assert_eq!(undo.undo_count(), 1);

    let mut back = Model::new();
    let g = mesh(&mut back, &profile, &[&[&[0, 1, 2, 3]]])[0];
    sweep(&mut back, &mut undo, g, &reversed(&p)).unwrap();
    assert!(same_faces(ctx(&m), ctx(&back), 1e-9));
    s.sides.len()
}

const CI_DIRS: [DVec3; 3] = [
    DVec3::new(0.6718758711893154, 0.5104676342044346, -0.37019251242372747),
    DVec3::new(-0.3879684016277631, 0.48538126821136784, 0.973790031835613),
    DVec3::new(-0.2775574226033571, 0.4922553709673811, 0.8437461904119881),
];

/// The shrunk case from CI run 50082705863: a turn of about 110 degrees, then one of about 5
/// degrees. No two sides across either joint are coplanar, so all twelve stay.
#[test]
fn a_sharp_turn_then_a_small_one_closes_with_area_times_length() {
    let steps: Vec<(f64, DVec3)> = CI_DIRS.iter().map(|d| (1.0, *d)).collect();
    let (pts, length) = stepped(v(0.0, 0.0, 0.0), &steps);
    assert!((length - 3.0).abs() < 1e-12);
    assert_eq!(check(&pts, length, 0.9257829190413064), 12);
}

/// The same path moved away from the origin and with other spins of the square: the result
/// does not depend on where the path is or how the square is turned about it.
#[test]
fn the_sharp_turn_closes_wherever_the_path_is_and_however_the_square_is_turned() {
    let steps: Vec<(f64, DVec3)> = CI_DIRS.iter().map(|d| (1.0, *d)).collect();
    for t in [v(0.0, 0.0, 0.0), v(1.5, -2.25, 3.0), v(-4.0, 0.5, -1.0)] {
        for k in 0..16 {
            let spin = std::f64::consts::TAU * k as f64 / 16.0 + 0.0123;
            let (pts, length) = stepped(t, &steps);
            check(&pts, length, spin);
        }
    }
}

/// Turns up to the 120 degrees the property allows, then a small turn out of the first
/// turn's plane.
#[test]
fn sharp_turns_up_to_120_degrees_close_with_area_times_length() {
    for turn_deg in [90.0f64, 100.0, 105.0, 110.0, 115.0, 119.0] {
        for tilt_deg in [-20.0f64, -7.0, 7.0, 20.0] {
            for k in 0..6 {
                let spin = std::f64::consts::TAU * k as f64 / 6.0 + 0.31;
                let th = turn_deg.to_radians();
                let d0 = v(1.0, 0.0, 0.0);
                let d1 = v(th.cos(), th.sin(), 0.0);
                let tilt = tilt_deg.to_radians();
                let d2 = (d1 * tilt.cos() + v(0.0, 0.0, 1.0) * tilt.sin()).normalize();
                let (pts, length) = stepped(v(0.3, -0.2, 0.1), &[(1.0, d0), (1.5, d1), (1.25, d2)]);
                check(&pts, length, spin);
            }
        }
    }
}

/// A flat L with the square's edges along and across the turn's plane: the top and bottom of
/// the two legs share planes and merge (six sides). Turned by a hair about the path, they no
/// longer share a plane: all eight sides stay, every face stays flat, and the volume is
/// still area times length.
#[test]
fn sides_merge_across_a_joint_only_when_truly_coplanar() {
    let l = [(1.0, v(1.0, 0.0, 0.0)), (1.5, v(0.0, 1.0, 0.0))];
    let (pts, length) = stepped(v(0.2, 0.4, -0.3), &l);
    assert_eq!(check(&pts, length, 0.0), 6);
    for eps in [1e-4, 1e-5, 3e-6, 1e-6, 1e-7] {
        let (pts, length) = stepped(v(0.2, 0.4, -0.3), &l);
        assert_eq!(check(&pts, length, eps), 8, "spin {eps}");
        assert_eq!(check(&pts, length, -eps), 8, "spin -{eps}");
    }
}
