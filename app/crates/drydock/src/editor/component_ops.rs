// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::component::make_component;
use drydock_kernel::copy;
use drydock_kernel::explode::explode;
use drydock_kernel::meta::{SourceTarget, source_is_good};
use drydock_kernel::model::{DefinitionInfo, InstanceId};

impl Editor {
    /// Start placing an instance of component `id`: the Select tool is made current and the
    /// definition's origin follows the cursor until a click places it. False, with a message
    /// and no change, when `id` is unknown, is a group, or is the body being edited.
    /// Behaviour: `docs/specs/m6-components-place.md`.
    pub fn place_definition(&mut self, model: &Model, id: DefinitionId) -> bool {
        let Some(definition) = model.definition(id) else {
            self.message = Some("No such component".to_string());
            return false;
        };
        if definition.group {
            self.message = Some("Can't place a group".to_string());
            return false;
        }
        if self.body(model) == BodyId::Definition(id) {
            self.message = Some("Can't place a component inside itself".to_string());
            return false;
        }
        self.set_tool(Tool::Select);
        self.placing = Some(PlaceState {
            definition: id,
            point: None,
        });
        self.message = None;
        true
    }

    /// [`Editor::import_component_sourced`] without placing: the definition goes in (or is
    /// reused when a definition of `model` already has the source `from`) but `placing()` is
    /// left as it was. Returns the id and `true` when the definition is new. Same errors,
    /// messages and undo step ("Import Component", the source joined into it) as
    /// `import_component_sourced`; a reused definition adds no undo step.
    pub fn add_component_sourced(
        &mut self,
        model: &mut Model,
        source: &Model,
        name: &str,
        from: drydock_kernel::meta::Source,
    ) -> Result<(DefinitionId, bool), String> {
        let trimmed = name.trim();
        let display = if trimmed.is_empty() {
            "Component"
        } else {
            trimmed
        };
        if !source_is_good(&from) {
            let message = format!("Can't import {display}: bad library source");
            self.message = Some(message.clone());
            return Err(message);
        }
        let existing = model.sources().find_map(|(target, source)| {
            if source == &from
                && let SourceTarget::Definition(id) = target
            {
                return Some(id);
            }
            None
        });
        if let Some(id) = existing
            && let Some(info) = model.definition(id)
            && !info.group
        {
            match copy::adopt_finish(model, id, source, &mut self.undo, "Import Component") {
                Ok(_) => {}
                Err(copy::CopyError::Empty) => {
                    let message = "Nothing to import".to_string();
                    self.message = Some(message.clone());
                    return Err(message);
                }
                Err(error) => {
                    let message = crate::model_source::import_failure_message(name, &error);
                    self.message = Some(message.clone());
                    return Err(message);
                }
            }
            self.message = None;
            return Ok((id, false));
        }
        let has_group_root = source.root().instances().any(|(_, instance)| {
            source
                .definition(instance.definition)
                .is_some_and(|info| info.group)
        });
        let flattened = if has_group_root {
            let mut flat = source.clone();
            loop {
                let group_instance = flat.root().instances().find_map(|(id, instance)| {
                    let info = flat.definition(instance.definition)?;
                    info.group.then_some(id)
                });
                let Some(instance) = group_instance else {
                    break;
                };
                let mut local = UndoStack::new();
                if explode(&mut flat, BodyId::Root, instance, &mut local, "Flatten").is_err() {
                    break;
                }
            }
            Some(flat)
        } else {
            None
        };
        let import_source = flattened.as_ref().unwrap_or(source);
        let id = match copy::import_library_item(
            model,
            import_source,
            name,
            &mut self.undo,
            "Import Component",
        ) {
            Ok(id) => id,
            Err(copy::CopyError::Empty) => {
                let message = "Nothing to import".to_string();
                self.message = Some(message.clone());
                return Err(message);
            }
            Err(error) => {
                let message = crate::model_source::import_failure_message(name, &error);
                self.message = Some(message.clone());
                return Err(message);
            }
        };
        let mut log = ModelEdit::new();
        let _ = model.set_source(SourceTarget::Definition(id), Some(from), &mut log);
        let _ = self.undo.extend_last(log);
        self.message = None;
        Ok((id, true))
    }

