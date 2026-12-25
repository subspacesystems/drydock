// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Viewport camera: orbit, pan, zoom, zoom extents and standard views.
//!
//! Behaviour: `docs/specs/m0-camera.md`. World space is meters, Z up, right-handed.
//! Screen space: pixels from the viewport's top-left corner, y down. NDC: x right,
//! y up, both -1..1 across the viewport.

use glam::dcamera::rh::{proj::directx, view::look_to_mat4};
use glam::{DMat4, DVec2, DVec3, DVec4};

/// Degrees of orbit per pixel dragged.
pub const ORBIT_DEGREES_PER_PIXEL: f64 = 0.5;
/// Each zoom step in scales the distance to the target by this factor.
pub const ZOOM_STEP_FACTOR: f64 = 0.8;
/// Smallest and largest allowed distance to the target, in meters.
pub const MIN_DISTANCE: f64 = 1e-4;
pub const MAX_DISTANCE: f64 = 1e7;
/// A ground point farther than this many camera distances from the target is not used
/// as an orbit pivot.
pub const GROUND_PIVOT_RANGE: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    Perspective,
    /// Parallel (orthographic). The visible height equals what a perspective camera
    /// would see at the target's distance, so switching keeps the target framed.
    Parallel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Iso,
}

/// Bounding box in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: DVec3,
    pub max: DVec3,
}

/// An orbiting camera: a target point, a distance, and two angles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The point the camera looks at and orbits around.
    pub target: DVec3,
    /// Distance from the eye to the target, meters.
    pub distance: f64,
    /// Radians about +Z. The eye sits in direction (cos pitch cos yaw, cos pitch sin yaw,
    /// sin pitch) from the target.
    pub yaw: f64,
    /// Radians, -pi/2 (from below) to pi/2 (from above), inclusive.
    pub pitch: f64,
    /// Vertical field of view, radians.
    pub fov_y: f64,
    pub projection: Projection,
}

impl Default for Camera {
    /// Iso view of a 10 m cube at the origin, perspective, 35 degree field of view.
    fn default() -> Self {
        let mut c = Camera {
            target: DVec3::ZERO,
            distance: 10.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_y: 35f64.to_radians(),
            projection: Projection::Perspective,
        };
        c.set_standard_view(StandardView::Iso);
        c.zoom_extents(
            &Bounds {
                min: DVec3::splat(-5.0),
                max: DVec3::splat(5.0),
            },
            1.0,
        );
        c
    }
}

/// A camera's projection at one aspect ratio, with the basis and matrices worked out once, for
/// projecting many points. See `Camera::projector` (`docs/specs/m17-hover-camera.md`).
#[derive(Clone, Copy, Debug)]
pub struct Projector {
    eye: DVec3,
    forward: DVec3,
    perspective: bool,
    matrix: DMat4,
}

impl Projector {
    /// The same result as `Camera::project` with the projector's camera and aspect.
    pub fn project(&self, p: DVec3) -> Option<(DVec2, f64)> {
        let depth = (p - self.eye).dot(self.forward);
        if self.perspective && depth <= 0.0 {
            return None;
        }
        let clip = self.matrix * DVec4::new(p.x, p.y, p.z, 1.0);
        Some((DVec2::new(clip.x / clip.w, clip.y / clip.w), depth))
    }
}

impl Camera {
    /// Eye position in world space.
    pub fn eye(&self) -> DVec3 {
        self.target + self.distance * self.offset()
    }

    /// Unit vectors: forward (eye to target), right, up. Never degenerate, including
    /// straight-down and straight-up views.
    pub fn basis(&self) -> (DVec3, DVec3, DVec3) {
        let forward = -self.offset();
        let right = DVec3::new(-self.yaw.sin(), self.yaw.cos(), 0.0);
        let up = right.cross(forward);
        (forward, right, up)
    }

    /// World to view (right-handed, camera looks down -Z).
    pub fn view_matrix(&self) -> DMat4 {
        let (forward, _, up) = self.basis();
        look_to_mat4(self.eye(), forward, up)
    }

