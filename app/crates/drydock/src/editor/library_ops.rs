// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::copy;
use drydock_kernel::meta::{SourceTarget, source_is_good};
use drydock_kernel::model::Material;
use drydock_kernel::paint::{self, Side};

/// The material of `model` that a library material (`material` from `from`) becomes instead of
/// being added: one whose source equals `from` (even if it was edited since), else
/// `drydock_kernel::copy::reusable_material(model, material, Some(from))`. Used by
/// `Editor::add_library_material`, `Editor::add_library_stock_with_material` and the Library
/// window's "Add N to Model". Behaviour: `docs/specs/m14-library-material-reuse.md`.
pub fn existing_library_material(
    model: &Model,
    material: &Material,
    from: &drydock_kernel::meta::Source,
) -> Option<MaterialId> {
    if let Some((id, _)) = model
        .materials()
        .find(|(id, _)| model.source(SourceTarget::Material(*id)) == Some(from))
    {
        return Some(id);
    }
    copy::reusable_material(model, material, Some(from))
}

impl Editor {
    /// Put a material that came from a library into `model`, as one undo step "Add Library
    /// Material", and make it the Paint Bucket's current material. When a material of `model`
    /// already has the source `from` (same library, item and version), nothing is added (no
    /// undo step) and that material becomes the current one. Otherwise `material` is added under
    /// a unique name (as `create_material` does) and gets the source `from` in the same step.
    /// Returns the material's id. `Err` is a one-line message (also kept as the editor's
    /// message) with nothing changed, when `from` is not a good source or the kernel refuses the
    /// material. Behaviour: `docs/specs/m14-library-source.md`.
    pub fn add_library_material(
        &mut self,
        model: &mut Model,
        material: Material,
        from: drydock_kernel::meta::Source,
    ) -> Result<MaterialId, String> {
        if !source_is_good(&from) {
            return Err(self.fail("Can't add that material"));
        }
        let existing = existing_library_material(model, &material, &from);
        if let Some(id) = existing
            && model.material(id).is_some()
        {
            self.material = Some(id);
            self.message = None;
            return Ok(id);
        }
        let id =
            match paint::create_material(model, material, &mut self.undo, "Add Library Material") {
                Ok(id) => id,
                Err(_) => return Err(self.fail("Can't add that material")),
            };
        let mut log = ModelEdit::new();
        let _ = model.set_source(SourceTarget::Material(id), Some(from), &mut log);
        let _ = self.undo.extend_last(log);
        self.material = Some(id);
        self.message = None;
        Ok(id)
    }

    /// [`Editor::add_library_material`], then paint the material on the front side of every
    /// selected face and on every selected group or component (`paint::paint` with
    /// `Side::Front`, one undo step "Paint", pushed after the add step). The selection stays.
    /// With nothing to paint (an empty selection, or only edges) the material is still added
    /// and made current, and the result is `Ok`. Returns the material's id; `Err` as for
    /// `add_library_material`. Behaviour: `docs/specs/m14-library-source.md`.
    pub fn apply_library_material(
        &mut self,
        model: &mut Model,
        material: Material,
        from: drydock_kernel::meta::Source,
    ) -> Result<MaterialId, String> {
        let id = self.add_library_material(model, material, from)?;
        let targets = self.selection.clone();
        let body = self.body(model);
        let _ = paint::paint(
            model,
            body,
            &targets,
            Side::Front,
            Some(id),
            &mut self.undo,
            "Paint",
        );
        Ok(id)
    }

