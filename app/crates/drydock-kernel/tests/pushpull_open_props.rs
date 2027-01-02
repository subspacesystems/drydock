// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Property tests for an extrude that opens a side
//! (`docs/specs/m23-extrude-open-side.md`).

use drydock_kernel::model::*;
use glam::{DQuat, DVec3};
use proptest::prelude::*;

mod pushpull_common;
use pushpull_common::{ctx, mesh, normal, v, volume};
mod pushpull_meet_common;
use pushpull_meet_common::*;

/// The grid the rectangles are drawn on, in meters.
const STEP: f64 = 0.125;

fn s(i: i32) -> f64 {
    f64::from(i) * STEP
}

/// `lo < hi`, both in `0..=max`.
fn span(max: i32) -> impl Strategy<Value = (i32, i32)> {
    (0..=max, 0..=max)
        .prop_filter("empty", |(a, b)| a != b)
        .prop_map(|(a, b)| (a.min(b), a.max(b)))
}

/// A turn and a shift of the whole model.
fn place() -> impl Strategy<Value = (DQuat, DVec3)> {
    let axis = (-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0);
    let turn = (axis, 0.0f64..std::f64::consts::TAU).prop_filter_map("axis", |((x, y, z), a)| {
        let axis = v(x, y, z);
        (axis.length() > 0.1).then(|| DQuat::from_axis_angle(axis.normalize(), a))
    });
    let shift = (-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0).prop_map(|(x, y, z)| v(x, y, z));
    (turn, shift)
}

fn inside((a, b): (i32, i32), i: i32) -> bool {
    a <= i && i < b
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// A rectangle on a wall's outside, touching none to all four of its edges, pushed in part
    /// of the way or exactly through.
    #[test]
    fn a_rectangle_pushed_in_opens_the_sides_it_touches(
        rx in span(6),
        rz in span(4),
        thick in 0.05f64..2.0,
        part in prop_oneof![Just(1.0), 0.1f64..0.9],
        (q, shift) in place(),
    ) {
        let whole = rx == (0, 6) && rz == (0, 4);
        prop_assume!(!(whole && part == 1.0));
        let at = |p: DVec3| shift + q * p;
        let mut model = Model::new();
        block(&mut model, DVec3::ZERO, v(s(6), thick, s(4)), at);
        let before = volume(ctx(&model));
        let corner = |x: i32, z: i32| at(v(s(x), 0.0, s(z)));
        let corners = [(rx.0, rz.0), (rx.1, rz.0), (rx.1, rz.1), (rx.0, rz.1)];
        outline(&mut model, &corners.map(|(x, z)| corner(x, z)));
        let middle = (corner(rx.0, rz.0) + corner(rx.1, rz.1)) / 2.0;
        let face = face_at(&model, middle, q * DVec3::NEG_Y);

        // `push` checks undo, redo and the reported faces.
        let d = thick * part;
        let result = push(&mut model, face, -d);
        prop_assert!(result.is_ok(), "{:?}", result);
        let c = ctx(&model);
        let checked = check_solid(c);
        prop_assert!(checked.is_ok(), "{:?}", checked);
        prop_assert_eq!(seams(c), vec![]);
        let area = s(rx.1 - rx.0) * s(rz.1 - rz.0);
        let gone = before - volume(c);
        prop_assert!((gone - area * d).abs() < 1e-6, "{} for {}", gone, area * d);

        // The ends, top and bottom are open along the rectangle as deep as it was pushed.
        let half = STEP / 2.0;
        let look = |p: DVec3, n: DVec3, open: bool| {
            let found = [n, -n].map(|n| faces_at(&model, at(p), q * n).len());
            (found == [usize::from(!open), 0]).then_some(()).ok_or((p, n, open, found))
        };
        for x in 0..6 {
            for (z, n, touches) in [(0, DVec3::NEG_Z, rz.0 == 0), (4, DVec3::Z, rz.1 == 4)] {
                let open = touches && inside(rx, x);
                prop_assert_eq!(look(v(s(x) + half, d / 2.0, s(z)), n, open), Ok(()));
                if part < 1.0 {
                    let behind = v(s(x) + half, (d + thick) / 2.0, s(z));
                    prop_assert_eq!(look(behind, n, false), Ok(()));
                }
            }
            for z in 0..4 {
                let open = part == 1.0 && inside(rx, x) && inside(rz, z);
                let p = v(s(x) + half, thick, s(z) + half);
                prop_assert_eq!(look(p, DVec3::Y, open), Ok(()));
            }
        }
        for z in 0..4 {
            for (x, n, touches) in [(0, DVec3::NEG_X, rx.0 == 0), (6, DVec3::X, rx.1 == 6)] {
                let open = touches && inside(rz, z);
                prop_assert_eq!(look(v(s(x), d / 2.0, s(z) + half), n, open), Ok(()));
            }
        }
    }

    /// A rectangle on the lower of two steps, touching none to all four of its edges (one is
    /// the foot of the riser), pulled up short of the upper step, level with it or past it.
    #[test]
    fn a_rectangle_pulled_up_joins_the_riser(
        rx in span(6),
        ry in span(4),
        rise in 0.2f64..2.0,
        part in prop_oneof![Just(1.0), 0.1f64..0.9, 1.1f64..2.0],
        (q, shift) in place(),
    ) {
        let at = |p: DVec3| shift + q * p;
        let mut model = Model::new();
        let profile = [
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 1.0 + rise),
            (s(4), 1.0 + rise),
            (s(4), 1.0),
            (0.0, 1.0),
        ];
        let points = profile.map(|(y, z)| at(v(0.0, y, z)));
        let end = mesh(&mut model, &points, &[&[&[0, 1, 2, 3, 4, 5]]])[0];
        let along = normal(ctx(&model), end).dot(q * DVec3::X).signum();
        push(&mut model, end, along * s(6)).unwrap();
        let before = volume(ctx(&model));
        let corner = |x: i32, y: i32| at(v(s(x), s(y), 1.0));
        let corners = [(rx.0, ry.0), (rx.1, ry.0), (rx.1, ry.1), (rx.0, ry.1)];
        outline(&mut model, &corners.map(|(x, y)| corner(x, y)));
        let middle = (corner(rx.0, ry.0) + corner(rx.1, ry.1)) / 2.0;
        let face = face_at(&model, middle, q * DVec3::Z);

        let d = rise * part;
        let result = push(&mut model, face, d);
        prop_assert!(result.is_ok(), "{:?}", result);
        let c = ctx(&model);
        let checked = check_solid(c);
        prop_assert!(checked.is_ok(), "{:?}", checked);
        prop_assert_eq!(seams(c), vec![]);
        let area = s(rx.1 - rx.0) * s(ry.1 - ry.0);
        let added = volume(c) - before;
        prop_assert!((added - area * d).abs() < 1e-6, "{} for {}", added, area * d);
        for x in 0..6 {
            let p = at(v(s(x) + STEP / 2.0, s(4), 1.0 + d.min(rise) / 2.0));
            let found = [DVec3::NEG_Y, DVec3::Y].map(|n| faces_at(&model, p, q * n).len());
            let covered = ry.1 == 4 && inside(rx, x);
            prop_assert_eq!(found, [usize::from(!covered), 0], "at {}", x);
        }
    }
}
