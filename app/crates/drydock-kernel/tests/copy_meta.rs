// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Copies of definitions and materials keep their source and attributes
//! (`docs/specs/m14-copy-source-attr.md`).

use std::collections::{BTreeMap, BTreeSet};

use drydock_kernel::copy::{CopyError, copy_selection, extract, import_component, insert};
use drydock_kernel::format::{from_text, to_text};
use drydock_kernel::meta::*;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec3};
use proptest::prelude::*;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn translate(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v(x, y, z))
}

/// A unit cube at `at` in `body` (normals out); returns its six faces.
fn cube_in(model: &mut Model, body: BodyId, at: DVec3) -> Vec<FaceId> {
    let mut points = Vec::new();
    for z in [0.0, 1.0] {
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            points.push(at + v(x, y, z));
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
            let mut out = Vec::new();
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
                let face = Face {
                    outer: Loop { uses },
                    inner: vec![],
                };
                out.push(ctx.insert_face(face, log).unwrap());
            }
            out
        })
        .unwrap()
}

fn definition(model: &mut Model, name: &str, group: bool) -> DefinitionId {
    let mut edit = ModelEdit::new();
    model.add_definition(
        DefinitionInfo {
            name: name.into(),
            group,
        },
        &mut edit,
    )
}

/// A unit cube definition; returns it and its faces.
fn cube_definition(model: &mut Model, name: &str, group: bool) -> (DefinitionId, Vec<FaceId>) {
    let d = definition(model, name, group);
    let faces = cube_in(model, BodyId::Definition(d), DVec3::ZERO);
    (d, faces)
}

fn place(model: &mut Model, body: BodyId, d: DefinitionId, m: DMat4) -> InstanceId {
    let mut edit = ModelEdit::new();
    model
        .add_instance(
            body,
            Instance {
                definition: d,
                transform: m,
                name: String::new(),
                material: None,
            },
            &mut edit,
        )
        .unwrap()
}

fn material(model: &mut Model, name: &str, color: [f32; 4]) -> MaterialId {
    let mut edit = ModelEdit::new();
    model.add_material(Material::new(name, color), &mut edit)
}

const OAK: [f32; 4] = [0.7, 0.5, 0.3, 1.0];
const PINE: [f32; 4] = [0.9, 0.8, 0.5, 1.0];
const WALNUT: [f32; 4] = [0.3, 0.2, 0.1, 1.0];

fn paint(model: &mut Model, body: BodyId, face: FaceId, m: MaterialId) {
    let mut edit = ModelEdit::new();
    let materials = FaceMaterials {
        front: Some(m),
        ..FaceMaterials::default()
    };
    model
        .set_face_materials(body, face, materials, &mut edit)
        .unwrap();
}

fn src(item: &str) -> Source {
    Source::new("official", item, "3")
}

fn text(s: &str) -> AttrValue {
    AttrValue::Text(s.into())
}

fn give_source(model: &mut Model, target: SourceTarget, source: Source) {
    let mut edit = ModelEdit::new();
    model.set_source(target, Some(source), &mut edit).unwrap();
}

fn give_attr(model: &mut Model, d: DefinitionId, key: &str, value: AttrValue) {
    let mut edit = ModelEdit::new();
    model.set_attr(d, key, value, &mut edit).unwrap();
}

fn def_source(model: &Model, d: DefinitionId) -> Option<Source> {
    model.source(SourceTarget::Definition(d)).cloned()
}

fn mat_source(model: &Model, m: MaterialId) -> Option<Source> {
    model.source(SourceTarget::Material(m)).cloned()
}

