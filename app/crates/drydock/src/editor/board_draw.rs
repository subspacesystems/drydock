// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use crate::{board_tool, panel_tool};
use drydock_kernel::board::{BoardParams, PanelParams, PartParams};
use drydock_kernel::stock_items::StockId;

impl Editor {
    /// Board: the stock item the next board is made from (`board_tool::effective_stock` of the
    /// one picked), `None` when the model has no board stock.
    pub fn board_stock(&self, model: &Model) -> Option<StockId> {
        board_tool::effective_stock(self.board.stock, model)
    }

    /// Board: pick the stock item (the options' combo box does this); it stays picked for the
    /// next boards, and a model without it falls back as in `board_stock`.
    pub fn set_board_stock(&mut self, stock: Option<StockId>) {
        self.board.stock = stock;
    }

    /// Board: Flat or On edge, for the next boards.
    pub fn board_orientation(&self) -> board_tool::BoardOrientation {
        self.board.orientation
    }

    /// Board: pick Flat or On edge (the options window does this); it stays for the next boards.
    pub fn set_board_orientation(&mut self, orientation: board_tool::BoardOrientation) {
        self.board.orientation = orientation;
    }

    /// Board: the start point once clicked, in world coordinates.
    pub fn board_start(&self) -> Option<DVec3> {
        self.board.start.map(|(start, _)| self.to_world(start))
    }

