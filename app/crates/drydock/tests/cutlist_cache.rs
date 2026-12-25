// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut List builds its tables only when the model, the scope or the length format change
//! (`docs/specs/m17-cutlist-cache.md`).

mod cutlist_ui_common;

use std::sync::Arc;

use cutlist_ui_common::{board, material, paint_front, place_root};
use drydock::cutlist_ui::{CutListCache, CutListDialog, cut_list_table};
use drydock::editor::Editor;
use drydock::look;
use drydock::tool_windows::cut_list_window;
use drydock_kernel::board::{BoardParams, PartParams};
use drydock_kernel::cutlist::Scope;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::topology::FaceId;
use drydock_kernel::units::{LengthFormat, Unit};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec3};

const IN: f64 = 0.0254;

struct Parts {
    model: Model,
    side: DefinitionId,
    side_faces: Vec<FaceId>,
    a: InstanceId,
    top: InstanceId,
    stock: StockId,
    board: InstanceId,
}

/// Boxes `Side` and `Top` and one 2x4 board, in the root.
fn parts() -> Parts {
    let mut model = Model::new();
    let (side, side_faces) = board(&mut model, "Side", DVec3::new(0.3, 0.1, 0.02));
    let (top_def, _) = board(&mut model, "Top", DVec3::new(0.5, 0.2, 0.02));
    let a = place_root(&mut model, side, DMat4::IDENTITY);
    let top = place_root(
        &mut model,
        top_def,
        DMat4::from_translation(DVec3::new(0.0, 1.0, 0.5)),
    );
    let stock = model
        .add_stock_item(
            StockItem::board("2x4 SPF", 1.5 * IN, 3.5 * IN),
            &mut ModelEdit::new(),
        )
        .unwrap();
    let board = model
        .add_board(
            BodyId::Root,
            &PartParams::from(BoardParams::new(stock, 48.0 * IN)),
            DMat4::from_translation(DVec3::new(0.0, 3.0, 0.0)),
            &mut ModelEdit::new(),
        )
        .unwrap();
    Parts {
        model,
        side,
        side_faces,
        a,
        top,
        stock,
        board,
    }
}

fn millimetres() -> LengthFormat {
    LengthFormat::Decimal {
        unit: Unit::Millimeter,
        decimals: 1,
    }
}

/// `get` gives what a fresh build gives.
fn current(cache: &mut CutListCache, model: &Model, scope: &Scope) {
    let format = Model::length_format(model);
    assert_eq!(
        *cache.get(model, scope, format),
        cut_list_table(model, scope, format)
    );
}

#[test]
fn an_unchanged_model_gives_the_same_tables() {
    let p = parts();
    let format = LengthFormat::default();
    let mut cache = CutListCache::default();
    let first = cache.get(&p.model, &Scope::Model, format);
    let second = cache.get(&p.model, &Scope::Model, format);
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(cache.computed(), 1);
    assert_eq!(*first, cut_list_table(&p.model, &Scope::Model, format));
}

#[test]
fn every_kind_of_change_to_the_model_builds_the_tables_again() {
    let mut p = parts();
    let oak = material(&mut p.model, "Oak");
    for &face in &p.side_faces {
        paint_front(&mut p.model, BodyId::Definition(p.side), face, Some(oak));
    }
    let mut cache = CutListCache::default();
    current(&mut cache, &p.model, &Scope::Model);

    type Change = Box<dyn Fn(&mut Parts, &mut ModelEdit)>;
    let changes: Vec<(&str, Change)> = vec![
        (
            "definition name",
            Box::new(|p, log| {
                let info = DefinitionInfo {
                    name: "Left side".to_string(),
                    group: false,
                };
                p.model.set_definition(p.side, info, log).unwrap();
            }),
        ),
        (
            "instance name",
            Box::new(|p, log| {
                let mut instance = p
                    .model
                    .body(BodyId::Root)
                    .unwrap()
                    .instance(p.a)
                    .cloned()
                    .unwrap();
                instance.name = "Door".to_string();
                p.model
                    .set_instance(BodyId::Root, p.a, instance, log)
                    .unwrap();
            }),
        ),
        (
            "instance size",
            Box::new(|p, log| {
                let mut instance = p
                    .model
                    .body(BodyId::Root)
                    .unwrap()
                    .instance(p.a)
                    .cloned()
                    .unwrap();
                instance.transform = DMat4::from_scale(DVec3::new(2.0, 1.0, 1.0));
                p.model
                    .set_instance(BodyId::Root, p.a, instance, log)
                    .unwrap();
            }),
        ),
        (
            "material name",
            Box::new(move |p, log| {
                let mut changed = p.model.material(oak).unwrap().clone();
                changed.name = "White oak".to_string();
                p.model.set_material(oak, changed, log).unwrap();
            }),
        ),
        (
            "hidden tag",
            Box::new(|p, log| {
                let tag = p.model.add_tag("Later", log).unwrap();
                p.model.assign_tag(p.top, Some(tag), log).unwrap();
                p.model.set_tag_visible(tag, false, log).unwrap();
            }),
        ),
        (
            "stock item",
            Box::new(|p, log| {
                let mut item = p.model.stock_item(p.stock).unwrap().clone();
                item.name = "2x4 pine".to_string();
                p.model.set_stock_item(p.stock, item, log).unwrap();
            }),
        ),
        (
            "made from",
            Box::new(|p, log| {
                p.model.set_made_from(p.side, Some(p.stock), log).unwrap();
            }),
        ),
        (
            "board length",
            Box::new(|p, log| {
                let params = PartParams::from(BoardParams::new(p.stock, 30.0 * IN));
                p.model.set_board_params(p.board, &params, log).unwrap();
            }),
        ),
    ];

    let mut undo = UndoStack::new();
    let mut built = 1;
    for (what, change) in &changes {
        let before = cut_list_table(&p.model, &Scope::Model, Model::length_format(&p.model));
        let mut log = ModelEdit::new();
        change(&mut p, &mut log);
        undo.push(what, log);
        let after = cut_list_table(&p.model, &Scope::Model, Model::length_format(&p.model));
        assert_ne!(before, after, "{what} shows in the tables");
        current(&mut cache, &p.model, &Scope::Model);
        built += 1;
        assert_eq!(cache.computed(), built, "{what}");
    }

    while undo.undo(&mut p.model).unwrap().is_some() {
        current(&mut cache, &p.model, &Scope::Model);
        built += 1;
        assert_eq!(cache.computed(), built, "undo");
    }
    while undo.redo(&mut p.model).unwrap().is_some() {
        current(&mut cache, &p.model, &Scope::Model);
        built += 1;
        assert_eq!(cache.computed(), built, "redo");
    }
}

