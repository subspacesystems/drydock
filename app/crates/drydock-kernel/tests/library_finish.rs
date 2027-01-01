// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m22-library-instance-material, kernel part: the material on a library item's one root
//! instance is the item's default finish. See docs/specs/m22-library-instance-material.md.

use drydock_kernel::copy::{CopyError, adopt_finish, extract, import_library_item, insert};
use drydock_kernel::format::{from_text, to_text};
use drydock_kernel::model::*;
use drydock_kernel::paint::{purge_materials, unused_materials};
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec3};

fn material(name: &str, red: f32) -> Material {
    Material {
        name: name.into(),
        color: [red, 0.5, 0.5, 1.0],
        texture: None,
    }
}

/// One triangle in `body`.
fn triangle(model: &mut Model, body: BodyId) {
    let mut edit = ModelEdit::new();
    model
        .edit_geometry(body, &mut edit, |ctx, log| {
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
}

fn define(model: &mut Model, name: &str) -> DefinitionId {
    model.add_definition(
        DefinitionInfo {
            name: name.into(),
            group: false,
        },
        &mut ModelEdit::new(),
    )
}

fn place(model: &mut Model, definition: DefinitionId, material: Option<MaterialId>) {
    model
        .add_instance(
            BodyId::Root,
            Instance {
                definition,
                transform: DMat4::IDENTITY,
                name: String::new(),
                material,
            },
            &mut ModelEdit::new(),
        )
        .unwrap();
}

/// A library item: a definition with one unpainted face and one root instance carrying
/// `finish`.
fn item(finish: Option<Material>) -> Model {
    let mut model = Model::new();
    let finish = finish.map(|m| model.add_material(m, &mut ModelEdit::new()));
    let d = define(&mut model, "Fridge");
    triangle(&mut model, BodyId::Definition(d));
    place(&mut model, d, finish);
    model
}

fn steel_item() -> Model {
    item(Some(material("Stainless", 0.7)))
}

fn import(model: &mut Model, source: &Model, undo: &mut UndoStack) -> DefinitionId {
    import_library_item(model, source, "Fridge", undo, "Import Component").unwrap()
}

fn finish_of(model: &Model, d: DefinitionId) -> Option<&Material> {
    model.finish(d).and_then(|id| model.material(id))
}

#[test]
fn the_root_instances_material_becomes_the_finish() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d = import(&mut model, &steel_item(), &mut undo);
    assert_eq!(finish_of(&model, d), Some(&material("Stainless", 0.7)));
    assert_eq!(model.materials().count(), 1);
    assert_eq!(model.root().instances().count(), 0);
    assert_eq!(undo.undo_count(), 1);

    assert!(undo.undo(&mut model).unwrap().is_some());
    assert_eq!(model.materials().count(), 0);
    assert_eq!(model.definitions().count(), 0);
    assert!(undo.redo(&mut model).unwrap().is_some());
    assert_eq!(finish_of(&model, d), Some(&material("Stainless", 0.7)));
}

#[test]
fn an_unpainted_root_instance_gives_no_finish() {
    let mut model = Model::new();
    let d = import(&mut model, &item(None), &mut UndoStack::new());
    assert_eq!(model.finish(d), None);
    assert_eq!(model.materials().count(), 0);
}

#[test]
fn an_identical_material_is_reused_and_a_name_clash_is_renamed() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let first = import(&mut model, &steel_item(), &mut undo);
    let second = import(&mut model, &steel_item(), &mut undo);
    assert_eq!(model.finish(first), model.finish(second));
    assert_eq!(model.materials().count(), 1);

    let third = import(
        &mut model,
        &item(Some(material("Stainless", 0.2))),
        &mut undo,
    );
    assert_ne!(model.finish(third), model.finish(first));
    assert_eq!(model.materials().count(), 2);
    assert_ne!(finish_of(&model, third).unwrap().name, "Stainless");
}

#[test]
fn a_wrapped_item_gets_no_finish() {
    let mut source = steel_item();
    triangle(&mut source, BodyId::Root);
    let mut model = Model::new();
    let d = import(&mut model, &source, &mut UndoStack::new());
    assert_eq!(model.finish(d), None);
    // The instance inside the wrapper keeps its material, as before.
    let inside = model.body(BodyId::Definition(d)).unwrap();
    assert!(inside.instances().all(|(_, i)| i.material.is_some()));
}

#[test]
fn an_empty_item_with_a_finish_changes_nothing() {
    let mut source = Model::new();
    let steel = source.add_material(material("Stainless", 0.7), &mut ModelEdit::new());
    let d = define(&mut source, "Nothing");
    place(&mut source, d, Some(steel));
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let result = import_library_item(&mut model, &source, "X", &mut undo, "Import");
    assert_eq!(result, Err(CopyError::Empty));
    assert_eq!(model.materials().count(), 0);
    assert_eq!(undo.undo_count(), 0);
}

