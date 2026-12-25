// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use crate::texture_handles::{
    GRIP_PX, TextureHandles, plane_point_at, snap_corner, snap_point, snap_turn, tile_corners,
    turn_grip_point,
};
use drydock_kernel::texture;
use glam::{DAffine2, DMat2};

/// A right-handed orthonormal basis `(e1, e2)` of the plane with unit `normal`.
fn face_basis(normal: DVec3) -> Option<(DVec3, DVec3)> {
    if !normal.is_finite() {
        return None;
    }
    let length = normal.length();
    if !length.is_finite() || length == 0.0 {
        return None;
    }
    let n = normal / length;
    let helper = if n.z.abs() < 0.9 { DVec3::Z } else { DVec3::Y };
    let e1 = helper.cross(n).normalize();
    let e2 = n.cross(e1).normalize();
    (e1.is_finite() && e2.is_finite()).then_some((e1, e2))
}

/// The map's linear part in the face basis `(e1, e2)`.
fn texture_linear(map: &TextureMap, e1: DVec3, e2: DVec3) -> DMat2 {
    DMat2::from_cols(
        DVec2::new(map.u.truncate().dot(e1), map.v.truncate().dot(e1)),
        DVec2::new(map.u.truncate().dot(e2), map.v.truncate().dot(e2)),
    )
}

/// The turn `angle` about `about` applied rigidly on the face: texture space's turn
/// `L · R(sign(det L)·angle) · L⁻¹`, with `L` the map's linear part in the face plane.
fn rigid_turn_affine(
    map: &TextureMap,
    normal: DVec3,
    angle: f64,
    about: DVec2,
) -> Option<DAffine2> {
    if !angle.is_finite() || !about.is_finite() {
        return None;
    }
    let (e1, e2) = face_basis(normal)?;
    let linear = texture_linear(map, e1, e2);
    let det = linear.determinant();
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let sigma = if det < 0.0 { -1.0 } else { 1.0 };
    let turned = linear * DMat2::from_angle(sigma * angle) * linear.inverse();
    if !turned.is_finite() {
        return None;
    }
    Some(
        DAffine2::from_translation(about)
            * DAffine2::from_mat2(turned)
            * DAffine2::from_translation(-about),
    )
}

impl Editor {
    /// Position the texture on `side` of `face` in the open body: apply `op` to the map in
    /// use there. One undo step "Position Texture" ("Reset Texture" for `Reset`). True when
    /// the model changed. Behaviour: `docs/specs/m4-app-texture-position.md`.
    pub fn position_texture(
        &mut self,
        model: &mut Model,
        face: FaceId,
        side: Side,
        op: TextureOp,
    ) -> bool {
        let body = self.body(model);
        let materials = model
            .body(body)
            .filter(|body| body.geometry().face(face).is_some())
            .map(|body| body.face_materials(face));
        let stored = materials.and_then(|materials| match side {
            Side::Front => materials.front_map,
            Side::Back => materials.back_map,
        });
        let material = materials.and_then(|materials| match side {
            Side::Front => materials.front,
            Side::Back => materials.back,
        });
        let textured = material
            .and_then(|id| model.material(id))
            .is_some_and(|material| material.texture.is_some());
        if !textured {
            self.message = Some("That side has no texture".to_string());
            return false;
        }

        let finite = match op {
            TextureOp::Move(d) => d.is_finite(),
            TextureOp::Rotate { angle, about } => angle.is_finite() && about.is_finite(),
            TextureOp::Scale { factor, about } => {
                factor.is_finite() && factor.x > 0.0 && factor.y > 0.0 && about.is_finite()
            }
            TextureOp::Reset => true,
        };
        if !finite {
            self.message = Some("Can't position that texture".to_string());
            return false;
        }

        let Some(current) = texture::side_map(model, body, face, side) else {
            self.message = Some("Can't position that texture".to_string());
            return false;
        };
        let (map, label) = match op {
            TextureOp::Move(d) => (
                Some(current.then(DAffine2::from_translation(d))),
                "Position Texture",
            ),
            TextureOp::Rotate { angle, about } => {
                let normal = model
                    .body(body)
                    .and_then(|body| body.geometry().face_plane(face))
                    .map(|plane| plane.normal);
                let Some(affine) =
                    normal.and_then(|normal| rigid_turn_affine(&current, normal, angle, about))
                else {
                    self.message = Some("Can't position that texture".to_string());
                    return false;
                };
                (Some(current.then(affine)), "Position Texture")
            }
            TextureOp::Scale { factor, about } => {
                let affine = DAffine2::from_translation(about)
                    * DAffine2::from_scale(factor)
                    * DAffine2::from_translation(-about);
                (Some(current.then(affine)), "Position Texture")
            }
            TextureOp::Reset => (None, "Reset Texture"),
        };
        if stored == map || (stored.is_none() && map == Some(current)) {
            self.message = None;
            return false;
        }
        match texture::set_texture_maps(model, body, &[(face, side, map)], &mut self.undo, label) {
            Ok(changed) => {
                self.message = None;
                changed > 0
            }
            Err(_) => {
                self.message = Some("Can't position that texture".to_string());
                false
            }
        }
    }

