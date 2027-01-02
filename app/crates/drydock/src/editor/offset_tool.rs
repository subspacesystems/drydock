// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::faceoffset::{self, FaceOffsetError};

fn offset_error_message(error: &FaceOffsetError) -> Option<&'static str> {
    match error {
        FaceOffsetError::Collapsed => Some("That offset is too big for the face"),
        FaceOffsetError::LoopsCross => Some("The offset edges would cross"),
        FaceOffsetError::Overlap(_, _) => Some("The offset would run into another face"),
        FaceOffsetError::BadDistance => None,
        _ => Some("Can't offset that"),
    }
}

impl Editor {
    /// Offset: the face under the cursor while idle, the face being offset while an offset is
    /// in progress (`docs/specs/m9-offset-tool.md`). `None` for other tools.
    pub fn offset_face(&self) -> Option<FaceId> {
        if self.tool != Tool::Offset {
            return None;
        }
        match self.offset.as_ref() {
            Some(offset) => Some(offset.face),
            None => self.offset_hover,
        }
    }

    /// Offset: the signed distance (positive grows the face) the next click would use; `None`
    /// while no offset is in progress or for other tools.
    pub fn offset_distance(&self) -> Option<f64> {
        if self.tool != Tool::Offset {
            return None;
        }
        self.offset.as_ref().map(|offset| offset.distance)
    }

    /// Drop an offset in progress and the distance the box remembered.
    pub(super) fn idle_offset(&mut self) {
        self.offset = None;
        self.offset_hover = None;
        self.last_offset = None;
    }

    pub(super) fn move_offset(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) {
        let (origin, dir) = self.body_ray(view, cursor);
        self.offset_hover = self.ray_face_at(model, origin, dir).map(|(face, _)| face);
        let Some((face, edge_point, outward)) = self
            .offset
            .as_ref()
            .map(|offset| (offset.face, offset.edge_point, offset.outward))
        else {
            self.hint = None;
            return;
        };

        let Some(plane) = model
            .body(self.body(model))
            .and_then(|body| body.geometry().face_plane(face))
        else {
            return;
        };
        let inf = self.infer_at(model, view, cursor);
        let (snap, axis) = match inf {
            Some(inf) => (inf.snap, inf.axis),
            None => (Snap::Along, None),
        };
        let point = match inf {
            Some(inf)
                if matches!(
                    inf.snap,
                    Snap::Endpoint(_) | Snap::Midpoint(_) | Snap::Intersection(..)
                ) =>
            {
                inf.point
            }
            _ => {
                let denom = plane.normal.dot(dir);
                if denom.abs() < 1e-12 {
                    return;
                }
                let t = plane.normal.dot(plane.point - origin) / denom;
                origin + dir * t
            }
        };
        let distance = (point - edge_point).dot(outward);
        let previous = self.offset.as_ref().map(|offset| offset.distance);
        let segments: Option<Vec<(DVec3, DVec3)>> = if distance.abs() <= TOL {
            Some(Vec::new())
        } else {
            model.body(self.body(model)).and_then(|body| {
                faceoffset::offset_loops(body.geometry(), face, distance)
                    .ok()
                    .map(|loops| {
                        loops
                            .iter()
                            .flat_map(|points| {
                                let n = points.len();
                                (0..n).map(move |i| (points[i], points[(i + 1) % n]))
                            })
                            .collect()
                    })
            })
        };
        let previews = segments.is_some();
        let segments = segments.unwrap_or_default();
        if let Some(offset) = self.offset.as_mut() {
            offset.distance = distance;
            offset.segments = segments;
        }
        self.hint = Some(Inference {
            point,
            snap,
            axis,
            relation: None,
            from_point: None,
        });
        let differs = previous.is_none_or(|previous| (distance - previous).abs() > TOL);
        if differs && (previews || distance.abs() <= TOL) {
            self.message = None;
        }
    }

    pub(super) fn click_offset(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> bool {
        if let Some(offset) = self.offset.as_ref() {
            let distance = offset.distance;
            if distance.abs() <= TOL {
                return false;
            }
            return self.commit_offset(model, distance);
        }

        let Some((face, hit, normal)) = self.face_under(model, view, cursor) else {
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
        let mut nearest: Option<(f64, DVec3, DVec3)> = None;
        for points in &loops {
            let n = points.len();
            for i in 0..n {
                let a = points[i];
                let b = points[(i + 1) % n];
                let distance = drydock_kernel::geom::point_segment_distance(hit, a, b);
                if nearest.as_ref().is_none_or(|(best, _, _)| distance < *best) {
                    let edge = unit_or(b - a, DVec3::X);
                    let outward = unit_or(edge.cross(normal), DVec3::Z);
                    nearest = Some((distance, a, outward));
                }
            }
        }
        let Some((_, edge_point, outward)) = nearest else {
            return false;
        };
        self.offset = Some(OffsetState {
            face,
            edge_point,
            outward,
            distance: 0.0,
            segments: Vec::new(),
        });
        self.hint = Some(Inference {
            point: hit,
            snap: Snap::OnFace(face),
            axis: None,
            relation: None,
            from_point: None,
        });
        false
    }

    fn commit_offset(&mut self, model: &mut Model, distance: f64) -> bool {
        let Some(offset) = self.offset.as_ref() else {
            return false;
        };
        let face = offset.face;
        let body = self.body(model);
        let result = faceoffset::offset_face_shrinking_fills(
            model,
            body,
            face,
            distance,
            &mut self.undo,
            "Offset",
        );
        match result {
            Ok(_) => {
                self.offset = None;
                self.offset_hover = None;
                self.hint = None;
                self.message = None;
                self.typed.clear();
                self.last_offset = Some(distance);
                self.prune(model);
                true
            }
            Err(error) => {
                self.message = offset_error_message(&error).map(str::to_string);
                false
            }
        }
    }

    pub(super) fn enter_offset(&mut self, text: String, model: &mut Model) -> bool {
        let length = match units::parse_length(&text, model.length_format().input_unit()) {
            Ok(length) => length,
            Err(_) => {
                self.message = Some("Not a length".to_string());
                return false;
            }
        };

        if let Some(offset) = self.offset.as_ref() {
            let direction = if offset.distance < 0.0 { -1.0 } else { 1.0 };
            let flip = if length < 0.0 { -1.0 } else { 1.0 };
            let distance = length.abs() * direction * flip;
            return self.commit_offset(model, distance);
        }

        self.message = Some("Click a face first".to_string());
        false
    }
}
