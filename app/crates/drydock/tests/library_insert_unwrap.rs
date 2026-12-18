// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-insert-unwrap, editor part: inserting a library component places the item's own
//! definition, and inserting the same item (library, item, version) again places another
//! instance of it. See docs/specs/m14-library-insert-unwrap.md.

use std::collections::BTreeMap;

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::cutlist::{Scope, cut_list};
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_kernel::topology::*;
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn leg_source(version: &str) -> Source {
    Source::new("official", "round-leg", version)
}

/// A cube of side `s` at the origin of `body` (normals out).
fn cube_in(model: &mut Model, body: BodyId, s: f64) {
    let mut points = Vec::new();
    for z in [0.0, s] {
        for (x, y) in [(0.0, 0.0), (s, 0.0), (s, s), (0.0, s)] {
            points.push(v(x, y, z));
        }
    }
    let faces: [&[usize]; 6] = [
        &[0, 3, 2, 1],
        &[4, 5, 6, 7],
        &[0, 1, 5, 4],
        &[2, 3, 7, 6],
        &[1, 2, 6, 5],
        &[3, 0, 4, 7],
    ];
    let mut edit = ModelEdit::new();
    model
        .edit_geometry(body, &mut edit, |ctx, log| {
            let vs: Vec<VertexId> = points.iter().map(|&p| ctx.insert_vertex(p, log)).collect();
            let mut edges: BTreeMap<(usize, usize), EdgeId> = BTreeMap::new();
            for face in faces {
                let mut uses = Vec::new();
                for i in 0..face.len() {
                    let (a, b) = (face[i], face[(i + 1) % face.len()]);
                    let key = (a.min(b), a.max(b));
                    let e = *edges
                        .entry(key)
                        .or_insert_with(|| ctx.insert_edge(vs[key.0], vs[key.1], log).unwrap());
                    uses.push(if a < b {
                        EdgeUse::forward(e)
                    } else {
                        EdgeUse::backward(e)
                    });
                }
                ctx.insert_face(
                    Face {
                        outer: Loop { uses },
                        inner: vec![],
                    },
                    log,
                )
                .unwrap();
            }
        })
        .unwrap();
}

fn cube_definition(model: &mut Model, name: &str) -> DefinitionId {
    let d = model.add_definition(
        DefinitionInfo {
            name: name.into(),
            group: false,
        },
        &mut ModelEdit::new(),
    );
    cube_in(model, BodyId::Definition(d), 0.5);
    d
}

fn place_in_root(model: &mut Model, d: DefinitionId) {
    model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: d,
                transform: DMat4::IDENTITY,
                name: String::new(),
                material: None,
            },
            &mut ModelEdit::new(),
        )
        .unwrap();
}

/// A component's model.drydock as the library protocol describes it: the root holds one
/// instance of the item's definition.
fn leg_model() -> Model {
    let mut model = Model::new();
    let d = cube_definition(&mut model, "Round leg");
    place_in_root(&mut model, d);
    model
}

/// A component's model whose root also has loose faces: it is wrapped as before.
fn loose_model() -> Model {
    let mut model = leg_model();
    cube_in(&mut model, BodyId::Root, 0.25);
    model
}

fn view() -> Viewport {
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
    Viewport {
        camera,
        size_px: (800.0, 600.0),
    }
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    fn new() -> World {
        let model = Model::new();
        let mut editor = Editor::new();
        editor.set_tool(Tool::Select);
        World {
            model,
            editor,
            view: view(),
        }
    }

    fn insert(&mut self, source: &Model, title: &str, from: Source) -> DefinitionId {
        self.editor
            .import_component_sourced(&mut self.model, source, title, from)
            .expect("insert")
    }

    /// Click at `p` on the ground, as the insert flow's placing click does.
    fn click(&mut self, p: DVec3) -> bool {
        let c: DVec2 = self.view.project(p).expect("visible");
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1)
    }

    fn root_instances(&self) -> Vec<(DVec3, DefinitionId)> {
        self.model
            .root()
            .instances()
            .map(|(_, i)| (i.transform.transform_point3(DVec3::ZERO), i.definition))
            .collect()
    }

    fn definition_count(&self) -> usize {
        self.model.definitions().count()
    }

    fn undo_count(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }

    fn undo(&mut self) {
        assert!(self.editor.key(EditKey::Undo, &mut self.model));
    }
}

#[test]
fn inserting_a_lone_instance_item_adds_only_its_definition_with_the_source() {
    let mut w = World::new();
    let d = w.insert(&leg_model(), "Round leg", leg_source("2"));
    assert_eq!(w.definition_count(), 1);
    assert_eq!(w.model.definition(d).unwrap().name, "Round leg");
    assert_eq!(
        w.model.source(SourceTarget::Definition(d)),
        Some(&leg_source("2"))
    );
    assert_eq!(w.model.sources().count(), 1);
    let body = w.model.body(BodyId::Definition(d)).unwrap();
    assert_eq!(body.geometry().face_count(), 6);
    assert_eq!(body.instances().count(), 0);
    assert_eq!(w.undo_count(), 1);
    assert_eq!(w.editor.undo_stack().undo_label(), Some("Import Component"));
    assert_eq!(w.editor.placing(), Some(d));
    assert_eq!(w.editor.message(), None);
}

