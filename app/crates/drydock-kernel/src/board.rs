// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Boards and panels: component definitions whose box is made from a fixed set of values (a
//! stock item, a length, and for a board an optional rip width and planed thickness, for a
//! panel a width). Identical values share one definition; changing an instance's values
//! points it at the matching definition (made when there is none); a definition can be turned
//! freeform, keeping its stock and dropping the values.
//!
//! Behaviour: `docs/specs/m14-board-kernel.md`; in the native file, the `board` and `panel`
//! records (`docs/format.md`, version 10). The values are stored with the stock items and
//! changed by `StockRecord::SetBoard`.
//!
//! The values are plain numbers and a stock reference: never expressions, and never taken
//! from another component or from the parent (`docs/specs/m14-board-kernel.md`, design limit).
//!
//! Axes of a board or panel definition: the box runs from the origin to
//! `(length, width, thickness)`: length along +x, width along +y, thickness along +z. End 0
//! is the face at x = 0, end 1 the face at x = length.
//!
//! A board's ends may be cut at an angle (`EndCut`, `docs/specs/m14-end-cuts.md`): each end
//! face then leans, but the board still spans x = 0 to x = length (the long-point length),
//! keeps its 8 corners, 12 edges and 6 faces in the same order, and stays a closed solid
//! with planar faces.
//!
//! A board cut from stock with a profile (`StockItem::profile`, `docs/specs/m19-profile-board.md`)
//! is that outline extruded along +x instead of a box: profile x is y, profile y is z. With `n`
//! points it has 2n corners (`profile_corners`), 3n edges and n + 2 faces. It is always the
//! stock's full width and thickness (no rip width or planed thickness).

use std::collections::{BTreeMap, HashSet};

use glam::{DMat4, DVec2, DVec3};

use crate::component::unique_definition_name;
use crate::geom::LINEAR_TOL;
use crate::model::{
    BodyId, DefinitionId, FaceMaterials, Instance, InstanceId, Model, ModelEdit, ModelError,
    ModelRecord,
};
use crate::stock_items::{StockId, StockItem, StockKind, StockRecord};
use crate::topology::{EdgeId, EdgeUse, Face, Loop, TopoError, VertexId};

/// The largest miter or bevel angle, in degrees, either sign (inclusive).
pub const MAX_END_ANGLE: f64 = 80.0;

/// Two end cut angles match when they differ by at most this many degrees; an angle within
/// this of 0 counts as no cut in `end_cut_text`.
pub const END_ANGLE_TOL: f64 = 1e-6;

/// How one end of a board is cut, in degrees; both 0 (the default) is a square end. Each
/// angle is finite and at most `MAX_END_ANGLE` either way.
///
/// The end face is the plane through the end's long point that leans by `miter` about the
/// thickness axis (z) and by `bevel` about the width axis (y). Measured inward from the end's
/// long point along x, the cut takes away `inset(y, z) = tan(miter)·y + tan(bevel)·z` less
/// its smallest value over the corners of the cross-section (so the least inset is 0; the
/// four corners of a box, the points of a profile):
/// a positive miter makes the end shorter along the back face (y = width), a
/// negative one along the front face (y = 0); a positive bevel makes it shorter along the
/// top face (z = thickness), a negative one along the bottom (z = 0). The same rule holds at
/// both ends, so a board with the same positive miter at both ends is shorter along its back
/// (a picture frame side), and one with opposite miters is a parallelogram.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EndCut {
    /// About the thickness axis (z), cutting across the width; degrees.
    pub miter: f64,
    /// About the width axis (y), cutting across the thickness; degrees.
    pub bevel: f64,
}

impl EndCut {
    /// A square end.
    pub const SQUARE: EndCut = EndCut {
        miter: 0.0,
        bevel: 0.0,
    };

    pub fn new(miter: f64, bevel: f64) -> EndCut {
        EndCut { miter, bevel }
    }

    /// Both angles exactly 0.
    pub fn is_square(&self) -> bool {
        self.miter == 0.0 && self.bevel == 0.0
    }
}

