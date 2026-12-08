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
//! from another component or from the parent (ADR 005, boards and panels).
//!
//! Axes of a board or panel definition: the box runs from the origin to
//! `(length, width, thickness)`: length along +x, width along +y, thickness along +z. End 0
//! is the face at x = 0, end 1 the face at x = length.

use glam::{DMat4, DVec3};

use crate::model::{BodyId, DefinitionId, InstanceId, Model, ModelEdit, ModelError};
use crate::stock_items::StockId;

/// A board's values. Build with `BoardParams::new` and set the optional fields; later tasks
/// add fields (end cuts), so outside this crate a struct literal isn't possible.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct BoardParams {
    /// A board stock item (`StockKind::Board`).
    pub stock: StockId,
    /// Along x, meters; finite and > 0. May be longer than every length the item lists.
    pub length: f64,
    /// Along y, meters: the width ripped to; `None` is the stock's full width. When set,
    /// finite, > 0 and at most the stock's width (+ `geom::LINEAR_TOL`).
    pub rip: Option<f64>,
    /// Along z, meters: the thickness planed to; `None` is the stock's full thickness. When
    /// set, finite, > 0 and at most the stock's thickness (+ `geom::LINEAR_TOL`).
    pub planed: Option<f64>,
}

impl BoardParams {
    /// A board of `stock` cut to `length`, full width and thickness.
    pub fn new(stock: StockId, length: f64) -> BoardParams {
        BoardParams {
            stock,
            length,
            rip: None,
            planed: None,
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

/// Whether two sets of values describe the same board or panel: the same variant and stock
/// item, every length within `geom::LINEAR_TOL`, and an optional value set on both or on
/// neither.
pub fn params_match(a: &PartParams, b: &PartParams) -> bool {
    let _ = (a, b);
    unimplemented!("m14-board-kernel")
}

impl Model {
    /// The values of a board or panel definition; `None` for any other definition or an
    /// unknown id.
    pub fn board_params(&self, definition: DefinitionId) -> Option<&PartParams> {
        let _ = definition;
        unimplemented!("m14-board-kernel")
    }

    /// Whether the definition is a board or panel (has values). Tools that change a
    /// definition's geometry ask this first and turn it freeform (`turn_freeform`).
    pub fn is_parametric(&self, definition: DefinitionId) -> bool {
        self.board_params(definition).is_some()
    }

    /// Every board or panel definition with its values, ascending definition id.
    pub fn board_definitions(&self) -> impl Iterator<Item = (DefinitionId, &PartParams)> + '_ {
        unimplemented!("m14-board-kernel");
        #[allow(unreachable_code)]
        std::iter::empty()
    }

    /// The box the values make: (length, width, thickness) in meters, along x, y and z. A
    /// board's width and thickness are its rip and planed values, or the stock's width and
    /// thickness when unset; a panel's thickness is the sheet's. Errors: `MissingStock`; then
    /// `BadBoard` when the stock item is the wrong kind or a value breaks its rule.
    pub fn board_size(&self, params: &PartParams) -> Result<DVec3, ModelError> {
        let _ = params;
        unimplemented!("m14-board-kernel")
    }

    /// The lowest-id board or panel definition whose values match `params` (`params_match`).
    pub fn find_board_definition(&self, params: &PartParams) -> Option<DefinitionId> {
        let _ = params;
        unimplemented!("m14-board-kernel")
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
        let _ = (params, log);
        unimplemented!("m14-board-kernel")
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
        let _ = (body, params, transform, log);
        unimplemented!("m14-board-kernel")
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
        let _ = (instance, params, log);
        unimplemented!("m14-board-kernel")
    }

    /// Drop the definition's values, keeping its geometry and its "made from" stock item.
    /// Returns whether it had values; nothing is appended when it had none. Errors:
    /// `MissingDefinition`.
    pub fn turn_freeform(
        &mut self,
        definition: DefinitionId,
        log: &mut ModelEdit,
    ) -> Result<bool, ModelError> {
        let _ = (definition, log);
        unimplemented!("m14-board-kernel")
    }

    /// Apply a `StockRecord::SetBoard` (called by `apply_stock_record`). On error, nothing
    /// changes.
    pub(crate) fn apply_board_record(
        &mut self,
        definition: DefinitionId,
        from: Option<&PartParams>,
        to: Option<&PartParams>,
    ) -> Result<(), ModelError> {
        let _ = (definition, from, to);
        unimplemented!("m14-board-kernel")
    }
}
