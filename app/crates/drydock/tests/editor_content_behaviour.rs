// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Messages and refusals of the component, paint and tag operations, pinned down before that
//! code moved out of `editor.rs` (`docs/specs/m17-split-editor-content.md`).

use drydock::clearance_offset::Direction;
use drydock::editor::*;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::Unit;
use glam::DVec3;

/// A model with a unit square in the root, selected (its face).
fn square() -> (Model, Editor) {
    let mut model = Model::new();
    let pts = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(1.0, 1.0, 0.0),
        DVec3::new(0.0, 1.0, 0.0),
    ];
    let segs: Vec<_> = (0..4).map(|i| (pts[i], pts[(i + 1) % 4])).collect();
    let mut undo = UndoStack::new();
    let mut target = Target {
        model: &mut model,
        body: BodyId::Root,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &segs, "Draw").expect("draw");
    let face = model.root().geometry().faces().next().expect("face").0;
    let mut editor = Editor::new();
    editor.select(vec![Entity::Face(face)]);
    (model, editor)
}

fn last_step(editor: &Editor) -> Option<&str> {
    editor.undo_stack().undo_label()
}

#[test]
fn group_and_explode_refusals_have_their_messages() {
    let (mut model, mut editor) = square();
    editor.select(Vec::new());
    assert!(!editor.make_component(&mut model, "x", true));
    assert_eq!(editor.message(), Some("Select something to group"));
    assert!(!editor.make_component(&mut model, "x", false));
    assert_eq!(
        editor.message(),
        Some("Select something to make a component of")
    );
    assert!(!editor.explode_selection(&mut model));
    assert_eq!(
        editor.message(),
        Some("Select one group or component to explode")
    );
    assert_eq!(last_step(&editor), None);
}

#[test]
fn renaming_an_instance_and_a_definition() {
    let (mut model, mut editor) = square();
    assert!(editor.make_component(&mut model, "Slab", false));
    let (id, definition) = {
        let (id, instance) = model.root().instances().next().expect("instance");
        (id, instance.definition)
    };
    assert!(editor.rename_instance(&mut model, id, "  Lid "));
    assert_eq!(model.root().instance(id).unwrap().name, "Lid");
    assert!(!editor.rename_instance(&mut model, id, "Lid"));
    assert!(!editor.rename_definition(&mut model, definition, "  "));
    assert!(!editor.rename_definition(&mut model, definition, "Slab"));
    assert!(editor.rename_definition(&mut model, definition, "Board"));
    assert_eq!(model.definition(definition).unwrap().name, "Board");
    assert_eq!(editor.undo_stack().undo_label(), Some("Rename"));
}

#[test]
fn clearance_and_repair_refusals_have_their_messages() {
    let (mut model, mut editor) = square();
    let first = "Select a group or component first";
    let refused = editor.offset_instances(&mut model, Direction::Grow, 0.001);
    assert_eq!(refused.err().as_deref(), Some(first));
    assert!(editor.make_component(&mut model, "Slab", false));
    let refused = editor.offset_instances(&mut model, Direction::Grow, 0.0);
    assert_eq!(
        refused.err().as_deref(),
        Some("The clearance is not usable")
    );
    assert_eq!(editor.message(), Some("The clearance is not usable"));

    let id = model.root().instances().next().expect("instance").0;
    assert!(editor.repair_instance(&mut model, id).is_ok());
    assert_eq!(editor.message(), None);
    // Nothing to repair here, so no new step.
    assert_eq!(last_step(&editor), Some("Make Component"));
    assert!(editor.explode_selection(&mut model));
    assert_eq!(
        editor.repair_instance(&mut model, id).err().as_deref(),
        Some("Select a group or component to repair")
    );
}

#[test]
fn material_and_tag_messages() {
    let (mut model, mut editor) = square();
    assert_eq!(editor.purge_materials(&mut model), 0);
    assert_eq!(editor.message(), Some("No unused materials"));

    assert!(editor.make_component(&mut model, "Slab", false));
    let tag = editor.add_tag(&mut model, "Doors").expect("tag");
    assert!(editor.assign_selection_tag(&mut model, Some(tag)));
    assert_eq!(editor.undo_stack().undo_label(), Some("Assign Tag"));
    assert!(!editor.assign_selection_tag(&mut model, Some(tag)));
    assert!(editor.set_tag_visible(&mut model, tag, false));
    assert!(editor.selection().is_empty());
    assert!(editor.remove_tag(&mut model, tag));
    assert!(!editor.remove_tag(&mut model, tag));
    assert_eq!(editor.message(), Some("Can't delete that tag"));
    assert!(!editor.set_tag_visible(&mut model, tag, true));
    assert_eq!(editor.message(), Some("Can't change that tag"));
    assert!(!editor.assign_selection_tag(&mut model, Some(tag)));
    assert_eq!(editor.message(), Some("Can't assign that tag"));
}