fn attrs_of(model: &Model, d: DefinitionId) -> Vec<(String, AttrValue)> {
    model
        .attrs(d)
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

fn def_named(model: &Model, name: &str) -> DefinitionId {
    model
        .definitions()
        .find(|(_, info)| info.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?}"))
        .0
}

fn mat_named(model: &Model, name: &str) -> MaterialId {
    model
        .materials()
        .find(|(_, m)| m.name == name)
        .unwrap_or_else(|| panic!("no material named {name:?}"))
        .0
}

fn leg_attrs() -> Vec<(String, AttrValue)> {
    vec![
        ("finish".to_string(), text("oil")),
        ("shop.length".to_string(), AttrValue::Length(0.72)),
        ("turned".to_string(), AttrValue::Bool(true)),
    ]
}

/// A table: an "Oak" material from the library, a "leg" component from the library with
/// attributes and one face painted Oak, a "table" component (attributes, no source) holding
/// two legs, placed once in the root; also an unplaced "spare" with a source.
struct Table {
    model: Model,
    oak: MaterialId,
    leg: DefinitionId,
    table: DefinitionId,
    spare: DefinitionId,
    instance: InstanceId,
}

fn table() -> Table {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak", OAK);
    give_source(&mut model, SourceTarget::Material(oak), src("mat-oak"));
    let (leg, faces) = cube_definition(&mut model, "leg", false);
    paint(&mut model, BodyId::Definition(leg), faces[1], oak);
    give_source(&mut model, SourceTarget::Definition(leg), src("leg-42"));
    for (k, value) in leg_attrs() {
        give_attr(&mut model, leg, &k, value);
    }
    let table = definition(&mut model, "table", false);
    place(&mut model, BodyId::Definition(table), leg, DMat4::IDENTITY);
    place(
        &mut model,
        BodyId::Definition(table),
        leg,
        translate(3.0, 0.0, 0.0),
    );
    give_attr(&mut model, table, "shop.client", text("Ada"));
    let (spare, _) = cube_definition(&mut model, "spare", false);
    give_source(&mut model, SourceTarget::Definition(spare), src("spare-1"));
    let instance = place(&mut model, BodyId::Root, table, DMat4::IDENTITY);
    Table {
        model,
        oak,
        leg,
        table,
        spare,
        instance,
    }
}

/// The leg, table and Oak of `model` (found by name) carry exactly the table's meta.
fn assert_table_meta(model: &Model, leg: &str, table: &str, oak: &str) {
    let leg = def_named(model, leg);
    let table = def_named(model, table);
    let oak = mat_named(model, oak);
    assert_eq!(def_source(model, leg), Some(src("leg-42")));
    assert_eq!(attrs_of(model, leg), leg_attrs());
    assert_eq!(def_source(model, table), None);
    assert_eq!(
        attrs_of(model, table),
        vec![("shop.client".to_string(), text("Ada"))]
    );
    assert_eq!(mat_source(model, oak), Some(src("mat-oak")));
}

// ---- the clipboard ----

#[test]
fn extract_keeps_the_meta_of_every_reached_definition_and_material() {
    let t = table();
    let before = t.model.clone();
    let clip = extract(&t.model, BodyId::Root, &[Entity::Instance(t.instance)]).unwrap();
    assert_eq!(t.model, before);
    let c = clip.model();
    // Same ids as the source model.
    assert_eq!(def_source(c, t.leg), Some(src("leg-42")));
    assert_eq!(attrs_of(c, t.leg), leg_attrs());
    assert_eq!(
        attrs_of(c, t.table),
        vec![("shop.client".to_string(), text("Ada"))]
    );
    assert_eq!(mat_source(c, t.oak), Some(src("mat-oak")));
    // Only what the selection reaches: the unplaced spare's source stays behind.
    assert!(c.definition(t.spare).is_none());
    let targets: Vec<SourceTarget> = c.sources().map(|(target, _)| target).collect();
    assert_eq!(
        targets,
        vec![
            SourceTarget::Definition(t.leg),
            SourceTarget::Material(t.oak)
        ]
    );
}

#[test]
fn extract_of_painted_geometry_keeps_the_material_source() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak", OAK);
    give_source(&mut model, SourceTarget::Material(oak), src("mat-oak"));
    let faces = cube_in(&mut model, BodyId::Root, DVec3::ZERO);
    paint(&mut model, BodyId::Root, faces[0], oak);
    let clip = extract(&model, BodyId::Root, &[Entity::Face(faces[0])]).unwrap();
    assert_eq!(mat_source(clip.model(), oak), Some(src("mat-oak")));
    assert_eq!(clip.model().sources().count(), 1);
}

