// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-insert-unwrap, kernel part: a library component's model whose root is one
//! instance of the item's definition imports as that definition itself.
//! See docs/specs/m14-library-insert-unwrap.md.

use std::collections::BTreeMap;

use drydock_kernel::copy::{CopyError, import_component, import_library_item, sole_definition};
use drydock_kernel::meta::{AttrValue, Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec3};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn translate(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v(x, y, z))
}

/// A unit cube at the origin of `body` (normals out).
fn cube_in(model: &mut Model, body: BodyId) {
    let mut points = Vec::new();
    for z in [0.0, 1.0] {
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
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

fn define(model: &mut Model, name: &str, group: bool) -> DefinitionId {
    model.add_definition(
        DefinitionInfo {
            name: name.into(),
            group,
        },
        &mut ModelEdit::new(),
    )
}

fn cube_definition(model: &mut Model, name: &str, group: bool) -> DefinitionId {
    let d = define(model, name, group);
    cube_in(model, BodyId::Definition(d));
    d
}

fn place(model: &mut Model, body: BodyId, d: DefinitionId, m: DMat4) -> InstanceId {
    model
        .add_instance(
            body,
            Instance {
                definition: d,
                transform: m,
                name: String::new(),
                material: None,
            },
            &mut ModelEdit::new(),
        )
        .unwrap()
}

/// A library component's model as the protocol describes it: a cube definition `def_name`
/// and one instance of it in the root at `at`.
fn item_model(def_name: &str, at: DMat4) -> (Model, DefinitionId) {
    let mut model = Model::new();
    let d = cube_definition(&mut model, def_name, false);
    place(&mut model, BodyId::Root, d, at);
    (model, d)
}

fn names(model: &Model) -> Vec<String> {
    let mut names: Vec<String> = model.definitions().map(|(_, i)| i.name.clone()).collect();
    names.sort();
    names
}

fn body(model: &Model, d: DefinitionId) -> &Body {
    model.body(BodyId::Definition(d)).expect("definition body")
}

// ---- sole_definition ----

#[test]
fn sole_definition_finds_the_one_component_in_an_empty_root() {
    let (model, d) = item_model("Round leg", DMat4::IDENTITY);
    assert_eq!(sole_definition(&model), Some(d));
    // The instance's transform doesn't matter.
    let (model, d) = item_model("Round leg", translate(5.0, 0.0, 2.0));
    assert_eq!(sole_definition(&model), Some(d));
}

#[test]
fn sole_definition_is_none_for_other_roots() {
    // Empty.
    assert_eq!(sole_definition(&Model::new()), None);

    // Loose faces next to the instance.
    let (mut model, _) = item_model("Round leg", DMat4::IDENTITY);
    cube_in(&mut model, BodyId::Root);
    assert_eq!(sole_definition(&model), None);

    // Only loose geometry.
    let mut model = Model::new();
    cube_in(&mut model, BodyId::Root);
    assert_eq!(sole_definition(&model), None);

    // Two instances of the same definition.
    let (mut model, d) = item_model("Round leg", DMat4::IDENTITY);
    place(&mut model, BodyId::Root, d, translate(2.0, 0.0, 0.0));
    assert_eq!(sole_definition(&model), None);

    // Two instances of different definitions.
    let (mut model, _) = item_model("Round leg", DMat4::IDENTITY);
    let other = cube_definition(&mut model, "Rail", false);
    place(&mut model, BodyId::Root, other, translate(2.0, 0.0, 0.0));
    assert_eq!(sole_definition(&model), None);

    // One instance of a group.
    let mut model = Model::new();
    let g = cube_definition(&mut model, "Box", true);
    place(&mut model, BodyId::Root, g, DMat4::IDENTITY);
    assert_eq!(sole_definition(&model), None);
}

// ---- import_library_item: the unwrapped case ----

#[test]
fn a_lone_instance_imports_as_the_item_definition_itself() {
    let (source, _) = item_model("Round leg", DMat4::IDENTITY);
    let before = source.clone();
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d = import_library_item(
        &mut model,
        &source,
        "Round leg",
        &mut undo,
        "Import Component",
    )
    .unwrap();

    assert_eq!(names(&model), vec!["Round leg".to_string()]);
    let info = model.definition(d).unwrap();
    assert_eq!(info.name, "Round leg");
    assert!(!info.group);
    let b = body(&model, d);
    assert_eq!(b.geometry().face_count(), 6);
    assert_eq!(b.geometry().edge_count(), 12);
    assert_eq!(b.instances().count(), 0);
    // No instance is placed.
    assert_eq!(model.root().instances().count(), 0);
    assert_eq!(undo.undo_count(), 1);
    assert_eq!(undo.undo_label(), Some("Import Component"));
    assert_eq!(source, before);

    undo.undo(&mut model).unwrap();
    assert_eq!(model, Model::new());
}

#[test]
fn the_root_instance_transform_is_not_copied() {
    let (source, _) = item_model("Round leg", translate(5.0, -3.0, 2.0));
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d = import_library_item(
        &mut model,
        &source,
        "Round leg",
        &mut undo,
        "Import Component",
    )
    .unwrap();
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for (_, vertex) in body(&model, d).geometry().vertices() {
        min = min.min(vertex.position);
        max = max.max(vertex.position);
    }
    assert!(min.distance(DVec3::ZERO) < 1e-9, "{min:?}");
    assert!(max.distance(DVec3::ONE) < 1e-9, "{max:?}");
}

#[test]
fn the_title_names_the_definition_and_is_made_unique() {
    // The fetched definition's own name gives way to the title.
    let (source, _) = item_model("leg_v3_final", DMat4::IDENTITY);
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d = import_library_item(
        &mut model,
        &source,
        "Round leg",
        &mut undo,
        "Import Component",
    )
    .unwrap();
    assert_eq!(model.definition(d).unwrap().name, "Round leg");

    // A taken name gets a number, as for any import.
    let d2 = import_library_item(
        &mut model,
        &source,
        "Round leg",
        &mut undo,
        "Import Component",
    )
    .unwrap();
    assert_ne!(d, d2);
    assert_eq!(model.definition(d2).unwrap().name, "Round leg 2");

    // A blank title is "Component".
    let d3 = import_library_item(&mut model, &source, "  ", &mut undo, "Import Component").unwrap();
    assert_eq!(model.definition(d3).unwrap().name, "Component");
}

#[test]
fn the_item_definition_keeps_its_source_and_attributes() {
    let (mut source, item) = item_model("Round leg", DMat4::IDENTITY);
    let mut edit = ModelEdit::new();
    source
        .set_source(
            SourceTarget::Definition(item),
            Some(Source::new("maker", "leg-7", "1")),
            &mut edit,
        )
        .unwrap();
    source
        .set_attr(
            item,
            "wood.species",
            AttrValue::Text("maple".into()),
            &mut edit,
        )
        .unwrap();
    source
        .set_attr(item, "turned", AttrValue::Bool(true), &mut edit)
        .unwrap();
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d = import_library_item(
        &mut model,
        &source,
        "Round leg",
        &mut undo,
        "Import Component",
    )
    .unwrap();
    assert_eq!(
        model.source(SourceTarget::Definition(d)),
        Some(&Source::new("maker", "leg-7", "1"))
    );
    assert_eq!(
        model.attr(d, "wood.species"),
        Some(&AttrValue::Text("maple".into()))
    );
    assert_eq!(model.attr(d, "turned"), Some(&AttrValue::Bool(true)));
    assert_eq!(model.attrs(d).count(), 2);
}

#[test]
fn nested_definitions_come_along() {
    let (mut source, item) = item_model("Stool", DMat4::IDENTITY);
    let dowel = cube_definition(&mut source, "Dowel", false);
    place(
        &mut source,
        BodyId::Definition(item),
        dowel,
        translate(0.0, 0.0, 1.0),
    );
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d =
        import_library_item(&mut model, &source, "Stool", &mut undo, "Import Component").unwrap();
    assert_eq!(
        names(&model),
        vec!["Dowel".to_string(), "Stool".to_string()]
    );
    let b = body(&model, d);
    assert_eq!(b.geometry().face_count(), 6);
    let inner: Vec<&Instance> = b.instances().map(|(_, i)| i).collect();
    assert_eq!(inner.len(), 1);
    assert_ne!(inner[0].definition, d);
    assert_eq!(model.definition(inner[0].definition).unwrap().name, "Dowel");
    assert_eq!(inner[0].transform, translate(0.0, 0.0, 1.0));
    assert_eq!(body(&model, inner[0].definition).geometry().face_count(), 6);
    assert_eq!(undo.undo_count(), 1);
}

#[test]
fn the_item_definition_keeps_its_made_from_stock() {
    let (mut source, item) = item_model("Rail", DMat4::IDENTITY);
    let stock = source
        .add_stock_item(
            StockItem::board("Poplar 1x6", 0.019, 0.14),
            &mut ModelEdit::new(),
        )
        .unwrap();
    source
        .set_made_from(item, Some(stock), &mut ModelEdit::new())
        .unwrap();
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d =
        import_library_item(&mut model, &source, "Rail", &mut undo, "Import Component").unwrap();
    let made = model.made_from(d).expect("made from a stock item");
    let items: Vec<(StockId, &StockItem)> = model.stock_items().collect();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].0, made);
    assert_eq!(items[0].1.name, "Poplar 1x6");
}

