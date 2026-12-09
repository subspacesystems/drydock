// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The board and panel rows of Entity Info: the form's text, turning it into values, and the
//! rows themselves (`docs/specs/m14-board-entity-info.md`). `entity_info_panel` calls
//! `board_rows` for one selected instance whose definition has values.

use drydock_kernel::board::PartParams;
use drydock_kernel::model::{BodyId, DefinitionId, InstanceId, Model};
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::StockId;
use eframe::egui;

use crate::entity_info::InfoAction;

/// The one selected board or panel: its instance, its definition and its values.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardInfo {
    pub instance: InstanceId,
    pub definition: DefinitionId,
    pub params: PartParams,
}

/// `Some` when `selection` is exactly one `Entity::Instance` of `body` whose definition has
/// values (`Model::board_params`); `None` for anything else, including a freeform board.
pub fn board_info(model: &Model, body: BodyId, selection: &[Entity]) -> Option<BoardInfo> {
    let _ = (model, body, selection);
    unimplemented!("m14-board-entity-info")
}

/// The text of the board and panel fields, kept between frames in `EntityInfoPanel::board`.
/// Lengths are in the model's input unit as `units::format_with` writes them; angles are plain
/// numbers of degrees. Tests set these strings, as they do the name fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardForm {
    /// The instance and the values the fields were last filled from; the fields are filled
    /// again when the selection or the values differ from this.
    pub shown: Option<(InstanceId, PartParams)>,
    /// The Stock dropdown's choice.
    pub stock: Option<StockId>,
    /// "Length" (a board's and a panel's).
    pub length: String,
    /// "Rip width" (a board's); blank is the stock's full width.
    pub rip: String,
    /// "Planed thickness" (a board's); blank is the stock's full thickness.
    pub planed: String,
    /// "Width" (a panel's).
    pub width: String,
    /// "Start miter" and "End miter", in degrees; blank counts as 0.
    pub miter: [String; 2],
    /// "Start bevel" and "End bevel", in degrees; blank counts as 0.
    pub bevel: [String; 2],
    /// Why the last edit was refused, shown under the fields; cleared by the next edit that
    /// is accepted, by Escape, and when the fields are filled again.
    pub error: Option<String>,
}

impl BoardForm {
    /// Fill every field from `info.params` (lengths with `units::format_with` in
    /// `model.length_format()`, a board's `rip` and `planed` blank when `None`, angles as
    /// `{}` of the f64 with an exact 0 written `0`), set `stock`, clear `error`, and record
    /// `shown`.
    pub fn load(&mut self, model: &Model, info: &BoardInfo) {
        let _ = (model, info);
        unimplemented!("m14-board-entity-info")
    }
}

/// The values the form describes, built on `original` (so a board stays a board and a panel a
/// panel; `form.stock` replaces its stock). Lengths are read with `units::parse_length` in
/// `model.length_format().input_unit()`; an angle is a number with an optional trailing `°`.
/// A rip or planed value within `geom::LINEAR_TOL` of the stock's own width or thickness is
/// stored as `None`.
///
/// Errors are the text to show, each naming its field (`Length`, `Rip width`,
/// `Planed thickness`, `Width`, `Start miter`, `Start bevel`, `End miter`, `End bevel`,
/// `Stock`), checked in the field order of the form; the first that applies is returned:
/// - a field that isn't a number: "<Field> isn't a valid number." (a blank length or panel
///   width too; a blank rip, planed or angle is fine);
/// - "<Field> must be more than zero." for a length, rip, planed or panel width of 0 or less;
/// - "Rip width is more than the stock's width.", "Planed thickness is more than the stock's
///   thickness.", and for a panel "Length is more than the sheet's length." and "Width is
///   more than the sheet's width." (each with `geom::LINEAR_TOL` of slack);
/// - an angle past `MAX_END_ANGLE` either way: "<Field> can't be more than 80 degrees.";
/// - "Stock isn't a <board|sheet> item." when `form.stock` is missing from the model or the
///   wrong kind for `original`;
/// - anything else `Model::board_size` refuses (end cuts that meet): "Those values can't make
///   a board." ("a panel" for a panel).
pub fn board_form_params(
    model: &Model,
    original: &PartParams,
    form: &BoardForm,
) -> Result<PartParams, String> {
    let _ = (model, original, form);
    unimplemented!("m14-board-entity-info")
}

/// Draw the rows for `info` below the Made from row: a Stock dropdown (labelled "Stock"; board
/// items for a board, sheet items for a panel; the item's name as its text), then text fields
/// labelled as `BoardForm` says (a board: Length, Rip width, Planed thickness, Start miter,
/// Start bevel, End miter, End bevel; a panel: Length, Width), then `form.error` as a red
/// label when set. The form is filled again first when `form.shown` isn't
/// `(info.instance, info.params)`.
///
/// A field commits like the name fields do: when it loses focus (Enter or leaving it) and not
/// on Escape, which restores every field from `info`. A commit builds `board_form_params`;
/// `Err(text)` sets `form.error` and gives no action; `Ok(params)` clears `form.error` and,
/// unless `params_match(&params, &info.params)`, sets `action` to
/// `InfoAction::SetBoard(info.instance, params)`. Picking another Stock item sets
/// `form.stock` and commits the same way; picking the current one does nothing.
pub fn board_rows(
    ui: &mut egui::Ui,
    form: &mut BoardForm,
    info: &BoardInfo,
    model: &Model,
    action: &mut Option<InfoAction>,
) {
    let _ = (ui, form, info, model, action);
    unimplemented!("m14-board-entity-info")
}