/// A board's values. Build with `BoardParams::new` and set the other fields; later tasks may
/// add fields, so outside this crate a struct literal isn't possible.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct BoardParams {
    /// A board stock item (`StockKind::Board`).
    pub stock: StockId,
    /// Along x, meters; finite and > 0: the long-point length, from the farthest point of
    /// end 0 (x = 0) to the farthest point of end 1 (x = length), whatever the end cuts. May
    /// be longer than every length the item lists.
    pub length: f64,
    /// Along y, meters: the width ripped to; `None` is the stock's full width. When set,
    /// finite, > 0 and at most the stock's width (+ `geom::LINEAR_TOL`).
    pub rip: Option<f64>,
    /// Along z, meters: the thickness planed to; `None` is the stock's full thickness. When
    /// set, finite, > 0 and at most the stock's thickness (+ `geom::LINEAR_TOL`).
    pub planed: Option<f64>,
    /// The cuts at end 0 (x = 0) and end 1 (x = length). The cuts may not meet: along each of
    /// the four long edges, more than `geom::LINEAR_TOL` of the board is left between them.
    pub ends: [EndCut; 2],
}

impl BoardParams {
    /// A board of `stock` cut to `length`, full width and thickness, square ends.
    pub fn new(stock: StockId, length: f64) -> BoardParams {
        BoardParams {
            stock,
            length,
            rip: None,
            planed: None,
            ends: [EndCut::SQUARE; 2],
        }
    }
}

/// A panel's values. Its thickness is always the sheet's.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelParams {
    /// A sheet stock item (`StockKind::Sheet`).
    pub stock: StockId,
    /// Along x, meters; finite, > 0 and at most the sheet's length (+ `geom::LINEAR_TOL`).
    pub length: f64,
    /// Along y, meters; finite, > 0 and at most the sheet's width (+ `geom::LINEAR_TOL`).
    pub width: f64,
}

impl PanelParams {
    pub fn new(stock: StockId, length: f64, width: f64) -> PanelParams {
        PanelParams {
            stock,
            length,
            width,
        }
    }
}

/// What a parametric definition is.
#[derive(Clone, Debug, PartialEq)]
pub enum PartParams {
    Board(BoardParams),
    Panel(PanelParams),
}

impl PartParams {
    /// The stock item it is made from.
    pub fn stock(&self) -> StockId {
        match self {
            PartParams::Board(board) => board.stock,
            PartParams::Panel(panel) => panel.stock,
        }
    }
}

impl From<BoardParams> for PartParams {
    fn from(board: BoardParams) -> PartParams {
        PartParams::Board(board)
    }
}

impl From<PanelParams> for PartParams {
    fn from(panel: PanelParams) -> PartParams {
        PartParams::Panel(panel)
    }
}

fn is_positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= LINEAR_TOL
}

fn optional_close(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => close(a, b),
        _ => false,
    }
}

/// How far in from an end's long point the end face is at (y, z) of the cross-section.
fn end_inset(cut: EndCut, y: f64, z: f64, width: f64, thickness: f64) -> f64 {
    let m = cut.miter.to_radians().tan();
    let b = cut.bevel.to_radians().tan();
    m * y + b * z - (m * width).min(0.0) - (b * thickness).min(0.0)
}

/// Whether two pairs of end cuts match: each of the four angles, end by end, within
/// `END_ANGLE_TOL`. (Ends are not swapped and signs are not flipped.)
pub fn ends_match(a: &[EndCut; 2], b: &[EndCut; 2]) -> bool {
    a.iter().zip(b.iter()).all(|(a, b)| {
        (a.miter - b.miter).abs() <= END_ANGLE_TOL && (a.bevel - b.bevel).abs() <= END_ANGLE_TOL
    })
}

/// One end's description: the miter and bevel that are not within `END_ANGLE_TOL` of 0,
/// miter first, joined by `", "`.
fn end_description(cut: EndCut) -> String {
    let angle = |value: f64| {
        let text = format!("{:.1}", value.abs());
        let text = text.strip_suffix(".0").unwrap_or(&text);
        format!("{text}°")
    };
    let mut parts = Vec::new();
    if cut.miter.abs() > END_ANGLE_TOL {
        parts.push(format!("{} miter", angle(cut.miter)));
    }
    if cut.bevel.abs() > END_ANGLE_TOL {
        parts.push(format!("{} bevel", angle(cut.bevel)));
    }
    parts.join(", ")
}