#[test]
fn set_finish_checks_its_ids_and_logs_only_changes() {
    let mut model = Model::new();
    let d = define(&mut model, "A");
    let m = model.add_material(material("M", 0.1), &mut ModelEdit::new());
    let mut log = ModelEdit::new();
    assert_eq!(
        model.set_finish(DefinitionId(99), Some(m), &mut log),
        Err(ModelError::MissingDefinition(DefinitionId(99)))
    );
    assert_eq!(
        model.set_finish(d, Some(MaterialId(99)), &mut log),
        Err(ModelError::MissingMaterial(MaterialId(99)))
    );
    model.set_finish(d, None, &mut log).unwrap();
    assert!(log.records.is_empty());
    model.set_finish(d, Some(m), &mut log).unwrap();
    model.set_finish(d, Some(m), &mut log).unwrap();
    assert_eq!(log.records.len(), 1);
    model.apply_edit(&log.inverse()).unwrap();
    assert_eq!(model.finish(d), None);
}

#[test]
fn a_finish_keeps_its_material_until_the_definition_goes() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let m = model.add_material(material("M", 0.1), &mut ModelEdit::new());
    let d = define(&mut model, "A");
    model.set_finish(d, Some(m), &mut ModelEdit::new()).unwrap();
    assert_eq!(unused_materials(&model), vec![]);
    assert_eq!(
        purge_materials(&mut model, &mut undo, "Purge").unwrap(),
        vec![]
    );
    assert!(model.remove_material(m, &mut ModelEdit::new()).is_err());
    assert_eq!(model.finish(d), Some(m));

    let mut log = ModelEdit::new();
    model.remove_definition(d, &mut log).unwrap();
    assert_eq!(unused_materials(&model), vec![m]);
    model.apply_edit(&log.inverse()).unwrap();
    assert_eq!(model.finish(d), Some(m));
}

#[test]
fn the_finish_is_saved_as_a_version_13_record() {
    let mut model = Model::new();
    let d = import(&mut model, &steel_item(), &mut UndoStack::new());
    let text = to_text(&model).unwrap();
    assert!(text.starts_with("drydock-model 13\n"), "{text}");
    let record = format!("\nfinish {} {}\n", d.0, model.finish(d).unwrap().0);
    assert!(text.contains(&record), "{text}");
    let read = from_text(&text).unwrap();
    assert_eq!(finish_of(&read, d), Some(&material("Stainless", 0.7)));
    assert_eq!(to_text(&read).unwrap(), text);

    // A model without a finish is written as before.
    let mut plain = Model::new();
    import(&mut plain, &item(None), &mut UndoStack::new());
    assert!(to_text(&plain).unwrap().starts_with("drydock-model 1\n"));

    // Twice, an unknown id, and an older version are refused.
    let twice = text.replacen(&record, &format!("{record}{}", &record[1..]), 1);
    assert!(from_text(&twice).is_err());
    let unknown = text.replacen(&record, &format!("\nfinish {} 99\n", d.0), 1);
    assert!(from_text(&unknown).is_err());
    let older = text.replacen("drydock-model 13", "drydock-model 12", 1);
    assert!(from_text(&older).is_err());
}

#[test]
fn copying_to_another_model_takes_the_finish_along() {
    let mut first = Model::new();
    let mut undo = UndoStack::new();
    let d = import(&mut first, &steel_item(), &mut undo);
    // A repainted instance still leaves the definition its finish.
    let other = first.add_material(material("Red", 0.9), &mut ModelEdit::new());
    place(&mut first, d, Some(other));
    let ids: Vec<Entity> = first
        .root()
        .instances()
        .map(|(id, _)| Entity::Instance(id))
        .collect();
    let clipboard = extract(&first, BodyId::Root, &ids).unwrap();

    let mut second = Model::new();
    let mut undo = UndoStack::new();
    insert(
        &mut second,
        BodyId::Root,
        &clipboard,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    )
    .unwrap();
    let (pasted, _) = second.definitions().next().unwrap();
    assert_eq!(
        finish_of(&second, pasted),
        Some(&material("Stainless", 0.7))
    );
    let (_, instance) = second.root().instances().next().unwrap();
    assert_eq!(
        second.material(instance.material.unwrap()).unwrap().name,
        "Red"
    );

    // Pasting back into the model it came from reuses the definition.
    insert(
        &mut first,
        BodyId::Root,
        &clipboard,
        DMat4::IDENTITY,
        &mut UndoStack::new(),
        "Paste",
    )
    .unwrap();
    assert_eq!(first.definitions().count(), 1);
}

#[test]
fn adopt_finish_fills_in_a_missing_finish_only() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let d = import(&mut model, &item(None), &mut undo);

    let mut wrapped = steel_item();
    triangle(&mut wrapped, BodyId::Root);
    for source in [item(None), wrapped] {
        assert_eq!(
            adopt_finish(&mut model, d, &source, &mut undo, "Import Component"),
            Ok(false)
        );
    }
    assert_eq!(undo.undo_count(), 1);
    assert_eq!(model.materials().count(), 0);

    assert_eq!(
        adopt_finish(&mut model, d, &steel_item(), &mut undo, "Import Component"),
        Ok(true)
    );
    assert_eq!(finish_of(&model, d), Some(&material("Stainless", 0.7)));
    assert_eq!(undo.undo_count(), 2);

    let other = item(Some(material("Black", 0.0)));
    assert_eq!(
        adopt_finish(&mut model, d, &other, &mut undo, "Import Component"),
        Ok(false)
    );
    assert_eq!(model.materials().count(), 1);

    assert!(undo.undo(&mut model).unwrap().is_some());
    assert_eq!(model.finish(d), None);
    assert_eq!(model.materials().count(), 0);
}