// ---- paste ----

#[test]
fn paste_into_another_model_keeps_sources_and_attributes() {
    let t = table();
    let clip = extract(&t.model, BodyId::Root, &[Entity::Instance(t.instance)]).unwrap();
    let mut target = Model::new();
    let mut undo = UndoStack::new();
    insert(
        &mut target,
        BodyId::Root,
        &clip,
        translate(0.0, 0.0, 1.0),
        &mut undo,
        "Paste",
    )
    .unwrap();
    assert_eq!(target.validate(), vec![]);
    assert_table_meta(&target, "leg", "table", "Oak");
    assert_eq!(target.sources().count(), 2);
}

#[test]
fn paste_into_the_same_model_shares_definitions_and_materials_with_the_same_meta() {
    let mut t = table();
    let mut undo = UndoStack::new();
    let out = copy_selection(
        &mut t.model,
        BodyId::Root,
        &[Entity::Instance(t.instance)],
        translate(5.0, 0.0, 0.0),
        &mut undo,
        "Copy",
    )
    .unwrap();
    let Entity::Instance(new) = out[0] else {
        unreachable!()
    };
    assert_eq!(t.model.root().instance(new).unwrap().definition, t.table);
    assert_eq!(t.model.definitions().count(), 3);
    assert_eq!(t.model.materials().count(), 1);
    assert_eq!(t.model.sources().count(), 3);
    assert_table_meta(&t.model, "leg", "table", "Oak");
}

#[test]
fn a_copied_group_keeps_its_source_and_attributes() {
    let mut model = Model::new();
    let (g, _) = cube_definition(&mut model, "Drawer", true);
    give_source(&mut model, SourceTarget::Definition(g), src("drawer-7"));
    give_attr(&mut model, g, "slides", AttrValue::Number(2.0));
    let inst = place(&mut model, BodyId::Root, g, DMat4::IDENTITY);
    let mut undo = UndoStack::new();
    let out = copy_selection(
        &mut model,
        BodyId::Root,
        &[Entity::Instance(inst)],
        translate(2.0, 0.0, 0.0),
        &mut undo,
        "Copy",
    )
    .unwrap();
    let Entity::Instance(new) = out[0] else {
        unreachable!()
    };
    let g2 = model.root().instance(new).unwrap().definition;
    assert_ne!(g2, g);
    assert_eq!(model.definition(g2).unwrap().name, "Drawer 2");
    assert_eq!(def_source(&model, g2), Some(src("drawer-7")));
    assert_eq!(
        attrs_of(&model, g2),
        vec![("slides".to_string(), AttrValue::Number(2.0))]
    );
    // The original is untouched.
    assert_eq!(def_source(&model, g), Some(src("drawer-7")));
    assert_eq!(attrs_of(&model, g).len(), 1);
}

#[test]
fn paste_after_the_attributes_changed_brings_its_own_copy() {
    let mut model = Model::new();
    let (d, _) = cube_definition(&mut model, "box", false);
    give_source(&mut model, SourceTarget::Definition(d), src("box-1"));
    give_attr(&mut model, d, "finish", text("oil"));
    let inst = place(&mut model, BodyId::Root, d, DMat4::IDENTITY);
    let clip = extract(&model, BodyId::Root, &[Entity::Instance(inst)]).unwrap();
    // Change the attribute after copying.
    give_attr(&mut model, d, "finish", text("wax"));
    let mut undo = UndoStack::new();
    let out = insert(
        &mut model,
        BodyId::Root,
        &clip,
        translate(4.0, 0.0, 0.0),
        &mut undo,
        "Paste",
    )
    .unwrap();
    let Entity::Instance(new) = out[0] else {
        unreachable!()
    };
    let d2 = model.root().instance(new).unwrap().definition;
    assert_ne!(d2, d);
    assert_eq!(model.definition(d2).unwrap().name, "box 2");
    assert_eq!(def_source(&model, d2), Some(src("box-1")));
    assert_eq!(
        attrs_of(&model, d2),
        vec![("finish".to_string(), text("oil"))]
    );
    assert_eq!(
        attrs_of(&model, d),
        vec![("finish".to_string(), text("wax"))]
    );
}

