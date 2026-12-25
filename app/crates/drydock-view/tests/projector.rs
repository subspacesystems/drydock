// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `Camera::projector` gives, bit for bit, what projecting each point on its own gave
//! (`docs/specs/m17-hover-camera.md`).

use drydock_view::{Camera, Projection};
use glam::{DVec2, DVec3, DVec4};
use proptest::prelude::*;

/// Projection as it was before the projector: everything rebuilt for the one point.
fn reference(c: &Camera, p: DVec3, aspect: f64) -> Option<(DVec2, f64)> {
    let (forward, _, _) = c.basis();
    let depth = (p - c.eye()).dot(forward);
    if c.projection == Projection::Perspective && depth <= 0.0 {
        return None;
    }
    let clip = c.projection_matrix(aspect, None) * c.view_matrix() * DVec4::new(p.x, p.y, p.z, 1.0);
    Some((DVec2::new(clip.x / clip.w, clip.y / clip.w), depth))
}

/// Bit patterns, so that NaN and the sign of zero count too.
fn bits(found: Option<(DVec2, f64)>) -> Option<[u64; 3]> {
    found.map(|(n, d)| [n.x.to_bits(), n.y.to_bits(), d.to_bits()])
}

fn camera() -> impl Strategy<Value = Camera> {
    (
        (-1e3..1e3, -1e3..1e3, -1e3..1e3),
        0.01..1e4,
        -7.0..7.0,
        prop_oneof![
            -std::f64::consts::FRAC_PI_2..std::f64::consts::FRAC_PI_2,
            Just(std::f64::consts::FRAC_PI_2),
            Just(-std::f64::consts::FRAC_PI_2),
        ],
        0.1..2.5,
        any::<bool>(),
    )
        .prop_map(
            |((x, y, z), distance, yaw, pitch, fov_y, parallel)| Camera {
                target: DVec3::new(x, y, z),
                distance,
                yaw,
                pitch,
                fov_y,
                projection: if parallel {
                    Projection::Parallel
                } else {
                    Projection::Perspective
                },
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn one_projector_serves_many_points(
        c in camera(),
        aspect in 0.1..10.0,
        points in prop::collection::vec((-3.0..3.0, -3.0..3.0, -3.0..3.0), 1..40),
    ) {
        let projector = c.projector(aspect);
        for (x, y, z) in points {
            // Around the eye and the target, so some are behind the camera.
            let p = c.target + DVec3::new(x, y, z) * c.distance;
            let want = bits(reference(&c, p, aspect));
            prop_assert_eq!(bits(projector.project(p)), want);
            prop_assert_eq!(bits(c.project(p, aspect)), want);
        }
    }
}

#[test]
fn behind_the_camera() {
    for projection in [Projection::Perspective, Projection::Parallel] {
        let c = Camera {
            target: DVec3::ZERO,
            distance: 10.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_y: 0.8,
            projection,
        };
        let projector = c.projector(1.5);
        let (forward, _, _) = c.basis();
        for p in [c.eye() - forward, c.eye(), c.eye() + forward, DVec3::ZERO] {
            assert_eq!(bits(projector.project(p)), bits(reference(&c, p, 1.5)));
        }
        let behind = projector.project(c.eye() - forward);
        assert_eq!(behind.is_none(), projection == Projection::Perspective);
    }
}
