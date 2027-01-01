// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::model::InstanceId;

impl Editor {
    /// Add a stock item as one undo step "Add Stock"; returns its id, or `None` with a
    /// message when the model refuses it (`docs/specs/m14-stock-ui.md`).
    pub fn add_stock_item(
        &mut self,
        model: &mut Model,
        item: drydock_kernel::stock_items::StockItem,
    ) -> Option<drydock_kernel::stock_items::StockId> {
        let mut log = ModelEdit::new();
        match model.add_stock_item(item, &mut log) {
            Ok(id) => {
                self.undo.push("Add Stock", log);
                self.message = None;
                Some(id)
            }
            Err(_) => {
                self.message = Some("Can't add that stock item".to_string());
                None
            }
        }
    }

    /// Replace a stock item as one undo step "Edit Stock". True when something changed
    /// (nothing, and no step, when the item is the same); false with a message when refused.
    pub fn set_stock_item(
        &mut self,
        model: &mut Model,
        id: drydock_kernel::stock_items::StockId,
        item: drydock_kernel::stock_items::StockItem,
    ) -> bool {
        let mut log = ModelEdit::new();
        match model.set_stock_item(id, item, &mut log) {
            Ok(()) => {
                if log.is_empty() {
                    return false;
                }
                self.undo.push("Edit Stock", log);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't edit that stock item".to_string());
                false
            }
        }
    }

    /// Remove a stock item as one undo step "Remove Stock" (definitions made from it are
    /// cleared in the same step). True when removed.
    pub fn remove_stock_item(
        &mut self,
        model: &mut Model,
        id: drydock_kernel::stock_items::StockId,
    ) -> bool {
        let mut log = ModelEdit::new();
        match model.remove_stock_item(id, &mut log) {
            Ok(_) => {
                self.undo.push("Remove Stock", log);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't remove that stock item".to_string());
                false
            }
        }
    }

    /// Make the definition made from a stock item, or from nothing with `None`, as one undo
    /// step "Set Stock" ("Clear Stock" for `None`). True when something changed.
    pub fn set_made_from(
        &mut self,
        model: &mut Model,
        definition: DefinitionId,
        stock: Option<drydock_kernel::stock_items::StockId>,
    ) -> bool {
        let mut log = ModelEdit::new();
        match model.set_made_from(definition, stock, &mut log) {
            Ok(()) => {
                if log.is_empty() {
                    return false;
                }
                let label = if stock.is_some() {
                    "Set Stock"
                } else {
                    "Clear Stock"
                };
                self.undo.push(label, log);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't set the stock".to_string());
                false
            }
        }
    }

    /// Give one board or panel instance new values, as one undo step "Edit Board" ("Edit Panel"
    /// for a panel), through `Model::set_board_params` (it reuses the shared definition with
    /// those values or makes one). False and no step when the values are its own already;
    /// false with the message "Can't change that board" ("panel") and no change when the model
    /// refuses. Stays selected.
    pub fn set_board_params(
        &mut self,
        model: &mut Model,
        instance: InstanceId,
        params: &drydock_kernel::board::PartParams,
    ) -> bool {
        let mut log = ModelEdit::new();
        match model.set_board_params(instance, params, &mut log) {
            Ok(()) => {
                if log.is_empty() {
                    return false;
                }
                let label = match params {
                    PartParams::Board(_) => "Edit Board",
                    PartParams::Panel(_) => "Edit Panel",
                };
                self.undo.push(label, log);
                self.message = None;
                true
            }
            Err(_) => {
                let message = match params {
                    PartParams::Board(_) => "Can't change that board",
                    PartParams::Panel(_) => "Can't change that panel",
                };
                self.message = Some(message.to_string());
                false
            }
        }
    }

    /// `set_board_params` through `Model::set_real_board_params`: the same undo label,
    /// messages and return value.
    pub fn set_real_board_params(
        &mut self,
        model: &mut Model,
        instance: InstanceId,
        params: &drydock_kernel::board::PartParams,
        real: [bool; 3],
    ) -> bool {
        let mut log = ModelEdit::new();
        match model.set_real_board_params(instance, params, real, &mut log) {
            Ok(()) => {
                if log.is_empty() {
                    return false;
                }
                let label = match params {
                    PartParams::Board(_) => "Edit Board",
                    PartParams::Panel(_) => "Edit Panel",
                };
                self.undo.push(label, log);
                self.message = None;
                true
            }
            Err(_) => {
                let message = match params {
                    PartParams::Board(_) => "Can't change that board",
                    PartParams::Panel(_) => "Can't change that panel",
                };
                self.message = Some(message.to_string());
                false
            }
        }
    }
}