#[test]
fn paste_after_the_source_was_removed_brings_its_own_copy() {
    let mut model = Model::new();
    let (d, _) = cube_definition(&mut model, "box", false);
    give_source(&mut model, SourceTarget::Definition(d), src("box-1"));
    let inst = place(&mut model, BodyId::Root, d, DMat4::IDENTITY);
    let clip = extract(&model, BodyId::Root, &[Entity::Instance(inst)]).unwrap();
    let mut edit = ModelEdit::new();
    model
        .set_source(SourceTarget::Definition(d), None, &mut edit)
        .unwrap();
    let mut undo = UndoStack::new();
    let out = insert(
        &mut model,
        BodyId::Root,
        &clip,
        translate(4.0, 0.0, 0.0),
        &mut undo,
        "Paste",
    )
    .unwrap();
    let Entity::Instance(new) = out[0] else {
        unreachable!()
    };
    let d2 = model.root().instance(new).unwrap().definition;
    assert_ne!(d2, d);
    assert_eq!(def_source(&model, d2), Some(src("box-1")));
    assert_eq!(def_source(&model, d), None);
}

#[test]
fn an_identical_definition_is_reused_only_when_its_meta_matches_too() {
    // Source and target build "box" the same way, so id, info and body are equal.
    let mut source = Model::new();
    let (d, _) = cube_definition(&mut source, "box", false);
    give_source(&mut source, SourceTarget::Definition(d), src("box-1"));
    give_attr(&mut source, d, "finish", text("oil"));
    let inst = place(&mut source, BodyId::Root, d, DMat4::IDENTITY);
    let clip = extract(&source, BodyId::Root, &[Entity::Instance(inst)]).unwrap();

    // Target without the meta: a copy of its own, so the attributes aren't lost.
    let mut bare = Model::new();
    let (bd, _) = cube_definition(&mut bare, "box", false);
    assert_eq!(bd, d);
    let mut undo = UndoStack::new();
    let out = insert(
        &mut bare,
        BodyId::Root,
        &clip,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    )
    .unwrap();
    let Entity::Instance(new) = out[0] else {
        unreachable!()
    };
    let d2 = bare.root().instance(new).unwrap().definition;
    assert_ne!(d2, bd);
    assert_eq!(bare.definition(d2).unwrap().name, "box 2");
    assert_eq!(def_source(&bare, d2), Some(src("box-1")));
    assert_eq!(
        attrs_of(&bare, d2),
        vec![("finish".to_string(), text("oil"))]
    );
    assert_eq!(def_source(&bare, bd), None);
    assert_eq!(attrs_of(&bare, bd), vec![]);

    // Target with the same meta: shared.
    let mut same = Model::new();
    let (sd, _) = cube_definition(&mut same, "box", false);
    give_source(&mut same, SourceTarget::Definition(sd), src("box-1"));
    give_attr(&mut same, sd, "finish", text("oil"));
    let out = insert(
        &mut same,
        BodyId::Root,
        &clip,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    )
    .unwrap();
    let Entity::Instance(new) = out[0] else {
        unreachable!()
    };
    assert_eq!(same.root().instance(new).unwrap().definition, sd);
    assert_eq!(same.definitions().count(), 1);
}

