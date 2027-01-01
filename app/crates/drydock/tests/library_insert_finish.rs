// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m22-library-instance-material, editor part: instances placed from a library item carry its
//! default finish. See docs/specs/m22-library-instance-material.md.

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::format::{from_text, to_text};
use drydock_kernel::meta::Source;
use drydock_kernel::model::*;
use drydock_kernel::topology::*;
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::{DMat4, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

fn from() -> Source {
    Source::new("official", "fridge", "1")
}

fn steel() -> Material {
    Material {
        name: "Stainless".into(),
        color: [0.7, 0.7, 0.7, 1.0],
        texture: None,
    }
}

/// A library item: one unpainted triangle, one root instance carrying `finish`.
fn item(finish: Option<Material>) -> Model {
    let mut model = Model::new();
    let mut edit = ModelEdit::new();
    let material = finish.map(|m| model.add_material(m, &mut edit));
    let definition = model.add_definition(
        DefinitionInfo {
            name: "Fridge".into(),
            group: false,
        },
        &mut edit,
    );
    model
        .edit_geometry(BodyId::Definition(definition), &mut edit, |ctx, log| {
            let a = ctx.insert_vertex(DVec3::ZERO, log);
            let b = ctx.insert_vertex(DVec3::X, log);
            let c = ctx.insert_vertex(DVec3::Y, log);
            let uses = [(a, b), (b, c), (c, a)]
                .into_iter()
                .map(|(from, to)| EdgeUse::forward(ctx.insert_edge(from, to, log).unwrap()))
                .collect();
            ctx.insert_face(
                Face {
                    outer: Loop { uses },
                    inner: vec![],
                },
                log,
            )
            .unwrap();
        })
        .unwrap();
    model
        .add_instance(
            BodyId::Root,
            Instance {
                definition,
                transform: DMat4::IDENTITY,
                name: String::new(),
                material,
            },
            &mut edit,
        )
        .unwrap();
    model
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    fn new() -> World {
        let mut camera = Camera::default();
        camera.set_standard_view(StandardView::Top);
        camera.projection = Projection::Parallel;
        camera.zoom_extents(
            &Bounds {
                min: DVec3::splat(-8.0),
                max: DVec3::splat(8.0),
            },
            800.0 / 600.0,
        );
        let mut editor = Editor::new();
        editor.set_tool(Tool::Select);
        World {
            model: Model::new(),
            editor,
            view: Viewport {
                camera,
                size_px: (800.0, 600.0),
            },
        }
    }

    fn insert(&mut self, source: &Model) -> DefinitionId {
        self.editor
            .import_component_sourced(&mut self.model, source, "Fridge", from())
            .expect("insert")
    }

    fn click(&mut self, x: f64, y: f64) {
        let c = self.view.project(DVec3::new(x, y, 0.0)).expect("visible");
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
        assert!(self.editor.click(&mut self.model, &self.view, c, NONE, 1));
    }

    /// The material names of the root instances, in id order.
    fn finishes(&self) -> Vec<Option<String>> {
        self.model
            .root()
            .instances()
            .map(|(_, i)| {
                i.material
                    .map(|id| self.model.material(id).unwrap().name.clone())
            })
            .collect()
    }

    fn undo_count(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }

    fn undo(&mut self) {
        assert!(self.editor.key(EditKey::Undo, &mut self.model));
    }
}

fn stainless() -> Option<String> {
    Some("Stainless".to_string())
}

#[test]
fn insert_and_reinsert_place_instances_with_the_finish() {
    let mut w = World::new();
    let d = w.insert(&item(Some(steel())));
    w.click(1.0, 1.0);
    assert_eq!(w.insert(&item(Some(steel()))), d);
    w.click(4.0, 1.0);
    assert_eq!(w.finishes(), [stainless(), stainless()]);
    assert_eq!(w.model.materials().count(), 1);
    // Import, place, place: the reinsert added no step of its own.
    assert_eq!(w.undo_count(), 3);
    w.undo();
    w.undo();
    w.undo();
    assert_eq!(w.model.materials().count(), 0);
}

#[test]
fn placing_from_the_components_panel_after_save_and_reopen_keeps_the_finish() {
    let mut w = World::new();
    let (d, added) = w
        .editor
        .add_component_sourced(&mut w.model, &item(Some(steel())), "Fridge", from())
        .unwrap();
    assert!(added);
    w.model = from_text(&to_text(&w.model).unwrap()).unwrap();
    assert!(w.editor.place_definition(&w.model, d));
    w.click(1.0, 1.0);
    assert_eq!(w.finishes(), [stainless()]);
}

#[test]
fn an_item_without_a_finish_places_unpainted() {
    let mut w = World::new();
    w.insert(&item(None));
    w.click(1.0, 1.0);
    assert_eq!(w.finishes(), [None]);
}

#[test]
fn reinserting_fills_in_a_missing_finish_and_repaints_nothing() {
    let mut w = World::new();
    // The definition is in the model without a finish, as an earlier release left it.
    let d = w.insert(&item(None));
    w.click(1.0, 1.0);
    assert_eq!(w.insert(&item(Some(steel()))), d);
    assert_eq!(w.undo_count(), 3);
    assert_eq!(w.editor.undo_stack().undo_label(), Some("Import Component"));
    w.click(4.0, 1.0);
    assert_eq!(w.finishes(), [None, stainless()]);
    assert_eq!(w.model.definitions().count(), 1);
}
