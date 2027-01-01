// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The board and panel rows of Entity Info: the form's text, turning it into values, and the
//! rows themselves (`docs/specs/m14-board-entity-info.md`). `entity_info_panel` calls
//! `board_rows` for one selected instance whose definition has values.

use drydock_kernel::board::{
    BoardParams, EndCut, MAX_END_ANGLE, PanelParams, PartParams, params_match,
};
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::{BodyId, DefinitionId, InstanceId, Model};
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::{StockId, StockKind};
use drydock_kernel::units;
use eframe::egui;
use glam::DVec3;

use crate::entity_info::InfoAction;
use crate::helpers::{field_escape, name_field};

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
    let [Entity::Instance(instance)] = selection else {
        return None;
    };
    let definition = model.body(body)?.instance(*instance)?.definition;
    let params = model.board_params(definition)?.clone();
    Some(BoardInfo {
        instance: *instance,
        definition,
        params,
    })
}

/// The text of the board and panel fields, kept between frames in `EntityInfoPanel::board`.
/// Lengths are in the model's input unit as `units::format_with` writes them; angles are plain
/// numbers of degrees. Tests set these strings, as they do the name fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardForm {
    /// The instance and the values the fields were last filled from; the fields are filled
    /// again when the selection or the values differ from this.
    pub shown: Option<(InstanceId, PartParams)>,
    /// Axes (x, y, z) whose real size (`Model::part_size`) differs from the stored values
    /// (`Model::board_size`) by more than `geom::LINEAR_TOL` when the fields were loaded.
    pub stretched: [bool; 3],
    /// The text `load` put in each axis's field: Length, Rip width (or panel Width), Planed
    /// thickness.
    pub loaded: [String; 3],
    /// The real size when the fields were last loaded, so a scale alone fills them again.
    pub shown_size: Option<DVec3>,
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
    /// Set after a field commits, so the frame egui keeps reporting the old focus as lost
    /// doesn't commit the same values again; cleared when a field gains focus.
    pub committed: bool,
}

impl BoardForm {
    /// Fill every field from `info.params` (lengths with `units::format_with` in
    /// `model.length_format()`, a board's `rip` and `planed` blank when `None`, angles as
    /// `{}` of the f64 with an exact 0 written `0`), set `stock`, clear `error`, and record
    /// `shown`.
    pub fn load(&mut self, model: &Model, info: &BoardInfo) {
        let format = model.length_format();
        self.stock = Some(info.params.stock());
        let stored = model.board_size(&info.params).ok();
        let real = model.part_size(info.instance).ok();
        let mut stretched = [false; 3];
        if let (Some(stored), Some(real)) = (stored, real) {
            for (axis, stretched) in stretched.iter_mut().enumerate() {
                *stretched = (real[axis] - stored[axis]).abs() > LINEAR_TOL;
            }
        }
        self.stretched = stretched;
        self.shown_size = real;
        let profiled = model
            .stock_item(info.params.stock())
            .is_some_and(|item| item.profile.is_some());
        match &info.params {
            PartParams::Board(board) => {
                self.length = if stretched[0]
                    && let Some(real) = real
                {
                    units::format_with(real.x, format)
                } else {
                    units::format_with(board.length, format)
                };
                self.rip = if profiled {
                    String::new()
                } else if stretched[1]
                    && let Some(real) = real
                {
                    units::format_with(real.y, format)
                } else {
                    board
                        .rip
                        .map(|v| units::format_with(v, format))
                        .unwrap_or_default()
                };
                self.planed = if profiled {
                    String::new()
                } else if stretched[2]
                    && let Some(real) = real
                {
                    units::format_with(real.z, format)
                } else {
                    board
                        .planed
                        .map(|v| units::format_with(v, format))
                        .unwrap_or_default()
                };
                self.loaded = [self.length.clone(), self.rip.clone(), self.planed.clone()];
                self.width.clear();
                self.miter = [
                    angle_text(board.ends[0].miter),
                    angle_text(board.ends[1].miter),
                ];
                self.bevel = [
                    angle_text(board.ends[0].bevel),
                    angle_text(board.ends[1].bevel),
                ];
            }
            PartParams::Panel(panel) => {
                self.length = if stretched[0]
                    && let Some(real) = real
                {
                    units::format_with(real.x, format)
                } else {
                    units::format_with(panel.length, format)
                };
                self.width = if stretched[1]
                    && let Some(real) = real
                {
                    units::format_with(real.y, format)
                } else {
                    units::format_with(panel.width, format)
                };
                self.loaded = [self.length.clone(), self.width.clone(), String::new()];
                self.rip.clear();
                self.planed.clear();
                self.miter = Default::default();
                self.bevel = Default::default();
            }
        }
        self.error = None;
        self.committed = false;
        self.shown = Some((info.instance, info.params.clone()));
    }
}