    /// View to clip, depth 0..1 (wgpu convention). Near and far planes enclose
    /// `scene` (center, radius) when given.
    pub fn projection_matrix(&self, aspect: f64, scene: Option<(DVec3, f64)>) -> DMat4 {
        let (forward, _, _) = self.basis();
        let (near, far) = match (self.projection, scene) {
            (Projection::Perspective, Some((center, radius))) => {
                let d = (center - self.eye()).dot(forward);
                let far = (d + radius).max(1e-4);
                let near = (d - radius).max(far / 10_000.0).max(1e-4);
                (near, far)
            }
            (Projection::Parallel, Some((center, radius))) => {
                let d = (center - self.eye()).dot(forward);
                (d - radius - 1e-3, d + radius + 1e-3)
            }
            (Projection::Perspective, None) => (self.distance / 1000.0, self.distance * 1000.0),
            (Projection::Parallel, None) => (-self.distance * 1000.0, self.distance * 1000.0),
        };

        match self.projection {
            Projection::Perspective => directx::perspective(self.fov_y, aspect, near, far),
            Projection::Parallel => {
                let height = 2.0 * self.distance * (self.fov_y / 2.0).tan();
                let width = height * aspect;
                directx::orthographic(
                    -width / 2.0,
                    width / 2.0,
                    -height / 2.0,
                    height / 2.0,
                    near,
                    far,
                )
            }
        }
    }

    /// World point to NDC (x, y) and view depth (distance along forward). `None` when
    /// the point is behind a perspective camera.
    pub fn project(&self, p: DVec3, aspect: f64) -> Option<(DVec2, f64)> {
        self.projector(aspect).project(p)
    }

    /// A `Projector` for this camera as it is now, at `aspect`.
    pub fn projector(&self, aspect: f64) -> Projector {
        let (forward, _, _) = self.basis();
        Projector {
            eye: self.eye(),
            forward,
            perspective: self.projection == Projection::Perspective,
            matrix: self.projection_matrix(aspect, None) * self.view_matrix(),
        }
    }

    /// The point on the plane through the target, facing the camera, that appears at
    /// `ndc`.
    pub fn target_plane_point(&self, ndc: DVec2, aspect: f64) -> DVec3 {
        let (_, right, up) = self.basis();
        let half_height = self.distance * (self.fov_y / 2.0).tan();
        self.target + right * (ndc.x * half_height * aspect) + up * (ndc.y * half_height)
    }

    /// World units per pixel on the target plane, for a viewport `height_px` tall.
    pub fn units_per_pixel(&self, height_px: f64) -> f64 {
        2.0 * self.distance * (self.fov_y / 2.0).tan() / height_px
    }

