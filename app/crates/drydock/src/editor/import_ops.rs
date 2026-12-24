// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::copy;

impl Editor {
    /// Import `source` as a new component definition named `name` through the editor's undo
    /// stack (one step labelled "Import Component"), then start placing it as
    /// `place_definition` does. Returns the definition. `Err` is a one-line message (also
    /// kept as the editor's message; `model_source::import_failure_message`) and nothing
    /// changed. Behaviour: `docs/specs/m6-components-import-ui.md`,
    /// `docs/specs/m10-import-component-tolerant.md`.
    pub fn import_component(
        &mut self,
        model: &mut Model,
        source: &Model,
        name: &str,
    ) -> Result<DefinitionId, String> {
        let id =
            match copy::import_component(model, source, name, &mut self.undo, "Import Component") {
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
        self.place_definition(model, id);
        Ok(id)
    }

    /// [`Editor::import_component`], and in the same undo step (the label stays "Import
    /// Component") the new definition's source is set to `from`. A `from` that
    /// `drydock_kernel::meta::source_is_good` refuses is `Err("Can't import <name>: bad
    /// library source")` (name as `import_failure_message` trims it), also kept as the message,
    /// before anything changes. Every other error is `import_component`'s, with nothing
    /// changed. Uses `UndoStack::extend_last`. Behaviour: `docs/specs/m14-library-source.md`.
    pub fn import_component_sourced(
        &mut self,
        model: &mut Model,
        source: &Model,
        name: &str,
        from: drydock_kernel::meta::Source,
    ) -> Result<DefinitionId, String> {
        let (id, _) = self.add_component_sourced(model, source, name, from)?;
        self.place_definition(model, id);
        Ok(id)
    }

    /// Add everything in `source`'s root (the groups of an imported mesh file) to the root of
    /// `model` where it was, through the editor's undo stack: one step labelled "Import
    /// Mesh". Returns the number of instances `source`'s root holds. `Err` is a one-line
    /// message (also kept as the editor's message), "Nothing to import" for an empty source,
    /// and nothing changed. Behaviour: `docs/specs/m7-import-ui.md`.
    pub fn import_groups(&mut self, model: &mut Model, source: &Model) -> Result<usize, String> {
        let selection: Vec<Entity> = source
            .root()
            .instances()
            .map(|(id, _)| Entity::Instance(id))
            .collect();
        let count = selection.len();
        let clipboard = match copy::extract(source, BodyId::Root, &selection) {
            Ok(clipboard) => clipboard,
            Err(copy::CopyError::Empty) => {
                let message = "Nothing to import".to_string();
                self.message = Some(message.clone());
                return Err(message);
            }
            Err(_) => {
                let message = "Import failed".to_string();
                self.message = Some(message.clone());
                return Err(message);
            }
        };
        match copy::insert(
            model,
            BodyId::Root,
            &clipboard,
            DMat4::IDENTITY,
            &mut self.undo,
            "Import Mesh",
        ) {
            Ok(_) => {
                self.message = None;
                Ok(count)
            }
            Err(_) => {
                let message = "Import failed".to_string();
                self.message = Some(message.clone());
                Err(message)
            }
        }
    }
}
