// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Property tests for an extrude that ends on a facing surface
//! (`docs/specs/m23-extrude-meet-face.md`).

use drydock_kernel::model::*;
use glam::{DQuat, DVec3};
use proptest::prelude::*;

mod pushpull_common;
use pushpull_common::{ctx, v, volume};
mod pushpull_meet_common;
use pushpull_meet_common::*;

/// The grid of a jamb, in meters: 4 steps across, 6 up.
const STEP: f64 = 0.125;

/// `lo < hi`, both in `range`.
fn span(range: std::ops::RangeInclusive<i32>) -> impl Strategy<Value = (i32, i32)> {
    (range.clone(), range)
        .prop_filter("empty", |(a, b)| a != b)
        .prop_map(|(a, b)| (a.min(b), a.max(b)))
}

fn rotation() -> impl Strategy<Value = DQuat> {
    let axis = (-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0);
    (axis, 0.0f64..std::f64::consts::TAU).prop_filter_map("axis", |((x, y, z), a)| {
        let axis = v(x, y, z);
        (axis.length() > 0.1).then(|| DQuat::from_axis_angle(axis.normalize(), a))
    })
}

/// Length of the part `a` and `b` share, in steps.
fn shared(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Two blocks `gap` apart; a rectangle on the near one's jamb (touching none to all four of
    /// its edges) is pulled exactly across to the other one, which may be larger, smaller or
    /// off to a side.
    #[test]
    fn a_rectangle_pulled_across_joins(
        ry in span(0..=4),
        rz in span(0..=6),
        far in prop_oneof![
            Just(((0, 4), (0, 6))),
            (span(-2..=6), span(-2..=8)),
        ],
        gap in 0.1f64..3.0,
        q in rotation(),
        shift in (-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0),
    ) {
        let (fy, fz) = far;
        prop_assume!(shared(ry, fy) > 0 && shared(rz, fz) > 0);
        let at = |p: DVec3| v(shift.0, shift.1, shift.2) + q * p;
        let s = |i: i32| f64::from(i) * STEP;

        let mut model = Model::new();
        block(&mut model, v(-1.0, 0.0, 0.0), v(0.0, s(4), s(6)), at);
        block(&mut model, v(gap, s(fy.0), s(fz.0)), v(gap + 1.0, s(fy.1), s(fz.1)), at);
        let before = volume(ctx(&model));
        let corner = |y: i32, z: i32| at(v(0.0, s(y), s(z)));
        outline(&mut model, &[
            corner(ry.0, rz.0),
            corner(ry.1, rz.0),
            corner(ry.1, rz.1),
            corner(ry.0, rz.1),
        ]);
        let middle = (corner(ry.0, rz.0) + corner(ry.1, rz.1)) / 2.0;
        let face = face_at(&model, middle, q * DVec3::X);

        // `push` checks undo, redo and the reported faces.
        let result = push(&mut model, face, gap);
        prop_assert!(result.is_ok(), "{:?}", result);
        let c = ctx(&model);
        let checked = check_solid(c);
        prop_assert!(checked.is_ok(), "{:?}", checked);
        prop_assert_eq!(seams(c), vec![]);
        let area = s(ry.1 - ry.0) * s(rz.1 - rz.0);
        let added = volume(c) - before;
        prop_assert!((added - area * gap).abs() < 1e-6, "{} for {}", added, area * gap);

        // Nothing is left between the solids where they meet; the rest of both faces is.
        for y in -2..6 {
            for z in -2..8 {
                let inside = |(a, b): (i32, i32), i: i32| a <= i && i < b;
                let cap = inside(ry, y) && inside(rz, z);
                let wall = inside(fy, y) && inside(fz, z);
                let p = at(v(gap, s(y) + STEP / 2.0, s(z) + STEP / 2.0));
                let fronts = [q * DVec3::X, q * DVec3::NEG_X].map(|n| faces_at(&model, p, n).len());
                let expected = [usize::from(cap && !wall), usize::from(wall && !cap)];
                prop_assert_eq!(fronts, expected, "at {}, {}", y, z);
            }
        }
    }
}