#[test]
fn materials_match_only_with_the_same_source() {
    let mut source = Model::new();
    let oak = material(&mut source, "Oak", OAK);
    let pine = material(&mut source, "Pine", PINE);
    let walnut = material(&mut source, "Walnut", WALNUT);
    give_source(&mut source, SourceTarget::Material(oak), src("mat-oak"));
    give_source(
        &mut source,
        SourceTarget::Material(walnut),
        src("mat-walnut"),
    );
    let faces = cube_in(&mut source, BodyId::Root, DVec3::ZERO);
    paint(&mut source, BodyId::Root, faces[0], oak);
    paint(&mut source, BodyId::Root, faces[1], pine);
    paint(&mut source, BodyId::Root, faces[2], walnut);
    let clip = extract(
        &source,
        BodyId::Root,
        &faces.iter().map(|&f| Entity::Face(f)).collect::<Vec<_>>(),
    )
    .unwrap();

    let mut target = Model::new();
    // Oak's id and value, but no source.
    let t_oak = material(&mut target, "Oak", OAK);
    assert_eq!(t_oak, oak);
    material(&mut target, "filler 1", [0.0; 4]);
    material(&mut target, "filler 2", [0.1; 4]);
    // Pine's value with a source the clipboard's Pine doesn't have.
    let t_pine = material(&mut target, "Pine", PINE);
    give_source(&mut target, SourceTarget::Material(t_pine), src("mat-pine"));
    // Walnut's value and source under another id.
    let t_walnut = material(&mut target, "Walnut", WALNUT);
    give_source(
        &mut target,
        SourceTarget::Material(t_walnut),
        src("mat-walnut"),
    );

    let mut undo = UndoStack::new();
    insert(
        &mut target,
        BodyId::Root,
        &clip,
        translate(0.0, 5.0, 0.0),
        &mut undo,
        "Paste",
    )
    .unwrap();
    assert_eq!(target.materials().count(), 7);
    let oak2 = mat_named(&target, "Oak 2");
    assert_eq!(target.material(oak2).unwrap().color, OAK);
    assert_eq!(mat_source(&target, oak2), Some(src("mat-oak")));
    assert_eq!(mat_source(&target, t_oak), None);
    let pine2 = mat_named(&target, "Pine 2");
    assert_eq!(mat_source(&target, pine2), None);
    assert_eq!(mat_source(&target, t_pine), Some(src("mat-pine")));
    // Every pasted face uses one of the pasted-to materials; Walnut maps to the target's.
    let used: BTreeSet<MaterialId> = target
        .root()
        .geometry()
        .faces()
        .filter_map(|(f, _)| target.root().face_materials(f).front)
        .collect();
    assert_eq!(used, BTreeSet::from([oak2, pine2, t_walnut]));
}

#[test]
fn undo_and_redo_of_a_paste_restore_the_meta_exactly() {
    let t = table();
    let clip = extract(&t.model, BodyId::Root, &[Entity::Instance(t.instance)]).unwrap();
    let mut target = Model::new();
    material(&mut target, "Oak", OAK);
    let before = target.clone();
    let mut undo = UndoStack::new();
    insert(
        &mut target,
        BodyId::Root,
        &clip,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    )
    .unwrap();
    let after = target.clone();
    assert_eq!(target.sources().count(), 2);
    assert_eq!(undo.undo_count(), 1);
    undo.undo(&mut target).unwrap();
    assert_eq!(target, before);
    assert_eq!(target.sources().count(), 0);
    undo.redo(&mut target).unwrap();
    assert_eq!(target, after);
}