#[test]
fn the_length_format_builds_the_tables_again_also_on_undo_and_redo() {
    let mut p = parts();
    let mut cache = CutListCache::default();
    current(&mut cache, &p.model, &Scope::Model);

    let mut log = ModelEdit::new();
    p.model.set_length_format(millimetres(), &mut log).unwrap();
    let mut undo = UndoStack::new();
    undo.push("Set Units", log);
    current(&mut cache, &p.model, &Scope::Model);
    assert_eq!(cache.computed(), 2);

    undo.undo(&mut p.model).unwrap();
    current(&mut cache, &p.model, &Scope::Model);
    assert_eq!(cache.computed(), 3);

    undo.redo(&mut p.model).unwrap();
    current(&mut cache, &p.model, &Scope::Model);
    assert_eq!(cache.computed(), 4);
}

#[test]
fn another_model_never_gets_the_old_tables() {
    let format = LengthFormat::default();
    let mut cache = CutListCache::default();
    // Built by the same steps, so only their identities differ.
    let (first, second) = (parts(), parts());
    let a = cache.get(&first.model, &Scope::Model, format);
    let b = cache.get(&second.model, &Scope::Model, format);
    assert!(!Arc::ptr_eq(&a, &b));
    let c = cache.get(&second.model.clone(), &Scope::Model, format);
    assert!(!Arc::ptr_eq(&b, &c));
    assert_eq!(cache.computed(), 3);
}

struct State {
    dialog: CutListDialog,
    model: Model,
    editor: Editor,
}

/// The window, open over `model`.
fn window(model: Model) -> Harness<'static, State> {
    let state = State {
        dialog: CutListDialog {
            open: true,
            ..CutListDialog::default()
        },
        model,
        editor: Editor::new(),
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            |root, s: &mut State| {
                let ctx = root.ctx().clone();
                cut_list_window(&ctx, &mut s.dialog, Some(&s.editor), Some(&s.model));
            },
            state,
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

fn computed(h: &Harness<'static, State>) -> u64 {
    h.state().dialog.cache.computed()
}

#[test]
fn the_open_window_builds_the_tables_once_until_something_changes() {
    let p = parts();
    let side = p.side;
    let mut h = window(p.model);
    for _ in 0..5 {
        h.step();
    }
    assert_eq!(computed(&h), 1);
    assert!(h.query_by_label("Side").is_some());

    let info = DefinitionInfo {
        name: "Left side".to_string(),
        group: false,
    };
    h.state_mut()
        .model
        .set_definition(side, info, &mut ModelEdit::new())
        .unwrap();
    h.run();
    assert_eq!(computed(&h), 2);
    assert!(h.query_by_label("Left side").is_some());
    assert!(h.query_by_label("Side").is_none());
}

#[test]
fn the_selection_counts_only_with_selection_only_ticked() {
    let p = parts();
    let a = p.a;
    let mut h = window(p.model);
    let disabled = |h: &Harness<'static, State>| {
        h.get_by_label("Selection only")
            .accesskit_node()
            .is_disabled()
    };
    assert!(disabled(&h));

    // Box unticked: selecting enables it and builds nothing.
    h.state_mut().editor.select(vec![Entity::Instance(a)]);
    h.run();
    assert!(!disabled(&h));
    assert_eq!(computed(&h), 1);
    assert!(h.query_by_label("Top").is_some());

    h.get_by_label("Selection only").click();
    h.run();
    assert_eq!(computed(&h), 2);
    assert!(h.query_by_label("Top").is_none());

    // Nothing selected: the whole model again, and the box disabled.
    h.state_mut().editor.select(vec![]);
    h.run();
    assert!(disabled(&h));
    assert_eq!(computed(&h), 3);
    assert!(h.query_by_label("Top").is_some());
}