/// The end cuts as the cut list shows them (see the spec): `""` for square ends,
/// `"45° miter one end"`, `"45° miter, 30° bevel both ends"`,
/// `"45° miter one end; 22.5° miter other end"`.
pub fn end_cut_text(ends: &[EndCut; 2]) -> String {
    let first = end_description(ends[0]);
    let second = end_description(ends[1]);
    match (first.is_empty(), second.is_empty()) {
        (true, true) => String::new(),
        (false, true) => format!("{first} one end"),
        (true, false) => format!("{second} one end"),
        (false, false) if first == second => format!("{first} both ends"),
        (false, false) => format!("{first} one end; {second} other end"),
    }
}

/// The eight corners of a board of `size` (length, width, thickness) with these end cuts, in
/// the box's vertex order: (end 0, y 0), (end 1, y 0), (end 1, y W), (end 0, y W) at z = 0,
/// then the same four at z = T. With square ends, the corners of the box from the origin to
/// `size`. Doesn't check the values.
pub fn board_corners(size: DVec3, ends: &[EndCut; 2]) -> [DVec3; 8] {
    let (width, thickness) = (size.y, size.z);
    let mut corners = [DVec3::ZERO; 8];
    let mut index = 0;
    for z in [0.0, thickness] {
        for (end, y) in [(0, 0.0), (1, 0.0), (1, width), (0, width)] {
            let inset = end_inset(ends[end], y, z, width, thickness);
            let x = if end == 0 { inset } else { size.x - inset };
            corners[index] = DVec3::new(x, y, z);
            index += 1;
        }
    }
    corners
}

/// The corners of a board of `length` with cross-section `profile` (`StockItem::profile`) and
/// these end cuts: each profile point at end 0, in the profile's order, then each at end 1.
/// Point (x, y) is at y = x, z = y; its x is the end's inset there, measured from the long
/// point (see `EndCut`), so the corners span exactly x = 0 to `length`. Doesn't check the
/// values.
pub fn profile_corners(length: f64, profile: &[DVec2], ends: &[EndCut; 2]) -> Vec<DVec3> {
    let start = profile_insets(ends[0], profile);
    let end = profile_insets(ends[1], profile);
    let at_start = profile
        .iter()
        .zip(&start)
        .map(|(p, &inset)| DVec3::new(inset, p.x, p.y));
    let at_end = profile
        .iter()
        .zip(&end)
        .map(|(p, &inset)| DVec3::new(length - inset, p.x, p.y));
    at_start.chain(at_end).collect()
}

/// Each profile point's inset from the end's long point: `tan(miter)·y + tan(bevel)·z` less
/// the smallest such value over `profile`.
fn profile_insets(cut: EndCut, profile: &[DVec2]) -> Vec<f64> {
    let m = cut.miter.to_radians().tan();
    let b = cut.bevel.to_radians().tan();
    let raw: Vec<f64> = profile.iter().map(|p| m * p.x + b * p.y).collect();
    let least = raw.iter().copied().fold(f64::INFINITY, f64::min);
    raw.into_iter().map(|value| value - least).collect()
}

/// Whether two sets of values describe the same board or panel: the same variant and stock
/// item, every length within `geom::LINEAR_TOL`, an optional value set on both or on
/// neither, and a board's end cuts matching (`ends_match`).
pub fn params_match(a: &PartParams, b: &PartParams) -> bool {
    match (a, b) {
        (PartParams::Board(a), PartParams::Board(b)) => {
            a.stock == b.stock
                && close(a.length, b.length)
                && optional_close(a.rip, b.rip)
                && optional_close(a.planed, b.planed)
                && ends_match(&a.ends, &b.ends)
        }
        (PartParams::Panel(a), PartParams::Panel(b)) => {
            a.stock == b.stock && close(a.length, b.length) && close(a.width, b.width)
        }
        _ => false,
    }
}