/// A stored angle as the form's text: an exact 0 is `0`, else the plain number.
fn angle_text(angle: f64) -> String {
    if angle == 0.0 {
        "0".to_string()
    } else {
        format!("{angle}")
    }
}

fn parse_field_length(text: &str, unit: units::Unit, field: &str) -> Result<f64, String> {
    units::parse_length(text, unit).map_err(|_| format!("{field} isn't a valid number."))
}

fn parse_optional_length(
    text: &str,
    unit: units::Unit,
    field: &str,
) -> Result<Option<f64>, String> {
    if text.trim().is_empty() {
        Ok(None)
    } else {
        parse_field_length(text, unit, field).map(Some)
    }
}

fn parse_angle(text: &str, field: &str) -> Result<f64, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(0.0);
    }
    let number = text.strip_suffix('°').unwrap_or(text).trim();
    match number.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(value),
        _ => Err(format!("{field} isn't a valid number.")),
    }
}

/// The values the form describes, built on `original` (so a board stays a board and a panel a
/// panel; `form.stock` replaces its stock). Lengths are read with `units::parse_length` in
/// `model.length_format().input_unit()`; an angle is a number with an optional trailing `°`.
/// A rip or planed value within `geom::LINEAR_TOL` of the stock's own width or thickness is
/// stored as `None`. When the chosen stock item has a profile, the text of Rip width and
/// Planed thickness is ignored and both values are `None`.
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
    board_form_values(model, original, form).map(|(params, _)| params)
}