#[test]
fn an_empty_item_definition_is_empty() {
    let mut source = Model::new();
    let d = define(&mut source, "Nothing", false);
    place(&mut source, BodyId::Root, d, DMat4::IDENTITY);
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let error = import_library_item(
        &mut model,
        &source,
        "Nothing",
        &mut undo,
        "Import Component",
    )
    .unwrap_err();
    assert!(matches!(error, CopyError::Empty), "{error:?}");
    assert_eq!(model, Model::new());
    assert_eq!(undo.undo_count(), 0);
}

// ---- import_library_item: every other root is import_component ----

fn same_as_import_component(source: &Model) {
    let mut start = Model::new();
    let taken = cube_definition(&mut start, "Round leg", false);
    place(&mut start, BodyId::Root, taken, DMat4::IDENTITY);

    let mut a = start.clone();
    let mut undo_a = UndoStack::new();
    let mut b = start.clone();
    let mut undo_b = UndoStack::new();
    let id_a = import_library_item(&mut a, source, "Round leg", &mut undo_a, "Import Component");
    let id_b = import_component(&mut b, source, "Round leg", &mut undo_b, "Import Component");
    assert_eq!(id_a.ok(), id_b.ok());
    assert_eq!(a, b);
    assert_eq!(undo_a.undo_count(), undo_b.undo_count());
}

