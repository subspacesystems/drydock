// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The hovered edge and point that Line and Move take directions from
//! (`docs/specs/m22-snap-hover-tools.md`, `docs/specs/m22-snap-hover-point.md`).

use super::*;

impl Editor {
    /// Drop the hovered reference edge.
    pub(super) fn clear_edge_reference(&mut self) {
        self.edge_reference = None;
    }

    /// Drop the hovered reference point and any lock through it.
    pub(super) fn clear_point_reference(&mut self) {
        self.point_reference = None;
        self.shift_point_lock = None;
    }

    /// Drop a Shift lock through the hovered point.
    pub(super) fn clear_point_lock(&mut self) {
        self.shift_point_lock = None;
    }

    /// Whether `tool` may have reference geometry: only Line and Move, not paste or placing.
    fn reference_tool_allowed(&self) -> bool {
        self.paste.is_none()
            && self.placing.is_none()
            && matches!(self.tool, Tool::Line | Tool::Move)
    }

    /// Line's start or Move's From point, when that tool may have a reference edge.
    fn edge_reference_anchor(&self) -> Option<DVec3> {
        if !self.reference_tool_allowed() {
            return None;
        }
        match self.tool {
            Tool::Line => self.line.anchor(),
            Tool::Move => self.translate.from(),
            _ => None,
        }
    }

    /// The reference edge and point to pass to inference. Only Line and Move have them; the
    /// edge needs an anchor, the point works with or without one.
    pub(super) fn active_reference(&self) -> Option<infer::Reference> {
        let edge = if self.edge_reference_anchor().is_some() {
            self.edge_reference
        } else {
            None
        };
        let point = if self.reference_tool_allowed() {
            self.point_reference
        } else {
            None
        };
        if edge.is_none() && point.is_none() {
            return None;
        }
        let point_lock = point.and(self.shift_point_lock);
        Some(infer::Reference {
            edge,
            point,
            point_lock,
        })
    }

    /// Drop the references when the anchor moved to a new point or went away. The point stays
    /// through the click that sets the first anchor.
    pub(super) fn drop_edge_reference_if_anchor_changed(&mut self, before: Option<DVec3>) {
        let now = self.edge_reference_anchor();
        if now != before {
            self.clear_edge_reference();
        }
        let moved = match (before, now) {
            (Some(a), Some(b)) => a != b,
            (Some(_), None) => true,
            _ => false,
        };
        if moved {
            self.clear_point_reference();
        }
    }

    /// Remember a qualifying hovered point: an endpoint, midpoint, center or intersection,
    /// with no lock, at any depth in the open component.
    fn update_point_reference(&mut self, inference: &Inference) {
        if !self.reference_tool_allowed() || self.is_locked() {
            return;
        }
        if !matches!(
            inference.snap,
            Snap::Endpoint(_) | Snap::Midpoint(_) | Snap::Center(_) | Snap::Intersection(..)
        ) {
            return;
        }
        if self
            .edge_reference_anchor()
            .is_some_and(|anchor| inference.point.distance(anchor) <= 1e-6)
        {
            return;
        }
        self.point_reference = Some(inference.point);
    }

    /// Remember the edge under a qualifying hover. Only a hover whose answer is `OnEdge` or
    /// `Midpoint`, with no axis, relation or lock, adopts its edge. The reference point is
    /// updated independently.
    pub(super) fn update_edge_reference(
        &mut self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
        inference: &Inference,
    ) {
        self.update_point_reference(inference);
        if self.is_locked()
            || inference.axis.is_some()
            || inference.relation.is_some()
            || inference.from_point.is_some()
            || !matches!(inference.snap, Snap::OnEdge(_) | Snap::Midpoint(_))
            || self.edge_reference_anchor().is_none()
        {
            return;
        }
        let edge = self.with_probe(
            view,
            cursor,
            self.inference_anchor(),
            self.lock_body(),
            |probe| infer::edge_under(model, &self.path, !self.hide_rest, probe),
        );
        if let Some(edge) = edge {
            self.edge_reference = Some(edge);
        }
    }
}
