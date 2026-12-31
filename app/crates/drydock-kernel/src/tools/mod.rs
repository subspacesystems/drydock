// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Drawing tools: state machines that turn the cursor's inferred points, clicks and typed
//! lengths into edits of one body. No UI: the app runs `infer`, feeds the result in as
//! `Input`, and draws `preview`.
//!
//! Behaviour: `docs/specs/m2-tool-line.md`.

use glam::DVec3;

use crate::model::{BodyId, FaceMaterials, Model, ModelEdit, ModelError, ModelRecord, UndoStack};
use crate::sticky::{EdgeChain, StickyError};
use crate::topology::CurveId;
use crate::units::{ParseError, Unit};

pub mod arc;
pub mod arc3;
pub mod circle;
pub mod line;
pub mod plane;
pub mod rectangle;
pub mod resize;
pub mod rotate;
pub mod scale;
pub mod tape;
pub mod translate;

/// One event for a tool. Points are in the body's coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// The cursor moved; the inferred point under it.
    Move(DVec3),
    /// A click at the inferred point.
    Click(DVec3),
    /// Text from the measurement box, on Enter.
    Typed(String),
    /// Esc: drop the shape in progress.
    Cancel,
}

/// What a tool edits: one body of `model`. Every finished step goes onto `undo`.
pub struct Target<'a> {
    pub model: &'a mut Model,
    pub body: BodyId,
    pub undo: &'a mut UndoStack,
    /// The unit a bare typed number is read in.
    pub unit: Unit,
}

/// Why a tool refused an input. The tool, the model and the undo stack are unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolError {
    /// The typed text is not a length.
    Parse(ParseError),
    /// A typed length needs a shape in progress.
    NotStarted,
    /// A typed length needs a direction, and the cursor gives none.
    NoDirection,
    Geometry(StickyError),
    Model(ModelError),
}

/// Draw `segments` into `target.body` as one undo step labelled `label`, and give every face
/// split from an existing face that face's materials. On error, nothing changes.
pub fn draw_segments(
    target: &mut Target,
    segments: &[(DVec3, DVec3)],
    label: &str,
) -> Result<Vec<EdgeChain>, ToolError> {
    draw_impl(target, segments, None, label).map(|(chains, _)| chains)
}

fn draw_impl(
    target: &mut Target,
    segments: &[(DVec3, DVec3)],
    curve: Option<(&[DVec3], bool)>,
    label: &str,
) -> Result<(Vec<EdgeChain>, Option<CurveId>), ToolError> {
    if segments.is_empty() {
        return Ok((Vec::new(), None));
    }

    let mut edit = ModelEdit::new();
    let mut chains = Vec::with_capacity(segments.len());
    let mut failure = None;
    let mut curve_id = None;
    let result = target
        .model
        .edit_geometry(target.body, &mut edit, |ctx, log| {
            for &(a, b) in segments {
                match ctx.add_edge(a, b, log) {
                    Ok(chain) => chains.push(chain),
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
            if failure.is_none()
                && let Some((points, closed)) = curve
            {
                curve_id = crate::curve::add_curve(ctx, points, closed, log);
            }
        });
    if let Err(error) = result {
        return Err(ToolError::Model(error));
    }
    if failure.is_none()
        && let Some(body) = target.model.body(target.body)
    {
        let after = body.geometry().validate();
        if !after.is_empty() {
            // Only when the edit leaves a fault do we rebuild the geometry from before the
            // line, by undoing its geometry records from the clone, to see whether the line
            // made the fault.
            let mut before = body.geometry().clone();
            for record in edit.records.iter().rev() {
                if let ModelRecord::Geometry(_, geometry) = record {
                    let _ = before.apply(&geometry.inverse());
                }
            }
            let before = before.validate();
            if after.iter().any(|violation| !before.contains(violation)) {
                failure = Some(StickyError::Degenerate);
            }
        }
    }
    if let Some(error) = failure {
        let _ = target.model.apply_edit(&edit.inverse());
        return Err(ToolError::Geometry(error));
    }

    for chain in &chains {
        for &(new, old) in &chain.faces {
            let Some(old) = old else {
                continue;
            };
            let Some(body) = target.model.body(target.body) else {
                let _ = target.model.apply_edit(&edit.inverse());
                return Err(ToolError::Model(ModelError::MissingBody(target.body)));
            };
            let materials = body.face_materials(old);
            if materials == FaceMaterials::default() {
                continue;
            }
            if let Err(error) =
                target
                    .model
                    .set_face_materials(target.body, new, materials, &mut edit)
            {
                let _ = target.model.apply_edit(&edit.inverse());
                return Err(ToolError::Model(error));
            }
        }
    }

    target.undo.push(label, edit);
    Ok((chains, curve_id))
}

/// Draw the polyline through `points` (closing back to the first point when `closed`) like
/// `draw_segments`, and in the same undo step make it a curve with `curve::add_curve`. The
/// curve id is `None` when the points don't make one; the edges are drawn anyway.
/// Behaviour: `docs/specs/m7-curves.md`.
pub fn draw_curve(
    target: &mut Target,
    points: &[DVec3],
    closed: bool,
    label: &str,
) -> Result<(Vec<EdgeChain>, Option<CurveId>), ToolError> {
    let mut segments: Vec<(DVec3, DVec3)> = points.windows(2).map(|w| (w[0], w[1])).collect();
    if closed && points.len() > 2 {
        segments.push((points[points.len() - 1], points[0]));
    }
    draw_impl(target, &segments, Some((points, closed)), label)
}