#[test]
fn a_refused_paste_leaves_no_meta_behind() {
    // Pasting a sourced group and an instance of `d` into `d` itself: the group's copy (with
    // its meta) is made first, then the instance of `d` is refused as a cycle.
    let mut model = Model::new();
    let (g, _) = cube_definition(&mut model, "Drawer", true);
    give_source(&mut model, SourceTarget::Definition(g), src("drawer-7"));
    give_attr(&mut model, g, "slides", AttrValue::Number(2.0));
    let (d, _) = cube_definition(&mut model, "box", false);
    let gi = place(&mut model, BodyId::Root, g, DMat4::IDENTITY);
    let di = place(&mut model, BodyId::Root, d, translate(3.0, 0.0, 0.0));
    let clip = extract(
        &model,
        BodyId::Root,
        &[Entity::Instance(gi), Entity::Instance(di)],
    )
    .unwrap();
    let before = model.clone();
    let mut undo = UndoStack::new();
    let result = insert(
        &mut model,
        BodyId::Definition(d),
        &clip,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    );
    assert!(matches!(result, Err(CopyError::Model(_))), "{result:?}");
    assert_eq!(model, before);
    assert_eq!(undo.undo_count(), 0);
}

// ---- component import ----

#[test]
fn import_component_keeps_sources_and_attributes() {
    let t = table();
    let mut target = Model::new();
    let mut undo = UndoStack::new();
    let before = target.clone();
    let c = import_component(&mut target, &t.model, "Dining", &mut undo, "Import").unwrap();
    assert_table_meta(&target, "leg", "table", "Oak");
    // The new component made from the file's root has no meta of its own.
    assert_eq!(target.definition(c).unwrap().name, "Dining");
    assert_eq!(def_source(&target, c), None);
    assert_eq!(attrs_of(&target, c), vec![]);
    // Unreached definitions don't come along.
    assert_eq!(target.definitions().count(), 3);
    assert_eq!(target.sources().count(), 2);
    let after = target.clone();
    undo.undo(&mut target).unwrap();
    assert_eq!(target, before);
    undo.redo(&mut target).unwrap();
    assert_eq!(target, after);
}

#[test]
fn import_component_from_a_saved_file_keeps_sources_and_attributes() {
    let t = table();
    let loaded = from_text(&to_text(&t.model).unwrap()).unwrap();
    let mut target = Model::new();
    let mut undo = UndoStack::new();
    import_component(&mut target, &loaded, "Dining", &mut undo, "Import").unwrap();
    assert_table_meta(&target, "leg", "table", "Oak");
    let reloaded = from_text(&to_text(&target).unwrap()).unwrap();
    assert_table_meta(&reloaded, "leg", "table", "Oak");
}

#[test]
fn import_component_matches_materials_by_value_and_source() {
    let t = table();
    let mut target = Model::new();
    // Oak's value under Oak's id, but no source: the import brings its own Oak.
    let t_oak = material(&mut target, "Oak", OAK);
    assert_eq!(t_oak, t.oak);
    let mut undo = UndoStack::new();
    import_component(&mut target, &t.model, "Dining", &mut undo, "Import").unwrap();
    assert_eq!(target.materials().count(), 2);
    assert_eq!(mat_source(&target, t_oak), None);
    assert_table_meta(&target, "leg", "table", "Oak 2");
}

#[test]
fn import_into_a_model_with_the_same_definition_names_keeps_meta_on_the_copies() {
    let t = table();
    let mut target = t.model.clone();
    let mut undo = UndoStack::new();
    import_component(&mut target, &t.model, "Dining", &mut undo, "Import").unwrap();
    // Imports always copy definitions: "leg 2" and "table 2" carry the meta as well.
    assert_table_meta(&target, "leg", "table", "Oak");
    assert_table_meta(&target, "leg 2", "table 2", "Oak");
    // Oak is equal with the same source and id: shared.
    assert_eq!(target.materials().count(), 1);
}

// ---- edits keep the source ----