fn board_form_values(
    model: &Model,
    original: &PartParams,
    form: &BoardForm,
) -> Result<(PartParams, [bool; 3]), String> {
    let unit = model.length_format().input_unit();
    let mut real = [false; 3];
    match original {
        PartParams::Board(original_board) => {
            let length_unchanged = form.stretched[0] && form.length == form.loaded[0];
            let length = if length_unchanged {
                original_board.length
            } else {
                let length = parse_field_length(&form.length, unit, "Length")?;
                if length <= 0.0 {
                    return Err("Length must be more than zero.".to_string());
                }
                if form.stretched[0] {
                    real[0] = true;
                }
                length
            };
            let stock = form.stock;
            let item = stock.and_then(|id| model.stock_item(id));
            let profiled = item.is_some_and(|item| item.profile.is_some());
            let (rip, planed, rip_unchanged, planed_unchanged) = if profiled {
                (None, None, false, false)
            } else {
                let rip_unchanged = form.stretched[1] && form.rip == form.loaded[1];
                let rip = if rip_unchanged {
                    original_board.rip
                } else {
                    let rip = parse_optional_length(&form.rip, unit, "Rip width")?;
                    if let Some(value) = rip
                        && value <= 0.0
                    {
                        return Err("Rip width must be more than zero.".to_string());
                    }
                    if form.stretched[1] {
                        real[1] = true;
                    }
                    rip
                };
                let planed_unchanged = form.stretched[2] && form.planed == form.loaded[2];
                let planed = if planed_unchanged {
                    original_board.planed
                } else {
                    let planed = parse_optional_length(&form.planed, unit, "Planed thickness")?;
                    if let Some(value) = planed
                        && value <= 0.0
                    {
                        return Err("Planed thickness must be more than zero.".to_string());
                    }
                    if form.stretched[2] {
                        real[2] = true;
                    }
                    planed
                };
                (rip, planed, rip_unchanged, planed_unchanged)
            };
            let stock_ok = matches!(
                (stock, item),
                (Some(_), Some(item)) if matches!(item.kind, StockKind::Board { .. })
            );
            if stock_ok && !profiled {
                let item = model
                    .stock_item(stock.expect("stock checked"))
                    .expect("stock checked");
                let StockKind::Board { width, .. } = &item.kind else {
                    unreachable!("stock checked")
                };
                if let Some(value) = rip
                    && !rip_unchanged
                    && value > *width + LINEAR_TOL
                {
                    return Err("Rip width is more than the stock's width.".to_string());
                }
                if let Some(value) = planed
                    && !planed_unchanged
                    && value > item.thickness + LINEAR_TOL
                {
                    return Err("Planed thickness is more than the stock's thickness.".to_string());
                }
            }
            let start_miter = parse_angle(&form.miter[0], "Start miter")?;
            let start_bevel = parse_angle(&form.bevel[0], "Start bevel")?;
            let end_miter = parse_angle(&form.miter[1], "End miter")?;
            let end_bevel = parse_angle(&form.bevel[1], "End bevel")?;
            for (field, angle) in [
                ("Start miter", start_miter),
                ("Start bevel", start_bevel),
                ("End miter", end_miter),
                ("End bevel", end_bevel),
            ] {
                if angle.abs() > MAX_END_ANGLE {
                    return Err(format!("{field} can't be more than 80 degrees."));
                }
            }
            let Some(stock) = stock.filter(|_| stock_ok) else {
                return Err("Stock isn't a board item.".to_string());
            };
            let item = model.stock_item(stock).expect("stock checked");
            let StockKind::Board { width, .. } = &item.kind else {
                unreachable!("stock checked")
            };
            let (rip, planed) = if profiled {
                (None, None)
            } else {
                (
                    rip.filter(|value| (*value - *width).abs() > LINEAR_TOL),
                    planed.filter(|value| (*value - item.thickness).abs() > LINEAR_TOL),
                )
            };
            let mut board = BoardParams::new(stock, length);
            board.rip = rip;
            board.planed = planed;
            board.ends = [
                EndCut::new(start_miter, start_bevel),
                EndCut::new(end_miter, end_bevel),
            ];
            let params = PartParams::Board(board);
            model
                .board_size(&params)
                .map_err(|_| "Those values can't make a board.".to_string())?;
            Ok((params, real))
        }
        PartParams::Panel(original_panel) => {
            let length_unchanged = form.stretched[0] && form.length == form.loaded[0];
            let length = if length_unchanged {
                original_panel.length
            } else {
                let length = parse_field_length(&form.length, unit, "Length")?;
                if length <= 0.0 {
                    return Err("Length must be more than zero.".to_string());
                }
                if form.stretched[0] {
                    real[0] = true;
                }
                length
            };
            let width_unchanged = form.stretched[1] && form.width == form.loaded[1];
            let width = if width_unchanged {
                original_panel.width
            } else {
                let width = parse_field_length(&form.width, unit, "Width")?;
                if width <= 0.0 {
                    return Err("Width must be more than zero.".to_string());
                }
                if form.stretched[1] {
                    real[1] = true;
                }
                width
            };
            let stock = form.stock;
            let item = stock.and_then(|id| model.stock_item(id));
            let stock_ok = matches!(
                (stock, item),
                (Some(_), Some(item)) if matches!(item.kind, StockKind::Sheet { .. })
            );
            if stock_ok {
                let item = model
                    .stock_item(stock.expect("stock checked"))
                    .expect("stock checked");
                let StockKind::Sheet {
                    length: sheet_length,
                    width: sheet_width,
                    ..
                } = &item.kind
                else {
                    unreachable!("stock checked")
                };
                if !length_unchanged && length > *sheet_length + LINEAR_TOL {
                    return Err("Length is more than the sheet's length.".to_string());
                }
                if !width_unchanged && width > *sheet_width + LINEAR_TOL {
                    return Err("Width is more than the sheet's width.".to_string());
                }
            }
            let Some(stock) = stock.filter(|_| stock_ok) else {
                return Err("Stock isn't a sheet item.".to_string());
            };
            let params = PartParams::Panel(PanelParams::new(stock, length, width));
            model
                .board_size(&params)
                .map_err(|_| "Those values can't make a panel.".to_string())?;
            Ok((params, real))
        }
    }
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
    let current = (info.instance, info.params.clone());
    if form.shown.as_ref() != Some(&current)
        || form.shown_size != model.part_size(info.instance).ok()
    {
        form.load(model, info);
    }
    stock_row(ui, form, info, model, action);
    let profiled = form
        .stock
        .and_then(|id| model.stock_item(id))
        .is_some_and(|item| item.profile.is_some());
    match &info.params {
        PartParams::Board(_) => {
            let response = name_field(ui, "Length", &mut form.length);
            commit_text(ui, form, info, model, action, response);
            if profiled {
                let response = ui
                    .add_enabled_ui(false, |ui| name_field(ui, "Rip width", &mut form.rip))
                    .inner;
                commit_text(ui, form, info, model, action, response);
                let response = ui
                    .add_enabled_ui(false, |ui| {
                        name_field(ui, "Planed thickness", &mut form.planed)
                    })
                    .inner;
                commit_text(ui, form, info, model, action, response);
                ui.label("The profile sets the thickness and width.");
            } else {
                let response = name_field(ui, "Rip width", &mut form.rip);
                commit_text(ui, form, info, model, action, response);
                let response = name_field(ui, "Planed thickness", &mut form.planed);
                commit_text(ui, form, info, model, action, response);
            }
            let response = name_field(ui, "Start miter", &mut form.miter[0]);
            commit_text(ui, form, info, model, action, response);
            let response = name_field(ui, "Start bevel", &mut form.bevel[0]);
            commit_text(ui, form, info, model, action, response);
            let response = name_field(ui, "End miter", &mut form.miter[1]);
            commit_text(ui, form, info, model, action, response);
            let response = name_field(ui, "End bevel", &mut form.bevel[1]);
            commit_text(ui, form, info, model, action, response);
        }
        PartParams::Panel(_) => {
            let response = name_field(ui, "Length", &mut form.length);
            commit_text(ui, form, info, model, action, response);
            let response = name_field(ui, "Width", &mut form.width);
            commit_text(ui, form, info, model, action, response);
        }
    }
    if let Some(error) = &form.error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
}

