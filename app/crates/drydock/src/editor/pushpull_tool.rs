// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::pushpull::push_pull;

/// The parameter along `start + t·n` of the point closest to the ray `origin + u·dir`.
/// `None` when the line and the ray are parallel.
pub(super) fn closest_on_line(start: DVec3, n: DVec3, origin: DVec3, dir: DVec3) -> Option<f64> {
    let w = start - origin;
    let b = n.dot(dir);
    let denom = 1.0 - b * b;
    if denom.abs() < 1e-12 {
        return None;
    }
    Some((b * dir.dot(w) - n.dot(w)) / denom)
}

impl Editor {
    /// Push/Pull: the face under the cursor while idle, the face being pushed while a push
    /// is in progress (`docs/specs/m3-app-pushpull.md`). `None` for other tools.
    pub fn pushpull_face(&self) -> Option<FaceId> {
        if self.tool != Tool::PushPull {
            return None;
        }
        match self.push.as_ref() {
            Some(push) => Some(push.face),
            None => self.push_hover,
        }
    }

    /// In world coordinates, the marker on the moved face and the snapped point the distance
    /// comes from (`docs/specs/m23-extrude-snap.md`).
    pub fn pushpull_guide(&self) -> Option<[DVec3; 2]> {
        if self.tool != Tool::PushPull {
            return None;
        }
        let push = self.push.as_ref()?;
        let snapped = push.guide?;
        let marker = push.start + push.normal * push.distance;
        (marker.distance(snapped) > TOL).then_some([self.to_world(marker), self.to_world(snapped)])
    }

    /// Push/Pull: the signed distance along the face's front normal that the next click
    /// would use; `None` while no push is in progress or for other tools.
    pub fn pushpull_distance(&self) -> Option<f64> {
        if self.tool != Tool::PushPull {
            return None;
        }
        self.push.as_ref().map(|push| push.distance)
    }

    pub(super) fn move_push(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) {
        let (origin, dir) = self.body_ray(view, cursor);
        self.push_hover = self.ray_face_at(model, origin, dir).map(|(face, _)| face);
        if self.push.is_none() {
            self.hint = None;
            return;
        }

        let inf = self.infer_at(model, view, cursor);
        let (origin, dir) = self.body_ray(view, cursor);
        let mut snapped = None;
        let distance = {
            let push = self.push.as_ref().expect("pushing");
            match inf {
                Some(inf)
                    if matches!(
                        inf.snap,
                        Snap::Endpoint(_) | Snap::Midpoint(_) | Snap::Intersection(..)
                    ) =>
                {
                    snapped = Some(inf);
                    Some((inf.point - push.start).dot(push.normal))
                }
                Some(inf) if matches!(inf.snap, Snap::OnEdge(_) | Snap::OnFace(_)) => {
                    let parallel = match inf.snap {
                        Snap::OnFace(_) => {
                            infer::face_normal_in(model, &self.path, !self.hide_rest, origin, dir)
                                .is_some_and(|normal| normal.cross(push.normal).length() < 1e-6)
                        }
                        _ => true,
                    };
                    let along = (inf.point - push.start).dot(push.normal);
                    if parallel && along.abs() > TOL {
                        snapped = Some(inf);
                        Some(along)
                    } else {
                        closest_on_line(push.start, push.normal, origin, dir)
                    }
                }
                _ => closest_on_line(push.start, push.normal, origin, dir),
            }
        };
        if let Some(distance) = distance
            && let Some(push) = self.push.as_mut()
        {
            push.distance = distance;
        }
        if let Some(push) = self.push.as_mut() {
            push.guide = snapped.map(|inf| inf.point);
        }

        let push = self.push.as_ref().expect("pushing");
        let (snap, axis) = match snapped {
            Some(inf) => (inf.snap, inf.axis),
            None => (Snap::Along, None),
        };
        self.hint = Some(Inference {
            point: push.start + push.normal * push.distance,
            snap,
            axis,
            relation: None,
            from_point: None,
        });
    }

    pub(super) fn click_push(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        count: u32,
    ) -> bool {
        if count >= 2 {
            self.push = None;
            self.hint = None;
            let Some(last) = self.last_push else {
                return false;
            };
            let Some((face, _, _)) = self.face_under(model, view, cursor) else {
                return false;
            };
            return self.commit_push(model, face, last.distance);
        }

        if let Some(push) = self.push.as_ref() {
            let (face, distance) = (push.face, push.distance);
            if distance.abs() <= TOL {
                return false;
            }
            return self.commit_push(model, face, distance);
        }

        let Some((face, start, normal)) = self.face_under(model, view, cursor) else {
            return false;
        };
        let Some(body) = model.body(self.body(model)) else {
            return false;
        };
        let ctx = body.geometry();
        let Some(face_data) = ctx.face(face) else {
            return false;
        };
        let mut loops = vec![ctx.loop_points(&face_data.outer)];
        for inner in &face_data.inner {
            loops.push(ctx.loop_points(inner));
        }
        self.push = Some(PushState {
            face,
            start,
            normal,
            distance: 0.0,
            loops,
            guide: None,
        });
        self.hint = Some(Inference {
            point: start,
            snap: Snap::OnFace(face),
            axis: None,
            relation: None,
            from_point: None,
        });
        false
    }

    pub(super) fn enter_push(&mut self, text: String, model: &mut Model) -> bool {
        let length = match units::parse_length(&text, model.length_format().input_unit()) {
            Ok(length) => length,
            Err(_) => {
                self.message = Some("Not a length".to_string());
                return false;
            }
        };

        if let Some(push) = self.push.as_ref() {
            let direction = if push.distance < 0.0 { -1.0 } else { 1.0 };
            let flip = if length < 0.0 { -1.0 } else { 1.0 };
            return self.commit_push(model, push.face, length.abs() * direction * flip);
        }

        let Some(last) = self.last_push else {
            return false;
        };
        if self.undo.undo_count() != last.undo_count || self.undo.redo_count() != 0 {
            return false;
        }
        if self.undo.undo(model).ok().flatten().is_none() {
            return false;
        }

        let direction = if last.distance < 0.0 { -1.0 } else { 1.0 };
        let flip = if length < 0.0 { -1.0 } else { 1.0 };
        let distance = length.abs() * direction * flip;
        match push_pull(
            model,
            self.body(model),
            last.face,
            distance,
            &mut self.undo,
            "Extrude",
        ) {
            Ok(_) => {
                self.message = None;
                self.push = None;
                self.hint = None;
                self.last_push = Some(LastPush {
                    face: last.face,
                    distance,
                    undo_count: self.undo.undo_count(),
                });
                self.prune(model);
                true
            }
            Err(_) => {
                let _ = self.undo.redo(model);
                self.message = Some("Can't extrude that".to_string());
                false
            }
        }
    }

    fn commit_push(&mut self, model: &mut Model, face: FaceId, distance: f64) -> bool {
        match push_pull(
            model,
            self.body(model),
            face,
            distance,
            &mut self.undo,
            "Extrude",
        ) {
            Ok(_) => {
                self.push = None;
                self.push_hover = None;
                self.hint = None;
                self.message = None;
                self.typed.clear();
                self.last_push = Some(LastPush {
                    face,
                    distance,
                    undo_count: self.undo.undo_count(),
                });
                self.prune(model);
                true
            }
            Err(_) => {
                self.message = Some("Can't extrude that".to_string());
                false
            }
        }
    }
}