#[test]
fn inserting_the_same_item_again_places_another_instance_of_its_definition() {
    let mut w = World::new();
    let d = w.insert(&leg_model(), "Round leg", leg_source("2"));
    assert!(w.click(v(1.0, 1.0, 0.0)));
    assert_eq!(w.undo_count(), 2);

    let before = w.model.clone();
    let again = w.insert(&leg_model(), "Round leg", leg_source("2"));
    assert_eq!(again, d);
    // Nothing is added and no undo step is pushed; the placing starts.
    assert_eq!(w.model, before);
    assert_eq!(w.undo_count(), 2);
    assert_eq!(w.editor.placing(), Some(d));
    assert_eq!(w.editor.message(), None);

    assert!(w.click(v(4.0, 1.0, 0.0)));
    assert_eq!(w.definition_count(), 1);
    assert_eq!(w.model.sources().count(), 1);
    let instances = w.root_instances();
    assert_eq!(instances.len(), 2);
    assert!(instances.iter().all(|(_, def)| *def == d));

    let rows = cut_list(&w.model, &Scope::Model);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].name, "Round leg");
    assert_eq!(rows[0].quantity, 2);
}

#[test]
fn undo_after_the_second_insert_removes_only_the_second_instance() {
    let mut w = World::new();
    let d = w.insert(&leg_model(), "Round leg", leg_source("2"));
    assert!(w.click(v(1.0, 1.0, 0.0)));
    w.insert(&leg_model(), "Round leg", leg_source("2"));
    assert!(w.click(v(4.0, 1.0, 0.0)));

    w.undo();
    let instances = w.root_instances();
    assert_eq!(instances.len(), 1);
    assert!(
        instances[0].0.distance(v(1.0, 1.0, 0.0)) < 1e-6,
        "{instances:?}"
    );
    assert_eq!(instances[0].1, d);
    assert_eq!(
        w.model.source(SourceTarget::Definition(d)),
        Some(&leg_source("2"))
    );

    w.undo();
    assert!(w.root_instances().is_empty());
    assert!(w.model.definition(d).is_some());

    w.undo();
    assert!(w.model.definition(d).is_none());
    assert_eq!(w.model.sources().count(), 0);
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn another_version_of_the_item_is_a_new_definition() {
    let mut w = World::new();
    let old = w.insert(&leg_model(), "Round leg", leg_source("2"));
    let new = w.insert(&leg_model(), "Round leg", leg_source("3"));
    assert_ne!(old, new);
    assert_eq!(w.model.definition(new).unwrap().name, "Round leg 2");
    assert_eq!(
        w.model.source(SourceTarget::Definition(old)),
        Some(&leg_source("2"))
    );
    assert_eq!(
        w.model.source(SourceTarget::Definition(new)),
        Some(&leg_source("3"))
    );
    // Another item of the same library is new too.
    let other = w.insert(
        &leg_model(),
        "Round leg",
        Source::new("official", "square-leg", "2"),
    );
    assert_ne!(other, old);
    assert_ne!(other, new);
    assert_eq!(w.definition_count(), 3);
}

#[test]
fn a_definition_without_that_source_is_not_reused() {
    let mut w = World::new();
    let own = cube_definition(&mut w.model, "Round leg");
    let d = w.insert(&leg_model(), "Round leg", leg_source("2"));
    assert_ne!(d, own);
    assert_eq!(w.model.definition(d).unwrap().name, "Round leg 2");
    assert_eq!(w.model.source(SourceTarget::Definition(own)), None);
    // The next insert finds the one with the source.
    assert_eq!(w.insert(&leg_model(), "Round leg", leg_source("2")), d);
    assert_eq!(w.definition_count(), 2);
}

#[test]
fn a_root_with_loose_geometry_still_wraps() {
    let mut w = World::new();
    let d = w.insert(&loose_model(), "Round leg", leg_source("2"));
    assert_eq!(w.model.definition(d).unwrap().name, "Round leg");
    assert_eq!(w.definition_count(), 2);
    let body = w.model.body(BodyId::Definition(d)).unwrap();
    assert_eq!(body.geometry().face_count(), 6);
    let inner: Vec<DefinitionId> = body.instances().map(|(_, i)| i.definition).collect();
    assert_eq!(inner.len(), 1);
    assert_eq!(w.model.definition(inner[0]).unwrap().name, "Round leg 2");
    // The source is on the wrapper only.
    assert_eq!(
        w.model.source(SourceTarget::Definition(d)),
        Some(&leg_source("2"))
    );
    assert_eq!(w.model.sources().count(), 1);
    assert_eq!(w.undo_count(), 1);
}

#[test]
fn a_wrapped_item_is_reused_too() {
    let mut w = World::new();
    let d = w.insert(&loose_model(), "Round leg", leg_source("2"));
    assert!(w.click(v(1.0, 1.0, 0.0)));
    let again = w.insert(&loose_model(), "Round leg", leg_source("2"));
    assert_eq!(again, d);
    assert_eq!(w.definition_count(), 2);
    assert!(w.click(v(4.0, 1.0, 0.0)));
    let instances = w.root_instances();
    assert_eq!(instances.len(), 2);
    assert!(instances.iter().all(|(_, def)| *def == d));
}

#[test]
fn a_bad_source_is_refused_even_when_a_definition_would_be_reused() {
    let mut w = World::new();
    w.insert(&leg_model(), "Round leg", leg_source("2"));
    let before = w.model.clone();
    let count = w.undo_count();
    let error = w
        .editor
        .import_component_sourced(
            &mut w.model,
            &leg_model(),
            "Round leg",
            Source::new("official", "round-leg", ""),
        )
        .unwrap_err();
    assert_eq!(error, "Can't import Round leg: bad library source");
    assert_eq!(w.model, before);
    assert_eq!(w.undo_count(), count);
}
