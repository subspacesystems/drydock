// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::tags::TagId;

impl Editor {
    /// Add a tag named `name` as one undo step "New Tag". `None` with a message when the
    /// kernel refuses (empty name).
    /// Behaviour: `docs/specs/m10-tags-panel.md`.
    pub fn add_tag(&mut self, model: &mut Model, name: &str) -> Option<TagId> {
        let mut log = ModelEdit::new();
        match model.add_tag(name, &mut log) {
            Ok(id) => {
                self.undo.push("New Tag", log);
                self.message = None;
                Some(id)
            }
            Err(_) => {
                self.message = Some("Can't make that tag".to_string());
                None
            }
        }
    }

    /// Give every group and component instance in the selection the tag, or untag them with
    /// `None`, as one undo step "Assign Tag" (or "Remove Tag" for `None`). Selected edges and
    /// faces are ignored. True when something changed; false (no step) when the selection has
    /// no instance, nothing would change, or the tag doesn't exist (the last sets a message).
    /// Behaviour: `docs/specs/m10-tags-assign.md`.
    pub fn assign_selection_tag(&mut self, model: &mut Model, tag: Option<TagId>) -> bool {
        if let Some(id) = tag
            && model.tag(id).is_none()
        {
            self.message = Some("Can't assign that tag".to_string());
            return false;
        }

        let mut log = ModelEdit::new();
        let mut changed = false;
        for entity in self.selection.clone() {
            let Entity::Instance(instance) = entity else {
                continue;
            };
            if model.instance_tag(instance) == tag {
                continue;
            }
            if model.assign_tag(instance, tag, &mut log).is_ok() {
                changed = true;
            }
        }

        if !changed {
            return false;
        }
        let label = if tag.is_some() {
            "Assign Tag"
        } else {
            "Remove Tag"
        };
        self.undo.push(label, log);
        self.message = None;
        true
    }

    /// Rename a tag as one undo step "Rename Tag". True when accepted (also when the name is
    /// unchanged: no step then); false with a message when refused.
    pub fn rename_tag(&mut self, model: &mut Model, id: TagId, name: &str) -> bool {
        let mut log = ModelEdit::new();
        match model.rename_tag(id, name, &mut log) {
            Ok(()) => {
                self.undo.push("Rename Tag", log);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't rename that tag".to_string());
                false
            }
        }
    }

    /// Show or hide a tag as one undo step "Show Tag" / "Hide Tag". False, with no step, when
    /// the tag is missing or already has that visibility. Hiding drops the tag's instances
    /// from the selection and closes an edit path through one.
    pub fn set_tag_visible(&mut self, model: &mut Model, id: TagId, visible: bool) -> bool {
        let Some(tag) = model.tag(id) else {
            self.message = Some("Can't change that tag".to_string());
            return false;
        };
        if tag.visible == visible {
            self.message = None;
            return false;
        }
        let mut log = ModelEdit::new();
        if model.set_tag_visible(id, visible, &mut log).is_err() {
            self.message = Some("Can't change that tag".to_string());
            return false;
        }
        let label = if visible { "Show Tag" } else { "Hide Tag" };
        self.undo.push(label, log);
        self.message = None;
        if !visible {
            self.selection.retain(|entity| match entity {
                Entity::Instance(instance) => model.instance_visible(*instance),
                _ => true,
            });
            if let Some(index) = self
                .path
                .steps
                .iter()
                .position(|instance| !model.instance_visible(*instance))
            {
                while self.path.steps.len() > index {
                    self.close_path();
                }
            }
        }
        true
    }

    /// Delete a tag (its instances become untagged) as one undo step "Delete Tag". True when
    /// done; false with a message when the tag doesn't exist.
    pub fn remove_tag(&mut self, model: &mut Model, id: TagId) -> bool {
        let mut log = ModelEdit::new();
        match model.remove_tag(id, &mut log) {
            Ok(()) => {
                self.undo.push("Delete Tag", log);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't delete that tag".to_string());
                false
            }
        }
    }
}