fn commit_text(
    ui: &egui::Ui,
    form: &mut BoardForm,
    info: &BoardInfo,
    model: &Model,
    action: &mut Option<InfoAction>,
    response: egui::Response,
) {
    if response.gained_focus() {
        form.committed = false;
    }
    if field_escape(ui, &response) {
        form.load(model, info);
        form.committed = true;
    } else if response.lost_focus() && !form.committed {
        form.committed = true;
        commit_values(form, info, model, action);
    }
}

fn commit_values(
    form: &mut BoardForm,
    info: &BoardInfo,
    model: &Model,
    action: &mut Option<InfoAction>,
) {
    match board_form_values(model, &info.params, form) {
        Ok((params, real)) => {
            form.error = None;
            if action.is_none() {
                if real.iter().any(|&axis| axis) {
                    *action = Some(InfoAction::SetBoardReal(info.instance, params, real));
                } else if !params_match(&params, &info.params) {
                    *action = Some(InfoAction::SetBoard(info.instance, params));
                }
            }
        }
        Err(text) => form.error = Some(text),
    }
}

fn stock_row(
    ui: &mut egui::Ui,
    form: &mut BoardForm,
    info: &BoardInfo,
    model: &Model,
    action: &mut Option<InfoAction>,
) {
    let text = crate::entity_info::made_from_label(model, form.stock);
    ui.horizontal(|ui| {
        ui.label("Stock");
        let width = ui.available_width().max(60.0);
        let enabled = ui.is_enabled();
        let current = form.stock;
        let combo = egui::ComboBox::from_id_salt("entity_info_board_stock")
            .width(width)
            .truncate()
            .selected_text(text.clone())
            .show_ui(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let items = match &info.params {
                    PartParams::Board(_) => crate::board_tool::board_stock_items(model),
                    PartParams::Panel(_) => crate::panel_tool::panel_stock_items(model),
                };
                for (id, name) in items {
                    let is_current = current == Some(id);
                    if ui.selectable_label(is_current, &name).clicked()
                        && !is_current
                        && action.is_none()
                    {
                        form.stock = Some(id);
                        commit_values(form, info, model, action);
                    }
                }
            });
        combo.response.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, "Stock");
            info.current_text_value = Some(text.clone());
            info
        });
    });
}