    /// [`Editor::add_library_stock`] with the stock item's default material: `material` (when
    /// `Some`) is added as `add_library_material` adds it (reusing a model material with an
    /// equal source) and becomes the new stock item's `material`, all in ONE undo step (one
    /// `undo` removes the stock item and any material this call added). When a stock item of
    /// `model` already has the item's source and no material, `material` is given to it (only
    /// its material changes, in one undo step "Add Stock"); when it already has a material, or
    /// `material` is `None`, nothing is added or changed. If the material is refused, nothing is
    /// changed and `Err` is returned (the caller then adds the stock item alone). Behaviour:
    /// `docs/specs/m14-library-stock-material.md`, `docs/specs/m21-stock-batch-material.md`.
    pub fn add_library_stock_with_material(
        &mut self,
        model: &mut Model,
        item: drydock_kernel::stock_items::StockItem,
        material: Option<(Material, drydock_kernel::meta::Source)>,
    ) -> Result<drydock_kernel::stock_items::StockId, String> {
        let Some(from) = item.source.clone() else {
            return Err(self.fail("Can't add that stock item"));
        };
        if !source_is_good(&from) {
            return Err(self.fail("Can't add that stock item"));
        }
        let existing_stock = model
            .stock_items()
            .find(|(_, other)| other.source.as_ref() == Some(&from))
            .map(|(id, other)| (id, other.clone()));
        if let Some((id, existing_item)) = existing_stock {
            if existing_item.material.is_some() {
                self.message = None;
                return Ok(id);
            }
            let Some((material, material_from)) = material else {
                self.message = None;
                return Ok(id);
            };
            if !source_is_good(&material_from) {
                return Err(self.fail("Can't add that material"));
            }
            let mut log = ModelEdit::new();
            let material_id = if let Some(existing) =
                existing_library_material(model, &material, &material_from)
            {
                existing
            } else {
                let good_color = material
                    .color
                    .iter()
                    .all(|c| c.is_finite() && (0.0..=1.0).contains(c));
                if !good_color {
                    return Err(self.fail("Can't add that material"));
                }
                let mut material = material;
                material.name = paint::unique_material_name(model, &material.name);
                let id = model.add_material(material, &mut log);
                if log.is_empty() {
                    return Err(self.fail("Can't add that material"));
                }
                if model
                    .set_source(SourceTarget::Material(id), Some(material_from), &mut log)
                    .is_err()
                {
                    let _ = model.apply_edit(&log.inverse());
                    return Err(self.fail("Can't add that material"));
                }
                id
            };
            let mut updated = existing_item;
            updated.material = Some(material_id);
            match model.set_stock_item(id, updated, &mut log) {
                Ok(()) => {
                    self.undo.push("Add Stock", log);
                    self.material = Some(material_id);
                    self.message = None;
                    Ok(id)
                }
                Err(_) => {
                    let _ = model.apply_edit(&log.inverse());
                    Err(self.fail("Can't add that stock item"))
                }
            }
        } else {
            self.add_new_library_stock_with_material(model, item, material)
        }
    }

    fn add_new_library_stock_with_material(
        &mut self,
        model: &mut Model,
        item: drydock_kernel::stock_items::StockItem,
        material: Option<(Material, drydock_kernel::meta::Source)>,
    ) -> Result<drydock_kernel::stock_items::StockId, String> {
        let Some((material, material_from)) = material else {
            return self.add_library_stock(model, item);
        };
        if !source_is_good(&material_from) {
            return Err(self.fail("Can't add that material"));
        }
        let existing = existing_library_material(model, &material, &material_from);
        if let Some(id) = existing {
            let mut item = item;
            item.material = Some(id);
            let mut log = ModelEdit::new();
            return match model.add_stock_item(item, &mut log) {
                Ok(stock_id) => {
                    self.undo.push("Add Stock", log);
                    self.material = Some(id);
                    self.message = None;
                    Ok(stock_id)
                }
                Err(_) => Err(self.fail("Can't add that stock item")),
            };
        }
        if !drydock_kernel::stock_items::stock_item_is_good(&item) {
            return Err(self.fail("Can't add that stock item"));
        }
        let good_color = material
            .color
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c));
        if !good_color {
            return Err(self.fail("Can't add that material"));
        }
        let mut material = material;
        material.name = paint::unique_material_name(model, &material.name);
        let mut log = ModelEdit::new();
        let id = model.add_material(material, &mut log);
        if log.is_empty() {
            return Err(self.fail("Can't add that material"));
        }
        let mut item = item;
        if model
            .set_source(SourceTarget::Material(id), Some(material_from), &mut log)
            .is_err()
        {
            let _ = model.apply_edit(&log.inverse());
            return Err(self.fail("Can't add that material"));
        }
        item.material = Some(id);
        match model.add_stock_item(item, &mut log) {
            Ok(stock_id) => {
                self.undo.push("Add Stock", log);
                self.material = Some(id);
                self.message = None;
                Ok(stock_id)
            }
            Err(_) => {
                let _ = model.apply_edit(&log.inverse());
                Err(self.fail("Can't add that stock item"))
            }
        }
    }

    /// Put a stock item that came from a library into `model` as one undo step "Add Stock".
    /// `item.source` must be `Some` and good, else `Err`. When a stock item of `model` already
    /// has an equal source, nothing is added (no undo step) and its id is returned. Otherwise
    /// the item is added as `add_stock_item` does. `Err` is a one-line message (also kept as the
    /// editor's message) with nothing changed. Behaviour: `docs/specs/m14-library-source.md`.
    pub fn add_library_stock(
        &mut self,
        model: &mut Model,
        item: drydock_kernel::stock_items::StockItem,
    ) -> Result<drydock_kernel::stock_items::StockId, String> {
        let Some(from) = item.source.clone() else {
            return Err(self.fail("Can't add that stock item"));
        };
        if !source_is_good(&from) {
            return Err(self.fail("Can't add that stock item"));
        }
        if let Some((id, _)) = model
            .stock_items()
            .find(|(_, other)| other.source.as_ref() == Some(&from))
        {
            self.message = None;
            return Ok(id);
        }
        let mut log = ModelEdit::new();
        match model.add_stock_item(item, &mut log) {
            Ok(id) => {
                self.undo.push("Add Stock", log);
                self.message = None;
                Ok(id)
            }
            Err(_) => Err(self.fail("Can't add that stock item")),
        }
    }
}
