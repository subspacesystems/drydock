// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `UndoStack::extend_last` (`docs/specs/m14-library-source.md`).

use drydock_kernel::meta::Source;
use drydock_kernel::model::*;
use glam::DVec2;

fn material(name: &str) -> Material {
    Material {
        name: name.into(),
        color: [0.5, 0.5, 0.5, 1.0],
        texture: None,
        stock: Stock::Board,
    }
}

fn source() -> Source {
    Source::new("official", "material/wood/oak", "1")
}

#[test]
fn extend_last_joins_two_edits_into_one_undo_step() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let mut log = ModelEdit::new();
    let id = model.add_material(material("Oak"), &mut log);
    undo.push("Add", log);
    let mut more = ModelEdit::new();
    model
        .set_source(
            drydock_kernel::meta::SourceTarget::Material(id),
            Some(source()),
            &mut more,
        )
        .unwrap();
    assert!(undo.extend_last(more));
    assert_eq!(undo.undo_count(), 1);
    assert_eq!(undo.undo_label(), Some("Add"));

    assert_eq!(undo.undo(&mut model).unwrap().as_deref(), Some("Add"));
    assert!(model.material(id).is_none());
    assert_eq!(model, Model::new());
    undo.redo(&mut model).unwrap();
    assert!(model.material(id).is_some());
    assert_eq!(
        model.source(drydock_kernel::meta::SourceTarget::Material(id)),
        Some(&source())
    );
}

#[test]
fn extend_last_without_a_step_records_nothing() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let mut log = ModelEdit::new();
    model.add_material(material("Oak"), &mut log);
    assert!(!undo.extend_last(log));
    assert_eq!(undo.undo_count(), 0);
    assert_eq!(undo.state(), 0);
}

#[test]
fn an_empty_extension_changes_nothing() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let mut log = ModelEdit::new();
    model.add_material(material("Oak"), &mut log);
    undo.push("Add", log);
    let state = undo.state();
    assert!(undo.extend_last(ModelEdit::new()));
    assert_eq!(undo.state(), state);
    assert_eq!(undo.undo_count(), 1);
}

#[test]
fn extending_clears_redo_and_gives_a_new_state() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    let mut a = ModelEdit::new();
    model.add_material(material("Oak"), &mut a);
    undo.push("A", a);
    let mut b = ModelEdit::new();
    model.add_material(material("Pine"), &mut b);
    undo.push("B", b);
    undo.undo(&mut model).unwrap();
    assert_eq!(undo.redo_count(), 1);
    let before = undo.state();

    let mut c = ModelEdit::new();
    let id = model.materials().next().unwrap().0;
    let mut changed = material("Oak 2");
    changed.texture = Some(Texture::new("x.png", DVec2::ONE));
    let from = model.material(id).unwrap().clone();
    model
        .apply(&ModelRecord::SetMaterial {
            id,
            from: from.clone(),
            to: changed.clone(),
        })
        .unwrap();
    c.records.push(ModelRecord::SetMaterial {
        id,
        from,
        to: changed,
    });
    assert!(undo.extend_last(c));
    assert_eq!(undo.redo_count(), 0);
    assert_ne!(undo.state(), before);
}