/// The values `params` take when their stock item becomes `item` (`docs/specs/m14-board-restock.md`):
/// a board's `rip` or `planed` value more than `geom::LINEAR_TOL` bigger than the item's
/// width or thickness becomes `None` (the full width or thickness); a panel's `length` or
/// `width` more than `LINEAR_TOL` bigger than the sheet's becomes exactly the sheet's (never
/// swapped). When `item` has a profile, a board's `rip` and `planed` values both become
/// `None`. Everything else, the stock id and end cuts included, stays as given; values of
/// the wrong kind for `item` come back unchanged. A UI can compare the result with `params`
/// to tell the user which parts a stock change cuts down.
pub fn restock_params(params: &PartParams, item: &StockItem) -> PartParams {
    match params {
        PartParams::Board(board) => {
            let StockKind::Board { width, .. } = &item.kind else {
                return params.clone();
            };
            let mut result = board.clone();
            if item.profile.is_some() {
                result.rip = None;
                result.planed = None;
                return PartParams::Board(result);
            }
            if let Some(rip) = board.rip
                && rip > *width + LINEAR_TOL
            {
                result.rip = None;
            }
            if let Some(planed) = board.planed
                && planed > item.thickness + LINEAR_TOL
            {
                result.planed = None;
            }
            PartParams::Board(result)
        }
        PartParams::Panel(panel) => {
            let StockKind::Sheet { length, width } = &item.kind else {
                return params.clone();
            };
            let mut result = panel.clone();
            if panel.length > *length + LINEAR_TOL {
                result.length = *length;
            }
            if panel.width > *width + LINEAR_TOL {
                result.width = *width;
            }
            PartParams::Panel(result)
        }
    }
}

/// The six faces of the box, outward-facing, in order: bottom, top, front, back, end 1, end 0.
const BOX_FACES: [&[usize]; 6] = [
    &[0, 3, 2, 1],
    &[4, 5, 6, 7],
    &[0, 1, 5, 4],
    &[2, 3, 7, 6],
    &[1, 2, 6, 5],
    &[3, 0, 4, 7],
];

/// The box `params` make against `item`, whose rules `board_size` checks.
pub(crate) fn board_size_for_item(
    params: &PartParams,
    item: &StockItem,
) -> Result<DVec3, ModelError> {
    match params {
        PartParams::Board(board) => {
            let StockKind::Board { width, .. } = &item.kind else {
                return Err(ModelError::BadBoard);
            };
            if !is_positive(board.length) {
                return Err(ModelError::BadBoard);
            }
            if item.profile.is_some() && (board.rip.is_some() || board.planed.is_some()) {
                return Err(ModelError::BadBoard);
            }
            if let Some(rip) = board.rip
                && !(is_positive(rip) && rip <= *width + LINEAR_TOL)
            {
                return Err(ModelError::BadBoard);
            }
            if let Some(planed) = board.planed
                && !(is_positive(planed) && planed <= item.thickness + LINEAR_TOL)
            {
                return Err(ModelError::BadBoard);
            }
            for cut in &board.ends {
                if !cut.miter.is_finite()
                    || !cut.bevel.is_finite()
                    || cut.miter.abs() > MAX_END_ANGLE
                    || cut.bevel.abs() > MAX_END_ANGLE
                {
                    return Err(ModelError::BadBoard);
                }
            }
            let size = DVec3::new(
                board.length,
                board.rip.unwrap_or(*width),
                board.planed.unwrap_or(item.thickness),
            );
            if let Some(profile) = &item.profile {
                let start = profile_insets(board.ends[0], profile);
                let end = profile_insets(board.ends[1], profile);
                for (a, b) in start.iter().zip(&end) {
                    let remaining = board.length - a - b;
                    if remaining.is_nan() || remaining <= LINEAR_TOL {
                        return Err(ModelError::BadBoard);
                    }
                }
            } else {
                for (y, z) in [(0.0, 0.0), (size.y, 0.0), (0.0, size.z), (size.y, size.z)] {
                    let remaining = board.length
                        - end_inset(board.ends[0], y, z, size.y, size.z)
                        - end_inset(board.ends[1], y, z, size.y, size.z);
                    if remaining.is_nan() || remaining <= LINEAR_TOL {
                        return Err(ModelError::BadBoard);
                    }
                }
            }
            Ok(size)
        }
        PartParams::Panel(panel) => {
            let StockKind::Sheet { length, width } = &item.kind else {
                return Err(ModelError::BadBoard);
            };
            if !is_positive(panel.length)
                || !is_positive(panel.width)
                || panel.length > *length + LINEAR_TOL
                || panel.width > *width + LINEAR_TOL
            {
                return Err(ModelError::BadBoard);
            }
            Ok(DVec3::new(panel.length, panel.width, item.thickness))
        }
    }
}