    /// The definition waiting for its placing click.
    pub fn placing(&self) -> Option<DefinitionId> {
        self.placing.map(|placing| placing.definition)
    }

    /// The definition's own edges as a click would place them now (world coordinates);
    /// empty when not placing or the cursor has not been over the viewport yet.
    pub fn place_preview(&self, model: &Model) -> Vec<(DVec3, DVec3)> {
        let Some(placing) = self.placing else {
            return Vec::new();
        };
        let Some(point) = placing.point else {
            return Vec::new();
        };
        let Some(body) = model.body(BodyId::Definition(placing.definition)) else {
            return Vec::new();
        };
        body.geometry()
            .edges()
            .filter_map(|(_, edge)| {
                let a = body.geometry().vertex(edge.ends[0])?.position;
                let b = body.geometry().vertex(edge.ends[1])?.position;
                Some((self.to_world(a + point), self.to_world(b + point)))
            })
            .collect()
    }

    pub(super) fn click_place(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> bool {
        let Some(inf) = self.infer_move_at(model, view, cursor) else {
            return false;
        };
        self.hint = Some(inf);
        let Some(placing) = self.placing else {
            return false;
        };
        if let Some(state) = self.placing.as_mut() {
            state.point = Some(inf.point);
        }
        let body = self.body(model);
        let instance = Instance {
            definition: placing.definition,
            transform: DMat4::from_translation(inf.point),
            name: String::new(),
            material: model.finish(placing.definition),
        };
        let mut edit = ModelEdit::new();
        match model.add_instance(body, instance, &mut edit) {
            Ok(id) => {
                self.undo.push("Place Component", edit);
                self.selection = vec![Entity::Instance(id)];
                self.placing = None;
                self.text = None;
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't place that".to_string());
                self.placing = None;
                self.text = None;
                false
            }
        }
    }

    /// The instances opened for editing (empty: the root is open). Behaviour:
    /// `docs/specs/m4-app-edit-context.md`.
    pub fn path(&self) -> &EditPath {
        &self.path
    }

    /// Open `instance`, an instance of the open body, for editing. False (nothing changes)
    /// when the open body has no such instance.
    pub fn open_instance(&mut self, model: &Model, instance: InstanceId) -> bool {
        let Some(path) = self.path.open(model, instance) else {
            return false;
        };
        self.end_texture_handles();
        self.paste = None;
        self.placing = None;
        self.text = None;
        self.path = path;
        self.recompute_transforms(model);
        self.selection.clear();
        self.freeform = None;
        self.clear_edge_reference();
        self.clear_point_reference();
        true
    }

    /// Close the innermost open instance; the root stays open.
    pub fn close_path(&mut self) {
        self.end_texture_handles();
        if self.path.is_root() {
            return;
        }
        self.paste = None;
        self.placing = None;
        self.text = None;
        self.path = self.path.close();
        self.transforms.pop();
        self.selection.clear();
        self.freeform = None;
        self.clear_edge_reference();
        self.clear_point_reference();
    }

    /// Whether the rest of the model is ignored (not snapped to, not picked) while an
    /// instance is open.
    pub fn hide_rest(&self) -> bool {
        self.hide_rest
    }

    pub fn set_hide_rest(&mut self, hide: bool) {
        self.hide_rest = hide;
    }

    /// Make the selection (in the open body) into a new component, or a group when `group`,
    /// named `name` (made unique; blank gets a default). One undo step "Make Component" /
    /// "Make Group". The new instance becomes the selection. True when the model changed.
    /// Behaviour: `docs/specs/m4-app-components.md`.
    pub fn make_component(&mut self, model: &mut Model, name: &str, group: bool) -> bool {
        self.end_texture_handles();
        self.paste = None;
        self.placing = None;
        self.text = None;
        self.line = LineTool::new();
        self.idle_shapes();
        self.idle_rotate();
        self.idle_move();
        self.idle_scale();
        self.idle_tape();
        self.typed.clear();
        self.push = None;
        self.idle_offset();
        self.hint = None;
        if self.selection.is_empty() {
            self.message = Some(
                if group {
                    "Select something to group"
                } else {
                    "Select something to make a component of"
                }
                .to_string(),
            );
            return false;
        }
        let info = DefinitionInfo {
            name: name.to_string(),
            group,
        };
        let label = if group {
            "Make Group"
        } else {
            "Make Component"
        };
        match make_component(
            model,
            self.body(model),
            &self.selection,
            info,
            &mut self.undo,
            label,
        ) {
            Ok(instance) => {
                self.selection = vec![Entity::Instance(instance)];
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some(
                    if group {
                        "Can't group that"
                    } else {
                        "Can't make that a component"
                    }
                    .to_string(),
                );
                false
            }
        }
    }

    /// Rename definition `id` to `name` (trimmed; numbered when another definition has the
    /// name). One undo step "Rename". False, with no change, when the name is blank or the
    /// same, or there is no such definition.
    /// Behaviour: `docs/specs/m6-entity-info.md`.
    pub fn rename_definition(&mut self, model: &mut Model, id: DefinitionId, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let Some(current) = model.definition(id).cloned() else {
            return false;
        };
        if name == current.name {
            return false;
        }
        let taken = |candidate: &str| {
            model
                .definitions()
                .any(|(other, info)| other != id && info.name == candidate)
        };
        let mut new_name = name.to_string();
        if taken(&new_name) {
            let mut n = 2u64;
            loop {
                let candidate = format!("{name} {n}");
                if !taken(&candidate) {
                    new_name = candidate;
                    break;
                }
                n += 1;
            }
        }
        if new_name == current.name {
            return false;
        }
        let mut log = ModelEdit::new();
        if model
            .set_definition(
                id,
                DefinitionInfo {
                    name: new_name,
                    group: current.group,
                },
                &mut log,
            )
            .is_err()
        {
            return false;
        }
        self.undo.push("Rename", log);
        true
    }

    /// Rename instance `id` of the open body to `name` (trimmed; blank clears it). One undo
    /// step "Rename". False, with no change, when the name is the same or the open body has
    /// no such instance.
    /// Behaviour: `docs/specs/m6-entity-info.md`.
    pub fn rename_instance(&mut self, model: &mut Model, id: InstanceId, name: &str) -> bool {
        let body = self.body(model);
        let Some(mut instance) = model.body(body).and_then(|body| body.instance(id)).cloned()
        else {
            return false;
        };
        let name = name.trim();
        if name == instance.name {
            return false;
        }
        instance.name = name.to_string();
        let mut log = ModelEdit::new();
        if model.set_instance(body, id, instance, &mut log).is_err() {
            return false;
        }
        self.undo.push("Rename", log);
        true
    }

    /// Explode the selected instance into the open body. One undo step "Explode"; the
    /// entities that came out become the selection. True when the model changed.
    /// Behaviour: `docs/specs/m4-app-components.md`.
    pub fn explode_selection(&mut self, model: &mut Model) -> bool {
        self.end_texture_handles();
        self.paste = None;
        self.placing = None;
        self.text = None;
        self.line = LineTool::new();
        self.idle_shapes();
        self.idle_rotate();
        self.idle_move();
        self.idle_scale();
        self.idle_tape();
        self.typed.clear();
        self.push = None;
        self.idle_offset();
        self.hint = None;
        let instance = match self.selection.as_slice() {
            [Entity::Instance(instance)] => *instance,
            _ => {
                self.message = Some("Select one group or component to explode".to_string());
                return false;
            }
        };
        match explode(model, self.body(model), instance, &mut self.undo, "Explode") {
            Ok(entities) => {
                self.selection = entities;
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't explode that".to_string());
                false
            }
        }
    }

    /// Grow or shrink the selected groups and components of the open body by `clearance_m`
    /// (meters, in the world; `docs/specs/m7-clearance-offset-ui.md`). Each distinct
    /// definition once, in selection order, by `clearance_m / s` in its own coordinates where
    /// `s` is `uniform_scale` of the first selected instance's world transform (the open
    /// path's `transform` times the instance's); an instance that is not a similarity is
    /// refused (`UNEVEN_SCALE`) and not passed to the kernel. The rest go to `offset_bodies`
    /// with the direction's label: one undo step, none when nothing changed. A parametric
    /// board or panel with a uniform scale asks first (`docs/specs/m23-clearance-freeform.md`).
    /// Errors, as the message (also the editor's message) with nothing changed: "Select a
    /// group or component first" when the selection holds no instance of the open body,
    /// "Can't change parts here" when the path doesn't resolve, "The clearance is not usable"
    /// when `clearance_m` is not finite and positive. On `Ok` the editor's message is cleared.
    pub fn offset_instances(
        &mut self,
        model: &mut Model,
        direction: crate::clearance_offset::Direction,
        clearance_m: f64,
    ) -> Result<crate::clearance_offset::OffsetOutcome, String> {
        use crate::clearance_offset::{OffsetOutcome, selected_instances, uniform_scale};
        use crate::freeform::Several;

        let Some(body) = self.path.body(model) else {
            let message = "Can't change parts here".to_string();
            self.message = Some(message.clone());
            return Err(message);
        };
        let Some(outer) = self.path.transform(model) else {
            let message = "Can't change parts here".to_string();
            self.message = Some(message.clone());
            return Err(message);
        };
        let ids: Vec<InstanceId> = selected_instances(self.selection())
            .into_iter()
            .filter(|&id| {
                model
                    .body(body)
                    .and_then(|body| body.instance(id))
                    .is_some()
            })
            .collect();
        if ids.is_empty() {
            let message = "Select a group or component first".to_string();
            self.message = Some(message.clone());
            return Err(message);
        }
        if !clearance_m.is_finite() || clearance_m <= 0.0 {
            let message = "The clearance is not usable".to_string();
            self.message = Some(message.clone());
            return Err(message);
        }

        let mut asked = Vec::new();
        for &id in &ids {
            let Some(instance) = model.body(body).and_then(|body| body.instance(id)) else {
                continue;
            };
            if model.is_parametric(instance.definition)
                && uniform_scale(&(outer * instance.transform)).is_some()
            {
                asked.push(instance.definition);
            }
        }
        if let Some(&definition) = asked.first() {
            let panel = matches!(model.board_params(definition), Some(PartParams::Panel(_)));
            let several = if asked.len() <= 1 {
                None
            } else {
                let any_board = asked
                    .iter()
                    .any(|&d| !matches!(model.board_params(d), Some(PartParams::Panel(_))));
                let any_panel = asked
                    .iter()
                    .any(|&d| matches!(model.board_params(d), Some(PartParams::Panel(_))));
                Some(match (any_board, any_panel) {
                    (true, false) => Several::Boards,
                    (false, true) => Several::Panels,
                    _ => Several::Parts,
                })
            };
            self.message = None;
            self.offset_outcome = None;
            self.freeform = Some(crate::freeform::HeldFreeform {
                question: crate::freeform::FreeformQuestion {
                    definition,
                    panel,
                    several,
                },
                action: crate::freeform::HeldAction::Offset {
                    direction,
                    clearance_m,
                },
            });
            return Ok(OffsetOutcome {
                direction,
                clearance_m,
                changed: 0,
                refused: Vec::new(),
            });
        }

        self.offset_outcome = None;
        Ok(self.perform_offset(model, &ids, direction, clearance_m, false))
    }

    /// Offset the instances `ids` of the open body, turning every definition whose offset
    /// succeeded freeform when `make_freeform`. Changes go into one undo step.
    pub(super) fn perform_offset(
        &mut self,
        model: &mut Model,
        ids: &[InstanceId],
        direction: crate::clearance_offset::Direction,
        clearance_m: f64,
        make_freeform: bool,
    ) -> crate::clearance_offset::OffsetOutcome {
        use crate::clearance_offset::{
            OffsetOutcome, Refused, UNEVEN_SCALE, reason, uniform_scale,
        };

        let body = self.path.body(model).unwrap_or(BodyId::Root);
        let outer = self.path.transform(model).unwrap_or(DMat4::IDENTITY);
        let mut seen = std::collections::BTreeSet::new();
        let mut refused = Vec::new();
        let mut queued = Vec::new();
        for &id in ids {
            let Some(instance) = model.body(body).and_then(|body| body.instance(id)) else {
                continue;
            };
            if !seen.insert(instance.definition) {
                continue;
            }
            let name = if !instance.name.is_empty() {
                instance.name.clone()
            } else {
                model
                    .definition(instance.definition)
                    .filter(|definition| !definition.name.is_empty())
                    .map(|definition| definition.name.clone())
                    .unwrap_or_else(|| "part".to_string())
            };
            match uniform_scale(&(outer * instance.transform)) {
                Some(scale) => queued.push((instance.definition, scale, name)),
                None => refused.push(Refused {
                    name,
                    reason: UNEVEN_SCALE.to_string(),
                }),
            }
        }

        let sign = match direction {
            crate::clearance_offset::Direction::Grow => 1.0,
            crate::clearance_offset::Direction::Shrink => -1.0,
        };
        let mut edit = ModelEdit::new();
        let mut changed = 0;
        let mut succeeded = Vec::new();
        for (definition, scale, name) in queued {
            match drydock_kernel::offset::offset_body(
                model,
                BodyId::Definition(definition),
                sign * clearance_m / scale,
                &mut edit,
            ) {
                Ok(_) => {
                    changed += 1;
                    succeeded.push(definition);
                }
                Err(error) => refused.push(Refused {
                    name,
                    reason: reason(&error, direction),
                }),
            }
        }
        if make_freeform {
            for definition in succeeded {
                let _ = model.turn_freeform(definition, &mut edit);
            }
        }
        if changed > 0 {
            self.undo.push(direction.label(), edit);
        }
        self.message = None;
        OffsetOutcome {
            direction,
            clearance_m,
            changed,
            refused,
        }
    }

    /// Repair the solid problems of `instance`'s definition (`repair_body`; every copy of a
    /// component changes with it) in one undo step labelled "Repair Solid" and return the
    /// report (the editor's message is cleared; the app shows `solid_ui::repair_message`).
    /// `instance` must be an instance of the open body. Errors, as a one-line message (also
    /// the editor's message) with nothing changed: "Select a group or component to repair" when it isn't, and
    /// "Repair failed" when the model refuses. Pushes no undo step when the repair changes
    /// nothing. Behaviour: `docs/specs/m7-solid-ui.md`.
    pub fn repair_instance(
        &mut self,
        model: &mut Model,
        instance: InstanceId,
    ) -> Result<drydock_kernel::repair::RepairReport, String> {
        let Some(body) = self.path.body(model) else {
            let message = "Select a group or component to repair".to_string();
            self.message = Some(message.clone());
            return Err(message);
        };
        let Some(definition) = model
            .body(body)
            .and_then(|body| body.instance(instance))
            .map(|instance| instance.definition)
        else {
            let message = "Select a group or component to repair".to_string();
            self.message = Some(message.clone());
            return Err(message);
        };
        match drydock_kernel::repair::repair_body(
            model,
            BodyId::Definition(definition),
            &mut self.undo,
            "Repair Solid",
        ) {
            Ok(report) => {
                self.message = None;
                Ok(report)
            }
            Err(_) => {
                let message = "Repair failed".to_string();
                self.message = Some(message.clone());
                Err(message)
            }
        }
    }
}