#[test]
fn a_root_with_loose_geometry_is_wrapped_as_before() {
    let (mut source, _) = item_model("Round leg", DMat4::IDENTITY);
    cube_in(&mut source, BodyId::Root);
    same_as_import_component(&source);

    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d = import_library_item(
        &mut model,
        &source,
        "Round leg",
        &mut undo,
        "Import Component",
    )
    .unwrap();
    assert_eq!(
        names(&model),
        vec!["Round leg".to_string(), "Round leg 2".to_string()]
    );
    assert_eq!(model.definition(d).unwrap().name, "Round leg");
    assert_eq!(body(&model, d).instances().count(), 1);
    assert_eq!(body(&model, d).geometry().face_count(), 6);
}

#[test]
fn several_instances_or_a_group_are_wrapped_as_before() {
    let (mut two, d) = item_model("Round leg", DMat4::IDENTITY);
    place(&mut two, BodyId::Root, d, translate(2.0, 0.0, 0.0));
    same_as_import_component(&two);

    let mut group = Model::new();
    let g = cube_definition(&mut group, "Box", true);
    place(&mut group, BodyId::Root, g, DMat4::IDENTITY);
    same_as_import_component(&group);

    let mut loose = Model::new();
    cube_in(&mut loose, BodyId::Root);
    same_as_import_component(&loose);

    same_as_import_component(&Model::new());
}
