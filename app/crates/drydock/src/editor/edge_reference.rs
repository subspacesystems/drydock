// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The hovered edge that Line and Move take directions from
//! (`docs/specs/m22-snap-hover-tools.md`).

use super::*;

impl Editor {
    /// Drop the hovered reference edge.
    pub(super) fn clear_edge_reference(&mut self) {
        self.edge_reference = None;
    }

    /// Line's start or Move's From point, when that tool may have a reference edge.
    fn edge_reference_anchor(&self) -> Option<DVec3> {
        if self.paste.is_some() || self.placing.is_some() {
            return None;
        }
        match self.tool {
            Tool::Line => self.line.anchor(),
            Tool::Move => self.translate.from(),
            _ => None,
        }
    }

    /// The reference edge to pass to inference: only Line and Move have one, while anchored.
    // `Reference` may carry more than the edge.
    #[allow(clippy::needless_update)]
    pub(super) fn active_reference(&self) -> Option<infer::Reference> {
        self.edge_reference_anchor()?;
        self.edge_reference.map(|edge| infer::Reference {
            edge: Some(edge),
            ..Default::default()
        })
    }

    /// Drop the reference when the anchor moved to a new point or went away.
    pub(super) fn drop_edge_reference_if_anchor_changed(&mut self, before: Option<DVec3>) {
        if self.edge_reference_anchor() != before {
            self.clear_edge_reference();
        }
    }

    /// Remember the edge under a qualifying hover. Only a hover whose answer is `OnEdge` or
    /// `Midpoint`, with no axis, relation or lock, adopts its edge.
    pub(super) fn update_edge_reference(
        &mut self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
        inference: &Inference,
    ) {
        if self.lock().is_some()
            || inference.axis.is_some()
            || inference.relation.is_some()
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
