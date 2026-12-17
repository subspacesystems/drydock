// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The editor's library-material calls reuse a model material that is the same library look
//! (a component's Walnut and library Walnut are one material). Against the fake server from
//! `drydock-library`. See docs/specs/m14-library-material-reuse.md.

mod library_common;

use drydock::editor::{Editor, existing_library_material};
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::Unit;
use drydock_library::Kind;
use glam::DVec3;
use library_common::*;

/// The library's White oak (latest version) as `fetch_material` gives it.
fn oak(w: &World) -> (Material, Source) {
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    (got.material, got.source)
}

/// White oak as a library component's model carries it: the same look (blob, color, size), no
/// file on this computer yet and another blob file name.
fn component_oak(oak: &Material) -> Material {
    let mut material = oak.clone();
    let texture = material.texture.as_mut().expect("oak has a texture");
    texture.path = String::new();
    texture
        .blob
        .as_mut()
        .expect("oak is a library texture")
        .file = "textures/oak.png".into();
    material
}

fn round_leg() -> Source {
    Source::new(LIB, "component/legs/round", "1")
}

fn square_leg() -> Source {
    Source::new(LIB, "component/legs/square", "1")
}

/// A component's model: one square painted with `material`, whose source is `from` (as
/// `mark_component_textures` gives a component's materials the component's source).
fn leg_model(material: Material, from: Source) -> Model {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let p = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(0.05, 0.0, 0.0),
        DVec3::new(0.05, 0.05, 0.0),
        DVec3::new(0.0, 0.05, 0.0),
    ];
    let segments: Vec<(DVec3, DVec3)> = (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect();
    let mut t = Target {
        model: &mut model,
        body: BodyId::Root,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut t, &segments, "Draw").expect("draw");
    let face = model.root().geometry().faces().next().expect("a face").0;
    let id = add_sourced(&mut model, material, from);
    let materials = FaceMaterials {
        front: Some(id),
        ..FaceMaterials::default()
    };
    model
        .set_face_materials(BodyId::Root, face, materials, &mut ModelEdit::new())
        .unwrap();
    model
}

fn add_sourced(model: &mut Model, material: Material, from: Source) -> MaterialId {
    let id = model.add_material(material, &mut ModelEdit::new());
    assert!(model.material(id).is_some(), "the model took the material");
    model
        .set_source(
            SourceTarget::Material(id),
            Some(from),
            &mut ModelEdit::new(),
        )
        .unwrap();
    id
}

/// Every material used on a face front inside a definition.
fn used_in_definitions(model: &Model) -> Vec<MaterialId> {
    let mut out = Vec::new();
    for (d, _) in model.definitions() {
        let body = model.body(BodyId::Definition(d)).unwrap();
        out.extend(
            body.geometry()
                .faces()
                .filter_map(|(f, _)| body.face_materials(f).front),
        );
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn library_oak_after_a_components_oak_reuses_it() {
    let w = world();
    let (oak, from) = oak(&w);
    let mut model = Model::new();
    let leg = add_sourced(&mut model, component_oak(&oak), round_leg());
    let before = model.clone();

    let mut editor = Editor::new();
    let id = editor
        .add_library_material(&mut model, oak.clone(), from.clone())
        .unwrap();
    assert_eq!(id, leg);
    assert_eq!(
        model, before,
        "nothing added or changed, the source stays the leg's"
    );
    assert_eq!(editor.undo_stack().undo_count(), 0, "no undo step");
    assert_eq!(editor.material(), Some(leg), "it is made current");

    // Applying it does the same.
    let id = editor
        .apply_library_material(&mut model, oak, from)
        .unwrap();
    assert_eq!(id, leg);
    assert_eq!(model.materials().count(), 1);
}

#[test]
fn components_inserted_after_library_oak_reuse_it() {
    let w = world();
    let (oak, from) = oak(&w);
    let mut model = Model::new();
    let mut editor = Editor::new();
    let id = editor
        .add_library_material(&mut model, oak.clone(), from.clone())
        .unwrap();

    for (name, leg) in [("Round leg", round_leg()), ("Square leg", square_leg())] {
        let source = leg_model(component_oak(&oak), leg.clone());
        editor
            .add_component_sourced(&mut model, &source, name, leg)
            .unwrap();
    }
    assert_eq!(model.definitions().count(), 2);
    assert_eq!(model.materials().count(), 1, "one White oak");
    assert_eq!(model.material(id).unwrap(), &oak);
    assert_eq!(model.source(SourceTarget::Material(id)), Some(&from));
    assert_eq!(used_in_definitions(&model), vec![id]);
}

#[test]
fn library_stock_brings_no_second_oak_after_a_component() {
    let w = world();
    let (oak, from) = oak(&w);
    let mut model = Model::new();
    let mut editor = Editor::new();
    let source = leg_model(component_oak(&oak), round_leg());
    editor
        .add_component_sourced(&mut model, &source, "Round leg", round_leg())
        .unwrap();
    let leg_oak = used_in_definitions(&model);
    assert_eq!(leg_oak.len(), 1);
    let steps = editor.undo_stack().undo_count();

    let item = w.source.fetch_stock(&w.entry(Kind::Stock, SPF)).unwrap();
    let stock = editor
        .add_library_stock_with_material(&mut model, item, Some((oak, from)))
        .unwrap();
    assert_eq!(model.materials().count(), 1);
    assert_eq!(model.stock_item(stock).unwrap().material, Some(leg_oak[0]));
    assert_eq!(editor.undo_stack().undo_count(), steps + 1);
    assert_eq!(
        model.source(SourceTarget::Material(leg_oak[0])),
        Some(&round_leg())
    );
}

#[test]
fn the_same_look_from_another_library_is_added() {
    let w = world();
    let (oak, from) = oak(&w);
    let mut model = Model::new();
    add_sourced(
        &mut model,
        component_oak(&oak),
        Source::new("elsewhere", "component/legs/round", "1"),
    );
    let mut editor = Editor::new();
    let id = editor
        .add_library_material(&mut model, oak.clone(), from.clone())
        .unwrap();
    assert_eq!(model.materials().count(), 2);
    assert_eq!(model.material(id).unwrap().name, format!("{} 2", oak.name));
    assert_eq!(model.source(SourceTarget::Material(id)), Some(&from));
}

#[test]
fn existing_library_material_tries_the_source_first_then_the_look() {
    let w = world();
    let (oak, from) = oak(&w);
    let mut model = Model::new();
    let leg = add_sourced(&mut model, component_oak(&oak), round_leg());
    let mut edited = oak.clone();
    edited.color = [0.0, 0.0, 0.0, 1.0];
    let library = add_sourced(&mut model, edited, from.clone());

    // The material with this exact source, even though it was edited.
    assert_eq!(
        existing_library_material(&model, &oak, &from),
        Some(library)
    );
    // Another version of the item with this look: the component's oak.
    let older = Source::new(&from.library, &from.item, "1");
    assert_eq!(existing_library_material(&model, &oak, &older), Some(leg));
    // Another library: nothing.
    let elsewhere = Source::new("elsewhere", &from.item, &from.version);
    assert_eq!(existing_library_material(&model, &oak, &elsewhere), None);
    // A material without a texture is found only by its source.
    let red = w
        .source
        .fetch_material(&w.entry(Kind::Material, RED))
        .unwrap();
    assert_eq!(
        existing_library_material(&model, &red.material, &red.source),
        None
    );
}