#[test]
fn an_edited_definition_stays_from_its_source() {
    let mut t = table();
    // Draw into the leg, paint another face, rename nothing: the meta stays.
    cube_in(&mut t.model, BodyId::Definition(t.leg), v(5.0, 0.0, 0.0));
    let face = t
        .model
        .body(BodyId::Definition(t.leg))
        .unwrap()
        .geometry()
        .faces()
        .map(|(f, _)| f)
        .last()
        .unwrap();
    paint(&mut t.model, BodyId::Definition(t.leg), face, t.oak);
    assert_table_meta(&t.model, "leg", "table", "Oak");
    // A copy of the edited leg is still from the same library item.
    let clip = extract(&t.model, BodyId::Root, &[Entity::Instance(t.instance)]).unwrap();
    let mut target = Model::new();
    let mut undo = UndoStack::new();
    insert(
        &mut target,
        BodyId::Root,
        &clip,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    )
    .unwrap();
    assert_table_meta(&target, "leg", "table", "Oak");
}

// ---- property: copy, then save and load ----

#[derive(Clone, Debug)]
struct DefPlan {
    group: bool,
    source: Option<u8>,
    attrs: Vec<(u8, AttrValue)>,
    paint: Option<usize>,
    children: Vec<usize>,
}

#[derive(Clone, Debug)]
struct Plan {
    materials: Vec<(Option<u8>, u8)>,
    defs: Vec<DefPlan>,
    placed: Vec<bool>,
}

fn attr_value() -> impl Strategy<Value = AttrValue> {
    prop_oneof![
        "[a-z \"\\\\]{0,8}".prop_map(AttrValue::Text),
        (-1.0e6..1.0e6f64).prop_map(AttrValue::Number),
        (0.0..10.0f64).prop_map(AttrValue::Length),
        any::<bool>().prop_map(AttrValue::Bool),
    ]
}

fn def_plan() -> impl Strategy<Value = DefPlan> {
    (
        any::<bool>(),
        prop::option::of(0u8..3),
        prop::collection::vec((0u8..4, attr_value()), 0..4),
        prop::option::of(0usize..4),
        prop::collection::vec(0usize..4, 0..3),
    )
        .prop_map(|(group, source, attrs, paint, children)| DefPlan {
            group,
            source,
            attrs,
            paint,
            children,
        })
}

fn plan() -> impl Strategy<Value = Plan> {
    (
        prop::collection::vec((prop::option::of(0u8..3), 0u8..8), 0..4),
        prop::collection::vec(def_plan(), 1..5),
        prop::collection::vec(any::<bool>(), 5),
    )
        .prop_map(|(materials, defs, placed)| Plan {
            materials,
            defs,
            placed,
        })
}

const KEYS: [&str; 4] = ["finish", "shop.grade", "board.rip-width", "x_1"];

/// Build the plan: materials `m0..`, definitions `d0..` (cubes; groups only in the root,
/// children only earlier components), the last definition always placed.
fn build(plan: &Plan) -> (Model, Vec<InstanceId>) {
    let mut model = Model::new();
    let mut mats = Vec::new();
    for (i, (source, shade)) in plan.materials.iter().enumerate() {
        let c = f32::from(*shade) / 8.0;
        let m = material(&mut model, &format!("m{i}"), [c, 0.5, 1.0 - c, 1.0]);
        if let Some(s) = source {
            give_source(
                &mut model,
                SourceTarget::Material(m),
                src(&format!("mat-{s}")),
            );
        }
        mats.push(m);
    }
    let mut defs: Vec<DefinitionId> = Vec::new();
    for (i, p) in plan.defs.iter().enumerate() {
        let (d, faces) = cube_definition(&mut model, &format!("d{i}"), p.group);
        if let (Some(k), false) = (p.paint, mats.is_empty()) {
            paint(
                &mut model,
                BodyId::Definition(d),
                faces[k % 6],
                mats[k % mats.len()],
            );
        }
        if let Some(s) = p.source {
            give_source(
                &mut model,
                SourceTarget::Definition(d),
                src(&format!("item-{s}")),
            );
        }
        for (k, value) in &p.attrs {
            give_attr(&mut model, d, KEYS[usize::from(*k)], value.clone());
        }
        for (n, &child) in p.children.iter().enumerate() {
            if child < i && !plan.defs[child].group {
                place(
                    &mut model,
                    BodyId::Definition(d),
                    defs[child],
                    translate(2.0 * (n as f64 + 1.0), 0.0, 0.0),
                );
            }
        }
        defs.push(d);
    }
    let mut roots = Vec::new();
    let last = plan.defs.len() - 1;
    for (i, &d) in defs.iter().enumerate() {
        if plan.placed[i] || i == last {
            roots.push(place(
                &mut model,
                BodyId::Root,
                d,
                translate(0.0, 3.0 * i as f64, 0.0),
            ));
        }
    }
    (model, roots)
}