    /// The texture size on `side` of `face` when that side has a material with a texture.
    fn textured_size(
        &self,
        model: &Model,
        body: BodyId,
        face: FaceId,
        side: Side,
    ) -> Option<DVec2> {
        let body = model.body(body)?;
        body.geometry().face(face)?;
        let materials = body.face_materials(face);
        let material = match side {
            Side::Front => materials.front,
            Side::Back => materials.back,
        }?;
        model.material(material)?.texture.as_ref().map(|t| t.size)
    }

    /// The current map, size, plane and image copy corners of the handles, or `None` when
    /// the face or its texture is gone.
    fn texture_tile(
        &self,
        model: &Model,
    ) -> Option<(TextureMap, DVec2, drydock_kernel::geom::Plane, [DVec3; 4])> {
        let state = self.texture_handles.as_ref()?;
        let body = self.body(model);
        let size = self.textured_size(model, body, state.face, state.side)?;
        let map = texture::side_map(model, body, state.face, state.side)?;
        let geometry = model.body(body)?.geometry();
        let face = geometry.face(state.face)?;
        let plane = geometry.face_plane(state.face)?;
        let points = geometry.loop_points(&face.outer);
        if points.is_empty() {
            return None;
        }
        let center = points.iter().copied().sum::<DVec3>() / points.len() as f64;
        let corners = tile_corners(&map, size, plane.point, plane.normal, center)?;
        Some((map, size, plane, corners))
    }

    /// The face's loops (outer first, then holes) as open-body point lists.
    fn texture_loops(&self, model: &Model) -> Option<Vec<Vec<DVec3>>> {
        let state = self.texture_handles.as_ref()?;
        let body = self.body(model);
        let geometry = model.body(body)?.geometry();
        let face = geometry.face(state.face)?;
        let mut loops = Vec::with_capacity(1 + face.inner.len());
        loops.push(geometry.loop_points(&face.outer));
        loops.extend(face.inner.iter().map(|hole| geometry.loop_points(hole)));
        Some(loops)
    }