    /// Orbit about the target by a mouse drag of (dx, dy) pixels.
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        let per_pixel = ORBIT_DEGREES_PER_PIXEL.to_radians();
        self.yaw -= dx * per_pixel;
        self.pitch = (self.pitch + dy * per_pixel)
            .clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
    }

    /// Orbit about `pivot` by a mouse drag of (dx, dy) pixels: yaw and pitch change as in
    /// `orbit`, and the eye and target turn with them about `pivot`, so the pivot keeps
    /// its place on screen. Behaviour: `docs/specs/m4-orbit-pivot.md`.
    pub fn orbit_about(&mut self, pivot: DVec3, dx: f64, dy: f64) {
        if !pivot.is_finite() {
            self.orbit(dx, dy);
            return;
        }
        let target_before = self.target;
        let yaw_before = self.yaw;
        let pitch_before = self.pitch;
        self.orbit(dx, dy);
        let d_yaw = self.yaw - yaw_before;
        let d_pitch = self.pitch - pitch_before;
        let right = DVec3::new(-self.yaw.sin(), self.yaw.cos(), 0.0);
        let rotation =
            glam::DMat3::from_axis_angle(right, -d_pitch) * glam::DMat3::from_rotation_z(d_yaw);
        self.target = pivot + rotation * (target_before - pivot);
    }

    /// Where the ray `origin + t * dir` (`t > 0`) meets the ground plane z = 0, as the
    /// orbit pivot when the cursor is over empty space; `None` when it doesn't, or the
    /// point is too far from the target. Behaviour: `docs/specs/m4-orbit-ground.md`.
    pub fn ground_pivot(&self, origin: DVec3, dir: DVec3) -> Option<DVec3> {
        if !origin.is_finite() || !dir.is_finite() {
            return None;
        }
        if !self.target.is_finite() || !self.distance.is_finite() {
            return None;
        }
        let dir_len = dir.length();
        if dir_len == 0.0 {
            return None;
        }
        if dir.z.abs() <= 1e-12 * dir_len {
            return None;
        }
        let t = -origin.z / dir.z;
        if t <= 0.0 {
            return None;
        }
        let mut p = origin + t * dir;
        p.z = 0.0;
        if (p - self.target).length() > GROUND_PIVOT_RANGE * self.distance {
            return None;
        }
        Some(p)
    }

    /// Pan by a mouse drag of (dx, dy) pixels in a viewport `height_px` tall.
    pub fn pan(&mut self, dx: f64, dy: f64, height_px: f64) {
        let (_, right, up) = self.basis();
        self.target += (-dx * right + dy * up) * self.units_per_pixel(height_px);
    }

    /// Zoom by `steps` (positive = in) toward the point under `cursor_ndc`.
    pub fn zoom(&mut self, steps: f64, cursor_ndc: DVec2, aspect: f64) {
        let old = self.distance;
        let p = self.target_plane_point(cursor_ndc, aspect);
        self.distance = (old * ZOOM_STEP_FACTOR.powf(steps)).clamp(MIN_DISTANCE, MAX_DISTANCE);
        let ratio = self.distance / old;
        self.target = p + (self.target - p) * ratio;
    }

    /// Zoom by `steps` (positive = in) about `pivot`, a world point that stays fixed in
    /// world space and on screen. Behaviour: `docs/specs/m4-zoom-cursor.md`.
    pub fn zoom_about(&mut self, steps: f64, pivot: DVec3) {
        if !steps.is_finite() || !pivot.is_finite() {
            return;
        }
        let old = self.distance;
        let distance = (old * ZOOM_STEP_FACTOR.powf(steps)).clamp(MIN_DISTANCE, MAX_DISTANCE);
        let ratio = distance / old;
        self.distance = distance;
        self.target = pivot + (self.target - pivot) * ratio;
    }

    /// Keep the orientation; center and fit `bounds` in a viewport of `aspect`
    /// (width / height).
    pub fn zoom_extents(&mut self, bounds: &Bounds, aspect: f64) {
        self.target = (bounds.min + bounds.max) / 2.0;
        let mut r = (bounds.max - bounds.min).length() / 2.0;
        if r < 1e-6 {
            r = 1.0;
        }
        self.distance = match self.projection {
            Projection::Perspective => {
                let fov_x = 2.0 * (aspect * (self.fov_y / 2.0).tan()).atan();
                r / (self.fov_y.min(fov_x) / 2.0).sin()
            }
            Projection::Parallel => {
                let height = if aspect >= 1.0 {
                    2.0 * r
                } else {
                    2.0 * r / aspect
                };
                height / (2.0 * (self.fov_y / 2.0).tan())
            }
        };
        self.distance = self.distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Set yaw and pitch for a standard view. Target and distance are unchanged.
    pub fn set_standard_view(&mut self, view: StandardView) {
        let (yaw, pitch): (f64, f64) = match view {
            StandardView::Top => (-90.0, 90.0),
            StandardView::Bottom => (-90.0, -90.0),
            StandardView::Front => (-90.0, 0.0),
            StandardView::Back => (90.0, 0.0),
            StandardView::Left => (180.0, 0.0),
            StandardView::Right => (0.0, 0.0),
            StandardView::Iso => (-45.0, (1.0 / 3f64.sqrt()).asin().to_degrees()),
        };
        self.yaw = yaw.to_radians();
        self.pitch = pitch.to_radians();
    }

    /// Direction from target to eye, unit length.
    fn offset(&self) -> DVec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        DVec3::new(cp * cy, cp * sy, sp)
    }
}