/// The corners and outward faces of the shape `params` make against `item` at `size`.
pub(crate) fn board_shape(
    size: DVec3,
    params: &PartParams,
    item: &StockItem,
) -> (Vec<DVec3>, Vec<Vec<usize>>) {
    if let (PartParams::Board(board), Some(profile)) = (params, &item.profile) {
        let n = profile.len();
        let corners = profile_corners(board.length, profile, &board.ends);
        let mut faces: Vec<Vec<usize>> = (0..n)
            .map(|k| {
                let j = (k + 1) % n;
                vec![k, j, n + j, n + k]
            })
            .collect();
        faces.push((n..2 * n).collect());
        faces.push((0..n).rev().collect());
        return (corners, faces);
    }
    let ends = match params {
        PartParams::Board(board) => board.ends,
        PartParams::Panel(_) => [EndCut::SQUARE; 2],
    };
    let corners = board_corners(size, &ends).to_vec();
    let faces = BOX_FACES.iter().map(|face| face.to_vec()).collect();
    (corners, faces)
}

/// Put a clean solid with these corners and outward faces (each a loop of corner indices) into
/// the definition's fresh body.
pub(crate) fn insert_box(
    model: &mut Model,
    definition: DefinitionId,
    corners: &[DVec3],
    faces: &[Vec<usize>],
    log: &mut ModelEdit,
) -> Result<(), ModelError> {
    let body = BodyId::Definition(definition);
    model
        .edit_geometry(body, log, |ctx, edit| -> Result<(), TopoError> {
            let vertices: Vec<VertexId> = corners
                .iter()
                .map(|&position| ctx.insert_vertex(position, edit))
                .collect();
            let mut edges: BTreeMap<(usize, usize), EdgeId> = BTreeMap::new();
            for face in faces {
                let mut uses = Vec::with_capacity(face.len());
                for i in 0..face.len() {
                    let (a, b) = (face[i], face[(i + 1) % face.len()]);
                    let key = (a.min(b), a.max(b));
                    let edge = match edges.get(&key) {
                        Some(&edge) => edge,
                        None => {
                            let edge = ctx.insert_edge(vertices[key.0], vertices[key.1], edit)?;
                            edges.insert(key, edge);
                            edge
                        }
                    };
                    uses.push(if a < b {
                        EdgeUse::forward(edge)
                    } else {
                        EdgeUse::backward(edge)
                    });
                }
                ctx.insert_face(
                    Face {
                        outer: Loop { uses },
                        inner: Vec::new(),
                    },
                    edit,
                )?;
            }
            Ok(())
        })?
        .map_err(ModelError::Topo)?;
    Ok(())
}

impl Model {
    /// The values of a board or panel definition; `None` for any other definition or an
    /// unknown id.
    pub fn board_params(&self, definition: DefinitionId) -> Option<&PartParams> {
        self.stock_store().boards().get(&definition)
    }

    /// Whether the definition is a board or panel (has values). Tools that change a
    /// definition's geometry ask this first and turn it freeform (`turn_freeform`).
    pub fn is_parametric(&self, definition: DefinitionId) -> bool {
        self.board_params(definition).is_some()
    }