    /// The grip under `cursor` while nothing is held.
    pub(super) fn texture_grip_at(
        &self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> Option<Grip> {
        let (map, size, plane, corners) = self.texture_tile(model)?;
        let turn = turn_grip_point(&corners);
        let projector = view.projector();
        let mut best: Option<(f64, Grip)> = None;
        for (i, corner) in corners.iter().enumerate() {
            let Some(pixel) = projector.project(self.to_world(*corner)) else {
                continue;
            };
            let distance = pixel.distance(cursor);
            if distance <= GRIP_PX && best.is_none_or(|(nearest, _)| distance < nearest) {
                best = Some((distance, Grip::Scale(i)));
            }
        }
        if let Some(pixel) = projector.project(self.to_world(turn)) {
            let distance = pixel.distance(cursor);
            if distance <= GRIP_PX && best.is_none_or(|(nearest, _)| distance < nearest) {
                best = Some((distance, Grip::Turn));
            }
        }
        if let Some((_, grip)) = best {
            return Some(grip);
        }

        let (origin, dir) = self.body_ray(view, cursor);
        let denom = dir.dot(plane.normal);
        if !denom.is_finite() || denom.abs() < 1e-12 {
            return None;
        }
        let p = origin + (plane.point - origin).dot(plane.normal) / denom * dir;
        if !p.is_finite() {
            return None;
        }
        let q = map.apply(p);
        let base = map.apply(corners[0]);
        let tol = 1e-9;
        (q.x >= base.x - tol
            && q.x <= base.x + size.x + tol
            && q.y >= base.y - tol
            && q.y <= base.y + size.y + tol)
            .then_some(Grip::Slide)
    }

    /// The op for the held grip at `cursor`, or `None` when it is invalid there.
    pub(super) fn held_texture_op(
        &self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) -> Option<TextureOp> {
        let state = self.texture_handles.as_ref()?;
        let grip = state.held?;
        let (origin, dir) = self.body_ray(view, cursor);
        let denom = dir.dot(state.plane.normal);
        if !denom.is_finite() || denom.abs() < 1e-12 {
            return None;
        }
        let mut p = origin + (state.plane.point - origin).dot(state.plane.normal) / denom * dir;
        if !p.is_finite() {
            return None;
        }
        let projector = view.projector();
        let project = |point: DVec3| projector.project(self.to_world(point));
        let loops = self.texture_loops(model)?;
        let offsets = [
            DVec2::ZERO,
            DVec2::new(state.size.x, 0.0),
            state.size,
            DVec2::new(0.0, state.size.y),
        ];
        if !mods.shift
            && let Grip::Scale(_) = grip
            && let Some((snapped, _)) = snap_point(&project, cursor, &loops)
        {
            p = snapped;
        }
        let q = state.map.apply(p);
        if !q.is_finite() {
            return None;
        }
        match grip {
            Grip::Slide => {
                let g = state.map.apply(state.grab?);
                if !g.is_finite() {
                    return None;
                }
                let mut d = g - q;
                if !d.is_finite() {
                    return None;
                }
                let vertices: Vec<DVec3> = loops.iter().flatten().copied().collect();
                let mut moved = [DVec3::ZERO; 4];
                let mut complete = true;
                for (corner, offset) in moved.iter_mut().zip(offsets) {
                    match plane_point_at(
                        &state.map,
                        state.plane.point,
                        state.plane.normal,
                        state.base + offset - d,
                    ) {
                        Some(point) => *corner = point,
                        None => {
                            complete = false;
                            break;
                        }
                    }
                }
                if complete && let Some((corner, vertex)) = snap_corner(&project, &moved, &vertices)
                {
                    d = state.base + offsets[corner] - state.map.apply(vertex);
                }
                d.is_finite().then_some(TextureOp::Move(d))
            }
            Grip::Turn => {
                let (e1, e2) = face_basis(state.plane.normal)?;
                let linear = texture_linear(&state.map, e1, e2);
                let det = linear.determinant();
                if !det.is_finite() || det.abs() < 1e-12 {
                    return None;
                }
                let sigma = if det < 0.0 { -1.0 } else { 1.0 };
                let mut corners = [DVec3::ZERO; 4];
                for (corner, offset) in corners.iter_mut().zip(offsets) {
                    *corner = plane_point_at(
                        &state.map,
                        state.plane.point,
                        state.plane.normal,
                        state.base + offset,
                    )?;
                }
                let center = corners.iter().copied().sum::<DVec3>() / 4.0;
                let top = corners[3] - corners[0];
                let target = p - center;
                if top.length() < 1e-12 || target.length() < 1e-12 {
                    return None;
                }
                let normal = state.plane.normal.normalize();
                let mut turn = top.cross(target).dot(normal).atan2(top.dot(target));
                let alpha = top.dot(e2).atan2(top.dot(e1));
                let mut dirs = Vec::new();
                for points in &loops {
                    if points.len() < 2 {
                        continue;
                    }
                    for i in 0..points.len() {
                        let a = points[i];
                        let b = points[(i + 1) % points.len()];
                        let edge = b - a;
                        if edge.length_squared() < 1e-24 {
                            continue;
                        }
                        let beta = edge.dot(e2).atan2(edge.dot(e1));
                        dirs.push(DVec2::from_angle(alpha - beta));
                    }
                }
                turn = snap_turn(turn, &dirs);
                let angle = -sigma * turn;
                angle.is_finite().then_some(TextureOp::Rotate {
                    angle,
                    about: state.base + state.size / 2.0,
                })
            }
            Grip::Scale(i) => {
                let anchor = state.base + offsets[(i + 2) % 4];
                let target = state.base + offsets[i];
                let from = q - anchor;
                let to = target - anchor;
                let factor = if mods.shift {
                    DVec2::splat(to.length_squared() / from.dot(to))
                } else {
                    DVec2::new(to.x / from.x, to.y / from.y)
                };
                (factor.is_finite() && factor.x > 0.0 && factor.y > 0.0).then_some(
                    TextureOp::Scale {
                        factor,
                        about: anchor,
                    },
                )
            }
        }
    }

    /// Update the held grip's preview map from `op`.
    pub(super) fn preview_texture_op(&mut self, op: TextureOp) {
        let affine = match op {
            TextureOp::Move(d) => DAffine2::from_translation(d),
            TextureOp::Rotate { angle, about } => {
                let Some(state) = self.texture_handles.as_ref() else {
                    return;
                };
                let Some(affine) = rigid_turn_affine(&state.map, state.plane.normal, angle, about)
                else {
                    return;
                };
                affine
            }
            TextureOp::Scale { factor, about } => {
                DAffine2::from_translation(about)
                    * DAffine2::from_scale(factor)
                    * DAffine2::from_translation(-about)
            }
            TextureOp::Reset => return,
        };
        let Some(state) = self.texture_handles.as_mut() else {
            return;
        };
        let preview = state.map.then(affine);
        if preview.is_finite() {
            state.preview = preview;
        }
    }

    /// A click while the texture handles show. Behaviour:
    /// `docs/specs/m4-app-texture-handles.md`.
    pub(super) fn click_texture_handles(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) -> bool {
        let Some(state) = self.texture_handles.as_ref() else {
            return false;
        };
        let (face, side) = (state.face, state.side);
        let body = self.body(model);
        if self.textured_size(model, body, face, side).is_none() {
            self.end_texture_handles();
            return false;
        }
        if state.held.is_none() {
            let Some(grip) = self.texture_grip_at(model, view, cursor) else {
                self.end_texture_handles();
                return false;
            };
            let Some((map, size, plane, corners)) = self.texture_tile(model) else {
                self.end_texture_handles();
                return false;
            };
            let grab = if grip == Grip::Slide {
                let (origin, dir) = self.body_ray(view, cursor);
                let denom = dir.dot(plane.normal);
                if !denom.is_finite() || denom.abs() < 1e-12 {
                    self.end_texture_handles();
                    return false;
                }
                let p = origin + (plane.point - origin).dot(plane.normal) / denom * dir;
                p.is_finite().then_some(p)
            } else {
                None
            };
            if let Some(state) = self.texture_handles.as_mut() {
                state.map = map;
                state.base = map.apply(corners[0]);
                state.size = size;
                state.plane = plane;
                state.held = Some(grip);
                state.hover = None;
                state.grab = grab;
                state.preview = map;
            }
            return false;
        }

        let Some(op) = self.held_texture_op(model, view, cursor, mods) else {
            self.message = Some("Can't position that texture".to_string());
            return false;
        };
        let changed = self.position_texture(model, face, side, op);
        if let Some(state) = self.texture_handles.as_mut() {
            state.held = None;
            state.grab = None;
            state.hover = None;
        }
        changed
    }

    /// Show texture handles on `side` of `face` in the open body; while they show, clicks
    /// and pointer moves in the viewport go to them. True when they started. Behaviour:
    /// `docs/specs/m4-app-texture-handles.md`.
    pub fn start_texture_handles(&mut self, model: &Model, face: FaceId, side: Side) -> bool {
        let body = self.body(model);
        let Some(size) = self.textured_size(model, body, face, side) else {
            self.message = Some("That side has no texture".to_string());
            return false;
        };
        let computed = (|| {
            let map = texture::side_map(model, body, face, side)?;
            let geometry = model.body(body)?.geometry();
            let face_data = geometry.face(face)?;
            let plane = geometry.face_plane(face)?;
            let points = geometry.loop_points(&face_data.outer);
            if points.is_empty() {
                return None;
            }
            let center = points.iter().copied().sum::<DVec3>() / points.len() as f64;
            let corners = tile_corners(&map, size, plane.point, plane.normal, center)?;
            Some((map, plane, map.apply(corners[0])))
        })();
        let Some((map, plane, base)) = computed else {
            self.message = Some("Can't position that texture".to_string());
            return false;
        };

        let tool = self.tool;
        self.set_tool(tool);
        self.texture_handles = Some(TextureHandleState {
            face,
            side,
            map,
            base,
            size,
            plane,
            hover: None,
            held: None,
            grab: None,
            preview: map,
        });
        self.message = None;
        true
    }

    /// Hide the texture handles (dropping a held grip); nothing changes in the model.
    pub fn end_texture_handles(&mut self) {
        self.texture_handles = None;
    }

    /// The texture handles to draw, following the cursor while a grip is held; `None` when
    /// they aren't showing or their side has no texture any more.
    pub fn texture_handles(&self, model: &Model) -> Option<TextureHandles> {
        let state = self.texture_handles.as_ref()?;
        let body = self.body(model);
        self.textured_size(model, body, state.face, state.side)?;
        let corners = match state.held {
            Some(_) => {
                let offsets = [
                    DVec2::ZERO,
                    DVec2::new(state.size.x, 0.0),
                    state.size,
                    DVec2::new(0.0, state.size.y),
                ];
                let mut corners = [DVec3::ZERO; 4];
                for (corner, offset) in corners.iter_mut().zip(offsets) {
                    *corner = plane_point_at(
                        &state.preview,
                        state.plane.point,
                        state.plane.normal,
                        state.base + offset,
                    )?;
                }
                corners
            }
            None => self.texture_tile(model)?.3,
        };
        Some(TextureHandles {
            face: state.face,
            side: state.side,
            corners,
            hover: state.hover,
            held: state.held,
        })
    }
}
