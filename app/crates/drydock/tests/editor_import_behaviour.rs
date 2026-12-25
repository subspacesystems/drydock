// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Refusals of the clipboard, library, stock and Board operations, pinned down before that code
//! moved out of `editor.rs` (`docs/specs/m17-split-editor-import.md`).

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::meta::Source;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::StockItem;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::Unit;
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::DVec3;

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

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

/// A model with a unit square in the root, its face selected.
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

fn source(version: &str) -> Source {
    Source {
        library: "official".to_string(),
        item: "material/test".to_string(),
        version: version.to_string(),
    }
}

fn material(color: f32) -> Material {
    Material {
        name: "Test".to_string(),
        color: [color, 0.5, 0.5, 1.0],
        texture: None,
    }
}

fn steps(editor: &Editor) -> usize {
    editor.undo_stack().undo_count()
}

#[test]
fn copy_and_cut_refuse_a_selection_that_is_gone() {
    let (mut model, mut editor) = square();
    let gone = editor.selection().to_vec();
    assert!(editor.cut(&mut model));
    let count = steps(&editor);

    editor.select(gone.clone());
    assert!(!editor.copy(&model));
    assert_eq!(editor.message(), Some("Can't copy that"));
    editor.select(gone);
    assert!(!editor.cut(&mut model));
    assert_eq!(editor.message(), Some("Can't cut that"));
    assert_eq!(steps(&editor), count);
}

#[test]
fn a_component_cannot_be_pasted_inside_itself() {
    let (mut model, mut editor) = square();
    assert!(editor.make_component(&mut model, "Box", false));
    let instance = match editor.selection() {
        [Entity::Instance(id)] => *id,
        other => panic!("{other:?}"),
    };
    assert!(editor.copy(&model));
    assert!(editor.open_instance(&model, instance));
    let count = steps(&editor);
    assert!(editor.paste(&model));

    let view = view();
    let cursor = view.project(DVec3::new(3.0, 3.0, 0.0)).expect("visible");
    editor.pointer_move(&mut model, &view, cursor, NONE);
    assert!(!editor.click(&mut model, &view, cursor, NONE, 1));
    assert_eq!(editor.message(), Some("Can't paste that"));
    assert!(editor.pasting());
    assert_eq!(steps(&editor), count);
}

#[test]
fn library_materials_and_stock_refuse_bad_input() {
    let mut model = Model::new();
    let mut editor = Editor::new();
    let bad_material = Err("Can't add that material".to_string());
    let bad_stock = Err("Can't add that stock item".to_string());

    assert_eq!(
        editor.add_library_material(&mut model, material(0.5), source("")),
        bad_material
    );
    assert_eq!(
        editor.add_library_material(&mut model, material(2.0), source("1")),
        bad_material
    );

    let unsourced = StockItem::board("2x4", 0.038, 0.089);
    assert_eq!(
        editor.add_library_stock(&mut model, unsourced.clone()),
        bad_stock
    );
    assert_eq!(
        editor.add_library_stock_with_material(&mut model, unsourced.clone(), None),
        bad_stock
    );
    let mut badly_sourced = unsourced.clone();
    badly_sourced.source = Some(source(""));
    assert_eq!(
        editor.add_library_stock(&mut model, badly_sourced),
        bad_stock
    );

    let mut flat = unsourced;
    flat.thickness = 0.0;
    flat.source = Some(source("1"));
    assert_eq!(
        editor.add_library_stock(&mut model, flat.clone()),
        bad_stock
    );
    assert_eq!(
        editor.add_library_stock_with_material(
            &mut model,
            flat.clone(),
            Some((material(0.5), source("1")))
        ),
        bad_stock
    );
    flat.thickness = 0.038;
    for bad in [(material(2.0), source("1")), (material(0.5), source(""))] {
        assert_eq!(
            editor.add_library_stock_with_material(&mut model, flat.clone(), Some(bad)),
            Err("Can't add that material".to_string())
        );
    }
    assert_eq!(model.materials().count(), 0);
    assert_eq!(model.stock_items().count(), 0);
    assert_eq!(steps(&editor), 0);
}

#[test]
fn stock_refusals_have_their_messages() {
    let (mut model, mut editor) = square();
    assert!(editor.make_component(&mut model, "Box", false));
    let definition = model.definitions().next().expect("definition").0;

    let mut flat = StockItem::board("2x4", 0.038, 0.089);
    flat.thickness = 0.0;
    assert_eq!(editor.add_stock_item(&mut model, flat.clone()), None);
    assert_eq!(editor.message(), Some("Can't add that stock item"));

    let good = StockItem::board("2x4", 0.038, 0.089);
    let id = editor
        .add_stock_item(&mut model, good.clone())
        .expect("added");
    assert!(!editor.set_stock_item(&mut model, id, flat));
    assert_eq!(editor.message(), Some("Can't edit that stock item"));

    assert!(editor.remove_stock_item(&mut model, id));
    let count = steps(&editor);
    assert!(!editor.set_stock_item(&mut model, id, good));
    assert_eq!(editor.message(), Some("Can't edit that stock item"));
    assert!(!editor.remove_stock_item(&mut model, id));
    assert_eq!(editor.message(), Some("Can't remove that stock item"));
    assert!(!editor.set_made_from(&mut model, definition, Some(id)));
    assert_eq!(editor.message(), Some("Can't set the stock"));
    assert_eq!(steps(&editor), count);
}

#[test]
fn a_typed_board_length_needs_a_direction() {
    let mut model = Model::new();
    let mut editor = Editor::new();
    editor
        .add_stock_item(&mut model, StockItem::board("2x4", 0.038, 0.089))
        .expect("stock");
    editor.set_tool(Tool::Board);
    let view = view();
    let cursor = view.project(DVec3::new(1.0, 1.0, 0.0)).expect("visible");
    assert!(!editor.click(&mut model, &view, cursor, NONE, 1));
    assert!(editor.board_start().is_some());
    assert!(editor.text("1m"), "the Board tool takes typed text");
    assert!(!editor.key(EditKey::Enter, &mut model));
    assert_eq!(editor.message(), Some("Move the pointer first"));
    assert_eq!(steps(&editor), 1);
}

#[test]
fn undo_steps_since_a_count_merge_into_one() {
    let mut model = Model::new();
    let mut editor = Editor::new();
    for name in ["2x4", "1x6"] {
        editor
            .add_stock_item(&mut model, StockItem::board(name, 0.038, 0.089))
            .expect("stock");
    }
    editor.merge_undo_since(0, "Add from Library");
    assert_eq!(steps(&editor), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Add from Library"));
}
