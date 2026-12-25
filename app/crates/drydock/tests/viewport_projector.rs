// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `Viewport::projector` gives, bit for bit, what projecting each point on its own gave
//! (`docs/specs/m17-hover-camera.md`).

use drydock::editor::Viewport;
use drydock_view::{Camera, Projection};
use glam::{DVec2, DVec3, DVec4};

/// The pixel as it was worked out before the projector. A size that is not positive and finite
/// counts as 1 by 1.
fn reference(view: &Viewport, p: DVec3) -> Option<DVec2> {
    let (w, h) = view.size_px;
    let (w, h) = if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        (w, h)
    } else {
        (1.0, 1.0)
    };
    let c = view.camera;
    let (forward, _, _) = c.basis();
    let depth = (p - c.eye()).dot(forward);
    if c.projection == Projection::Perspective && depth <= 0.0 {
        return None;
    }
    let clip = c.projection_matrix(w / h, None) * c.view_matrix() * DVec4::new(p.x, p.y, p.z, 1.0);
    let n = DVec2::new(clip.x / clip.w, clip.y / clip.w);
    let pixel = DVec2::new((n.x + 1.0) / 2.0 * w, (1.0 - n.y) / 2.0 * h);
    pixel.is_finite().then_some(pixel)
}

fn bits(found: Option<DVec2>) -> Option<[u64; 2]> {
    found.map(|p| [p.x.to_bits(), p.y.to_bits()])
}

#[test]
fn the_same_pixels_as_one_point_at_a_time() {
    let sizes = [
        (1920.0, 1080.0),
        (333.0, 777.0),
        (0.0, 600.0),
        (800.0, f64::NAN),
        (f64::INFINITY, 600.0),
    ];
    let mut behind = 0;
    for projection in [Projection::Perspective, Projection::Parallel] {
        for size_px in sizes {
            let view = Viewport {
                camera: Camera {
                    target: DVec3::new(1.0, -2.0, 0.5),
                    distance: 7.0,
                    yaw: 0.6,
                    pitch: 0.4,
                    fov_y: 0.7,
                    projection,
                },
                size_px,
            };
            let projector = view.projector();
            for i in -6..=6 {
                for j in -6..=6 {
                    let p = DVec3::new(i as f64 * 2.3, j as f64 * 1.9, (i * j) as f64 * 0.31);
                    let want = bits(reference(&view, p));
                    behind += usize::from(want.is_none());
                    assert_eq!(bits(projector.project(p)), want, "{view:?} {p:?}");
                    assert_eq!(bits(view.project(p)), want, "{view:?} {p:?}");
                }
            }
            for p in [DVec3::splat(f64::NAN), DVec3::splat(f64::MAX)] {
                assert_eq!(bits(projector.project(p)), bits(reference(&view, p)));
            }
        }
    }
    assert!(behind > 0, "some points are behind the camera");
}