    /// Board: the status-bar hint: `board_tool::NO_STOCK_TEXT` while the model has no board
    /// stock, else `HINT_START` or `HINT_END`; `None` when the tool isn't Board.
    pub fn board_hint(&self, model: &Model) -> Option<&'static str> {
        if self.tool != Tool::Board {
            return None;
        }
        if board_tool::effective_stock(self.board.stock, model).is_none() {
            return Some(board_tool::NO_STOCK_TEXT);
        }
        Some(if self.board.start.is_some() {
            board_tool::HINT_END
        } else {
            board_tool::HINT_START
        })
    }

    /// Panel: the sheet stock item the next panel is made from (`panel_tool::effective_stock`
    /// of the one picked), `None` when the model has no sheet stock.
    pub fn panel_stock(&self, model: &Model) -> Option<StockId> {
        panel_tool::effective_stock(self.panel.stock, model)
    }

    /// Panel: pick the sheet stock item (the options' combo box does this); it stays picked for
    /// the next panels, and a model without it falls back as in `panel_stock`.
    pub fn set_panel_stock(&mut self, stock: Option<StockId>) {
        self.panel.stock = stock;
    }

    /// Panel: the first corner once clicked, in world coordinates.
    pub fn panel_start(&self) -> Option<DVec3> {
        self.panel.start.map(|start| self.to_world(start))
    }

    /// Panel: the status-bar hint: `panel_tool::NO_STOCK_TEXT` while the model has no sheet
    /// stock, else `HINT_START` or `HINT_END`; `None` when the tool isn't Panel.
    pub fn panel_hint(&self, model: &Model) -> Option<&'static str> {
        if self.tool != Tool::Panel {
            return None;
        }
        if panel_tool::effective_stock(self.panel.stock, model).is_none() {
            return Some(panel_tool::NO_STOCK_TEXT);
        }
        Some(if self.panel.start.is_some() {
            panel_tool::HINT_END
        } else {
            panel_tool::HINT_START
        })
    }

    /// Add one board from `start` to `end`, made from `stock`, as one undo step; `false` and
    /// no change when the line has no length or the model refuses the board.
    fn add_board_between(
        &mut self,
        model: &mut Model,
        stock: StockId,
        start: DVec3,
        end: DVec3,
        normal: Option<DVec3>,
    ) -> bool {
        let Some(transform) =
            board_tool::board_transform_oriented(start, end, normal, self.board.orientation)
        else {
            return false;
        };
        let params = PartParams::Board(BoardParams::new(stock, (end - start).length()));
        let body = self.body(model);
        let mut edit = ModelEdit::new();
        match model.add_board(body, &params, transform, &mut edit) {
            Ok(instance) => {
                self.undo.push(board_tool::LABEL, edit);
                self.selection = vec![Entity::Instance(instance)];
                self.board.reset();
                self.arrow_lock = None;
                self.shift_lock = None;
                self.clear_point_lock();
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't add that board".to_string());
                false
            }
        }
    }

    /// Panel: a click (`docs/specs/m14-panel-tool.md`, "Clicks"). True when the model changed.
    pub(super) fn click_panel(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> bool {
        let Some(stock) = panel_tool::effective_stock(self.panel.stock, model) else {
            self.message = Some(panel_tool::NO_STOCK_TEXT.to_string());
            return false;
        };
        let (origin, dir) = self.body_ray(view, cursor);
        let Some(inf) = self.infer_shape_at(model, view, cursor) else {
            return false;
        };
        self.hint = Some(inf);
        if self.panel.start.is_none() {
            if self.shape_idle() {
                self.pick_shape_plane(model, origin, dir);
            }
            self.panel.start = Some(self.shape_input_point(inf, origin, dir));
            self.panel.cursor = None;
            self.message = None;
            return false;
        }
        let start = self.panel.start.expect("checked above");
        let point = self.shape_input_point(inf, origin, dir);
        self.add_panel_between(model, stock, start, point)
    }

    /// Add one panel on the rectangle from `start` to `b`, made from `stock`, as one undo step.
    /// `false` and no change when the rectangle has no area or the model refuses the panel.
    fn add_panel_between(
        &mut self,
        model: &mut Model,
        stock: StockId,
        start: DVec3,
        b: DVec3,
    ) -> bool {
        let Some(placement) = panel_tool::panel_placement(start, b, self.panel.plane) else {
            return false;
        };
        let params = PartParams::Panel(PanelParams::new(stock, placement.length, placement.width));
        let body = self.body(model);
        let mut edit = ModelEdit::new();
        match model.add_board(body, &params, placement.transform, &mut edit) {
            Ok(instance) => {
                self.undo.push(panel_tool::LABEL, edit);
                self.selection = vec![Entity::Instance(instance)];
                self.panel.start = None;
                self.panel.cursor = None;
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some(panel_tool::TOO_BIG_TEXT.to_string());
                false
            }
        }
    }

    /// Board: a click (`docs/specs/m14-board-tool.md`, "Clicks"). True when the model changed.
    pub(super) fn click_board(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> bool {
        let Some(stock) = board_tool::effective_stock(self.board.stock, model) else {
            self.message = Some(board_tool::NO_STOCK_TEXT.to_string());
            return false;
        };
        let inf = match self.infer_at(model, view, cursor) {
            Some(inf) => inf,
            None if self.board.start.is_none() => {
                let (origin, dir) = self.body_ray(view, cursor);
                let point = origin + dir * (-origin.dot(dir));
                Inference {
                    point,
                    snap: Snap::Along,
                    axis: None,
                    relation: None,
                    from_point: None,
                }
            }
            None => return false,
        };
        self.hint = Some(inf);
        match self.board.start {
            None => {
                let (_, dir) = self.body_ray(view, cursor);
                let normal = self.face_under(model, view, cursor).map(|(_, _, normal)| {
                    if normal.dot(dir) > 0.0 {
                        -normal
                    } else {
                        normal
                    }
                });
                self.board.start = Some((inf.point, normal));
                self.board.toward = None;
                self.board.size = None;
                self.message = None;
                false
            }
            Some((start, normal)) => self.add_board_between(model, stock, start, inf.point, normal),
        }
    }

    pub(super) fn enter_board(&mut self, text: String, model: &mut Model) -> bool {
        let Some(stock) = board_tool::effective_stock(self.board.stock, model) else {
            self.message = Some(board_tool::NO_STOCK_TEXT.to_string());
            return false;
        };
        let Some((start, normal)) = self.board.start else {
            self.message = Some(board_tool::HINT_START.to_string());
            return false;
        };
        let Some(toward) = self.board.toward else {
            self.message = Some("Move the pointer first".to_string());
            return false;
        };
        let length = match units::parse_length(&text, model.length_format().input_unit()) {
            Ok(length) if length > 0.0 => length,
            _ => {
                self.message = Some("Not a length".to_string());
                return false;
            }
        };
        let direction = toward - start;
        if direction.length() <= TOL {
            self.message = Some("Move the pointer first".to_string());
            return false;
        }
        let end = start + direction.normalize() * length;
        self.add_board_between(model, stock, start, end, normal)
    }

    pub(super) fn enter_panel(&mut self, text: String, model: &mut Model) -> bool {
        let Some(stock) = panel_tool::effective_stock(self.panel.stock, model) else {
            self.message = Some(panel_tool::NO_STOCK_TEXT.to_string());
            return false;
        };
        let Some(start) = self.panel.start else {
            self.message = Some(panel_tool::HINT_START.to_string());
            return false;
        };
        let values = match units::parse_lengths(&text, model.length_format().input_unit()) {
            Ok(values) => values,
            Err(_) => {
                self.message = Some("Not a length".to_string());
                return false;
            }
        };
        if values.is_empty()
            || values.len() > 2
            || values
                .iter()
                .any(|value| !value.is_finite() || *value <= 0.0)
        {
            self.message = Some("Not a length".to_string());
            return false;
        }
        let plane = self.panel.plane;
        let (cu, cv) = match self.panel.cursor {
            Some(cursor) => {
                let d = cursor - start;
                (d.dot(plane.u), d.dot(plane.v))
            }
            None => (0.0, 0.0),
        };
        let su = if cu < 0.0 { -1.0 } else { 1.0 };
        let sv = if cv < 0.0 { -1.0 } else { 1.0 };
        let (w, h) = match values.as_slice() {
            [w] => {
                if cv.abs() <= TOL {
                    self.message = Some("Move the pointer first".to_string());
                    return false;
                }
                (*w, cv.abs())
            }
            [w, h] => (*w, *h),
            _ => unreachable!("length checked above"),
        };
        let b = start + plane.u * (w * su) + plane.v * (h * sv);
        self.add_panel_between(model, stock, start, b)
    }
}