/// Every definition and material of `copy` named like one in `original` has its meta; and
/// `copy` has no other sources.
fn assert_meta_carried(original: &Model, copy: &Model) {
    let mut expected_sources = 0;
    for (cd, info) in copy.definitions() {
        let Some((od, _)) = original.definitions().find(|(_, o)| o.name == info.name) else {
            continue;
        };
        assert_eq!(
            def_source(copy, cd),
            def_source(original, od),
            "{}",
            info.name
        );
        assert_eq!(attrs_of(copy, cd), attrs_of(original, od), "{}", info.name);
        expected_sources += usize::from(def_source(original, od).is_some());
    }
    for (cm, m) in copy.materials() {
        let om = mat_named(original, &m.name);
        assert_eq!(mat_source(copy, cm), mat_source(original, om), "{}", m.name);
        expected_sources += usize::from(mat_source(original, om).is_some());
    }
    assert_eq!(copy.sources().count(), expected_sources);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn paste_then_save_and_load_keeps_sources_and_attributes(plan in plan()) {
        let (model, roots) = build(&plan);
        let selection: Vec<Entity> = roots.iter().map(|&i| Entity::Instance(i)).collect();
        let clip = extract(&model, BodyId::Root, &selection).unwrap();
        let mut target = Model::new();
        let mut undo = UndoStack::new();
        insert(&mut target, BodyId::Root, &clip, DMat4::IDENTITY, &mut undo, "Paste").unwrap();
        assert_meta_carried(&model, &target);
        let loaded = from_text(&to_text(&target).unwrap()).unwrap();
        assert_meta_carried(&model, &loaded);
        prop_assert_eq!(loaded.sources().count(), target.sources().count());
    }

    #[test]
    fn import_then_save_and_load_keeps_sources_and_attributes(plan in plan()) {
        let (model, _) = build(&plan);
        let mut target = Model::new();
        let mut undo = UndoStack::new();
        let c = import_component(&mut target, &model, "Imported", &mut undo, "Import").unwrap();
        prop_assert_eq!(def_source(&target, c), None);
        prop_assert_eq!(attrs_of(&target, c), vec![]);
        assert_meta_carried(&model, &target);
        let loaded = from_text(&to_text(&target).unwrap()).unwrap();
        assert_meta_carried(&model, &loaded);
    }

    #[test]
    fn copy_in_place_then_undo_restores_exactly(plan in plan()) {
        let (mut model, roots) = build(&plan);
        let selection: Vec<Entity> = roots.iter().map(|&i| Entity::Instance(i)).collect();
        let before = model.clone();
        let mut undo = UndoStack::new();
        copy_selection(&mut model, BodyId::Root, &selection, translate(0.0, 0.0, 5.0), &mut undo, "Copy")
            .unwrap();
        // Every copy of a group carries the original group's meta.
        for (d, info) in model.definitions() {
            if before.definition(d).is_none() {
                let base = info.name.rsplit_once(' ').map_or(info.name.as_str(), |(b, _)| b);
                let od = def_named(&before, base);
                prop_assert_eq!(def_source(&model, d), def_source(&before, od));
                prop_assert_eq!(attrs_of(&model, d), attrs_of(&before, od));
            }
        }
        let after = model.clone();
        undo.undo(&mut model).unwrap();
        prop_assert_eq!(&model, &before);
        undo.redo(&mut model).unwrap();
        prop_assert_eq!(&model, &after);
    }
}