    /// Every board or panel definition with its values, ascending definition id.
    pub fn board_definitions(&self) -> impl Iterator<Item = (DefinitionId, &PartParams)> + '_ {
        self.stock_store()
            .boards()
            .iter()
            .map(|(definition, params)| (*definition, params))
    }

    /// The box the values make: (length, width, thickness) in meters, along x, y and z. A
    /// board's width and thickness are its rip and planed values, or the stock's width and
    /// thickness when unset; a panel's thickness is the sheet's. End cuts don't change it
    /// (the length is the long-point length), and nor does a profile. Errors: `MissingStock`;
    /// then `BadBoard` when a board of profiled stock has a rip or planed value, when the
    /// stock item is the wrong kind or a value breaks its rule (end cuts too: an angle past
    /// `MAX_END_ANGLE`, or cuts that meet).
    pub fn board_size(&self, params: &PartParams) -> Result<DVec3, ModelError> {
        let item = self
            .stock_item(params.stock())
            .ok_or(ModelError::MissingStock(params.stock()))?;
        board_size_for_item(params, item)
    }

    /// The lowest-id board or panel definition whose values match `params` (`params_match`).
    pub fn find_board_definition(&self, params: &PartParams) -> Option<DefinitionId> {
        self.find_board_definition_skipping(params, &HashSet::new())
    }

    /// As `find_board_definition`, passing over the definitions in `skip`.
    pub(crate) fn find_board_definition_skipping(
        &self,
        params: &PartParams,
        skip: &HashSet<DefinitionId>,
    ) -> Option<DefinitionId> {
        self.board_definitions()
            .filter(|(definition, _)| !skip.contains(definition))
            .find(|(_, other)| params_match(other, params))
            .map(|(definition, _)| definition)
    }

    /// The definition for `params`: the existing match, or a new component definition named
    /// after the stock item (`component::unique_definition_name`) holding the box, made from
    /// the stock item, with these values. Appends nothing when a match exists. Errors (nothing
    /// changes): as `board_size`.
    pub fn board_definition(
        &mut self,
        params: &PartParams,
        log: &mut ModelEdit,
    ) -> Result<DefinitionId, ModelError> {
        self.board_definition_skipping(params, log, &HashSet::new())
    }

    /// As `board_definition`, passing over the definitions in `skip` when looking for a match:
    /// it makes a new definition when every match is in `skip`.
    pub(crate) fn board_definition_skipping(
        &mut self,
        params: &PartParams,
        log: &mut ModelEdit,
        skip: &HashSet<DefinitionId>,
    ) -> Result<DefinitionId, ModelError> {
        let size = self.board_size(params)?;
        if let Some(definition) = self.find_board_definition_skipping(params, skip) {
            return Ok(definition);
        }
        let stock = params.stock();
        let base = self
            .stock_item(stock)
            .map(|item| item.name.clone())
            .unwrap_or_default();
        let (corners, faces) = {
            let item = self.stock_item(stock).expect("stock checked by board_size");
            board_shape(size, params, item)
        };
        let name = unique_definition_name(self, &base, false);
        let mut local = ModelEdit::new();
        let definition = self.add_definition(
            crate::model::DefinitionInfo { name, group: false },
            &mut local,
        );
        let outcome = (|| -> Result<(), ModelError> {
            insert_box(self, definition, &corners, &faces, &mut local)?;
            self.set_made_from(definition, Some(stock), &mut local)?;
            let record = ModelRecord::Stock(StockRecord::SetBoard {
                definition,
                from: None,
                to: Some(params.clone()),
            });
            self.apply(&record)?;
            local.records.push(record);
            Ok(())
        })();
        if let Err(error) = outcome {
            let _ = self.apply_edit(&local.inverse());
            return Err(error);
        }
        log.records.extend(local.records);
        Ok(definition)
    }

    /// Place a board or panel in `body` at `transform` (definition coordinates into the
    /// body's): `board_definition`, then one unnamed, unpainted instance. Returns the
    /// instance. Errors (nothing changes): `MissingBody`, then as `board_size`.
    pub fn add_board(
        &mut self,
        body: BodyId,
        params: &PartParams,
        transform: DMat4,
        log: &mut ModelEdit,
    ) -> Result<InstanceId, ModelError> {
        if self.body(body).is_none() {
            return Err(ModelError::MissingBody(body));
        }
        self.board_size(params)?;
        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<InstanceId, ModelError> {
            let definition = self.board_definition(params, &mut local)?;
            let instance = Instance {
                definition,
                transform,
                name: String::new(),
                material: None,
            };
            self.add_instance(body, instance, &mut local)
        })();
        match outcome {
            Ok(instance) => {
                log.records.extend(local.records);
                Ok(instance)
            }
            Err(error) => {
                let _ = self.apply_edit(&local.inverse());
                Err(error)
            }
        }
    }

    /// Give one instance of a board or panel new values: point it at `board_definition(params)`
    /// (its transform, name, material and tag stay). Nothing is appended when that is already
    /// its definition. The definition it leaves is removed when nothing uses it any more (see
    /// the spec). Errors (nothing changes): `UnknownInstance`, `NotBoard` (its definition has
    /// no values), then as `board_size`.
    pub fn set_board_params(
        &mut self,
        instance: InstanceId,
        params: &PartParams,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        self.set_board_params_skipping(instance, params, log, &HashSet::new())
    }

    /// As `set_board_params`, passing over the definitions in `skip` when looking for the new
    /// values' definition: it makes one even when a skipped definition matches.
    pub(crate) fn set_board_params_skipping(
        &mut self,
        instance: InstanceId,
        params: &PartParams,
        log: &mut ModelEdit,
        skip: &HashSet<DefinitionId>,
    ) -> Result<(), ModelError> {
        let location = self
            .instance_location(instance)
            .ok_or(ModelError::UnknownInstance(instance))?;
        let definition = self
            .body(location)
            .and_then(|body| body.instance(instance))
            .map(|instance| instance.definition)
            .ok_or(ModelError::UnknownInstance(instance))?;
        if self.board_params(definition).is_none() {
            return Err(ModelError::NotBoard(definition));
        }
        self.board_size(params)?;
        let mut local = ModelEdit::new();
        let outcome = (|| -> Result<(), ModelError> {
            let new_definition = self.board_definition_skipping(params, &mut local, skip)?;
            if new_definition == definition {
                return Ok(());
            }
            let mut updated = self
                .body(location)
                .and_then(|body| body.instance(instance))
                .cloned()
                .ok_or(ModelError::UnknownInstance(instance))?;
            updated.definition = new_definition;
            self.set_instance(location, instance, updated, &mut local)?;

            if self.instances_of(definition).is_empty() {
                self.remove_board_definition(definition, &mut local)?;
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {
                log.records.extend(local.records);
                Ok(())
            }
            Err(error) => {
                let _ = self.apply_edit(&local.inverse());
                Err(error)
            }
        }
    }

    /// Whether a board or panel definition's body still has as many vertices, edges and faces
    /// as its values make, from stock with this `profile` (`None`: a box). Its vertices and
    /// faces, in id order, are then in `board_shape`'s order.
    pub(crate) fn board_shape_is_untouched(
        &self,
        definition: DefinitionId,
        profile: Option<&[DVec2]>,
    ) -> bool {
        let expected = match profile {
            Some(profile) => {
                let n = profile.len();
                (2 * n, 3 * n, n + 2)
            }
            None => (8, 12, 6),
        };
        self.body(BodyId::Definition(definition))
            .is_some_and(|body| {
                let geometry = body.geometry();
                (
                    geometry.vertex_count(),
                    geometry.edge_count(),
                    geometry.face_count(),
                ) == expected
            })
    }

    /// Move an untouched definition's vertices, in id order, to `corners` (`board_shape`'s for
    /// a shape of the same kind). Ids and face materials stay; nothing is appended when no
    /// vertex moves.
    pub(crate) fn move_board_corners(
        &mut self,
        definition: DefinitionId,
        corners: Vec<DVec3>,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let body = BodyId::Definition(definition);
        let moves: Vec<(VertexId, DVec3)> = self
            .body(body)
            .ok_or(ModelError::MissingBody(body))?
            .geometry()
            .vertices()
            .zip(corners)
            .filter(|((_, vertex), corner)| vertex.position != *corner)
            .map(|((id, _), corner)| (id, corner))
            .collect();
        if moves.is_empty() {
            return Ok(());
        }
        self.edit_geometry(body, log, |ctx, edit| -> Result<(), TopoError> {
            for (id, position) in moves {
                ctx.set_vertex_position(id, position, edit)?;
            }
            Ok(())
        })?
        .map_err(ModelError::Topo)
    }

    /// Delete a board or panel definition's geometry and face materials, keeping its body,
    /// instances and guides.
    pub(crate) fn delete_board_geometry(
        &mut self,
        definition: DefinitionId,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let old_body = BodyId::Definition(definition);
        let (curves, faces, edges, vertices, materials) = {
            let Some(body) = self.body(old_body) else {
                return Ok(());
            };
            let geometry = body.geometry();
            (
                geometry.curves().map(|(id, _)| id).collect::<Vec<_>>(),
                geometry.faces().map(|(id, _)| id).collect::<Vec<_>>(),
                geometry.edges().map(|(id, _)| id).collect::<Vec<_>>(),
                geometry.vertices().map(|(id, _)| id).collect::<Vec<_>>(),
                body.face_material_entries().collect::<Vec<_>>(),
            )
        };
        self.edit_geometry(old_body, log, |ctx, edit| -> Result<(), TopoError> {
            for curve in curves {
                ctx.delete_curve(curve, edit)?;
            }
            for face in faces {
                ctx.delete_face(face, edit)?;
            }
            for edge in edges {
                ctx.delete_edge(edge, edit)?;
            }
            for vertex in vertices {
                ctx.delete_vertex(vertex, edit)?;
            }
            Ok(())
        })?
        .map_err(ModelError::Topo)?;
        for (face, _) in materials {
            self.set_face_materials(old_body, face, FaceMaterials::default(), log)?;
        }
        Ok(())
    }

    /// Remove the definition and its body's geometry when nothing is placed in it; returns
    /// whether it was removed. A body that holds instances or guides is left alone.
    pub(crate) fn remove_board_definition(
        &mut self,
        definition: DefinitionId,
        log: &mut ModelEdit,
    ) -> Result<bool, ModelError> {
        let old_body = BodyId::Definition(definition);
        let removable = self
            .body(old_body)
            .is_some_and(|body| body.instances().next().is_none() && body.guides().is_empty());
        if !removable {
            return Ok(false);
        }
        self.delete_board_geometry(definition, log)?;
        self.remove_definition(definition, log)?;
        Ok(true)
    }

    /// Drop the definition's values, keeping its geometry and its "made from" stock item.
    /// Returns whether it had values; nothing is appended when it had none. Errors:
    /// `MissingDefinition`.
    pub fn turn_freeform(
        &mut self,
        definition: DefinitionId,
        log: &mut ModelEdit,
    ) -> Result<bool, ModelError> {
        if self.definition(definition).is_none() {
            return Err(ModelError::MissingDefinition(definition));
        }
        let Some(from) = self.board_params(definition).cloned() else {
            return Ok(false);
        };
        let record = ModelRecord::Stock(StockRecord::SetBoard {
            definition,
            from: Some(from),
            to: None,
        });
        self.apply(&record)?;
        log.records.push(record);
        Ok(true)
    }

    /// Apply a `StockRecord::SetBoard` (called by `apply_stock_record`). On error, nothing
    /// changes.
    pub(crate) fn apply_board_record(
        &mut self,
        definition: DefinitionId,
        from: Option<&PartParams>,
        to: Option<&PartParams>,
    ) -> Result<(), ModelError> {
        if self.definition(definition).is_none() {
            return Err(ModelError::MissingDefinition(definition));
        }
        if let Some(params) = to {
            self.board_size(params)?;
            if self.made_from(definition) != Some(params.stock()) {
                return Err(ModelError::BadBoard);
            }
        }
        if self.stock_store().boards().get(&definition) != from {
            return Err(ModelError::Mismatch);
        }
        match to {
            Some(params) => {
                self.stock_store_mut()
                    .boards_mut()
                    .insert(definition, params.clone());
            }
            None => {
                self.stock_store_mut().boards_mut().remove(&definition);
            }
        }
        Ok(())
    }
}
