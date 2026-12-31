// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Stock added several at once gets its default material, and adding a stock item again gives a
//! material to one that has none (`docs/specs/m21-stock-batch-material.md`).

mod library_common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::editor::Editor;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock::library_panel::{
    BatchReport, BatchResult, Fetched, LibraryPanel, LibraryTab, apply_batch, apply_fetched,
    batch_summary,
};
use drydock::library_source::{DefaultMaterial, LibrarySource};
use drydock::tool_windows::apply_library_replies;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::{StockId, StockItem};
use drydock_library::Kind;
use drydock_view::{Bounds, Camera, Projection, StandardView};
use eframe::egui;
use glam::DVec3;
use library_common::*;
use serde_json::json;

const SPF_NAME: &str = "2×4 SPF";
const SPF_TITLE: &str = "2×4 SPF";
const OAK_STUD: &str = "stock/test/oak-stud";
const BAD_DEFAULT: &str = "stock/test/bad-default";
const PLY_TITLE: &str = "3/4 plywood";

/// `world()` plus a second stock item made of White oak, and one whose default material has a
/// bad color (so the library client skips it, with a reason). Both are titled by their ids.
fn stock_world() -> World {
    let w = world();
    for (stock, default) in [(OAK_STUD, OAK), (BAD_DEFAULT, BAD_COLOR)] {
        w.server.add_item(
            item(stock, Kind::Stock, stock, &["stock"], "Stock", 1),
            vec![version(
                stock,
                1,
                Kind::Stock,
                &[],
                json!({"thickness_m": 0.0191, "width_m": 0.0889, "nominal": "1x4",
                       "lengths_m": [2.4384], "grain": "length", "default_material": default}),
                None,
            )],
        );
    }
    w
}

fn settle(panel: &mut LibraryPanel) -> Vec<Fetched> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    loop {
        out.extend(panel.poll());
        if !panel.busy() {
            return out;
        }
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn stock_panel(source: LibrarySource, ctx: &egui::Context) -> LibraryPanel {
    let mut panel = LibraryPanel::new(Some(Arc::new(source)));
    panel.set_tab(ctx, LibraryTab::Stock);
    settle(&mut panel);
    panel
}

fn index_of(panel: &LibraryPanel, title: &str) -> usize {
    panel
        .listing()
        .expect("a listing")
        .entries
        .iter()
        .position(|e| e.title == title)
        .unwrap_or_else(|| panic!("{title} not listed"))
}

/// Choose `titles` in the Stock tab and run "Add N to Model" to its result.
fn batch(w: &World, titles: &[&str]) -> BatchResult {
    let ctx = egui::Context::default();
    let mut panel = stock_panel(w.fresh_source(), &ctx);
    for (n, title) in titles.iter().enumerate() {
        let index = index_of(&panel, title);
        let mods = if n == 0 {
            egui::Modifiers::NONE
        } else {
            egui::Modifiers::CTRL
        };
        panel.click(&ctx, index, mods);
    }
    assert!(panel.add_chosen(&ctx), "the batch did not start");
    settle(&mut panel);
    panel.take_batch().expect("the finished batch")
}

/// One stock item fetched on its own, as the Add button does.
fn single(w: &World, title: &str) -> Fetched {
    let ctx = egui::Context::default();
    let mut panel = stock_panel(w.fresh_source(), &ctx);
    let index = index_of(&panel, title);
    panel.fetch(&ctx, index, false);
    settle(&mut panel).remove(0)
}

fn parts(fetched: Fetched) -> (StockItem, DefaultMaterial) {
    let Fetched::Stock { item, material } = fetched else {
        panic!("a stock item");
    };
    (item, material)
}

/// Put the stock item titled `title` into the model without any material.
fn add_bare(w: &World, title: &str, editor: &mut Editor, model: &mut Model) -> StockId {
    let (item, _) = parts(single(w, title));
    editor.add_library_stock(model, item).unwrap()
}

fn stock_named<'a>(model: &'a Model, name: &str) -> (StockId, &'a StockItem) {
    model
        .stock_items()
        .find(|(_, item)| item.name == name)
        .unwrap_or_else(|| panic!("no stock item {name}"))
}

fn material_name(model: &Model, name: &str) -> Option<String> {
    let id = stock_named(model, name).1.material?;
    Some(model.material(id).expect("in the model").name.clone())
}

/// Draw one board from `stock` with the Board tool: two clicks looking down.
fn draw_board(editor: &mut Editor, model: &mut Model, stock: StockId) -> DefinitionId {
    let mut camera = Camera::default();
    camera.set_standard_view(StandardView::Top);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::splat(-5.0),
            max: DVec3::splat(5.0),
        },
        800.0 / 600.0,
    );
    let view = drydock::editor::Viewport {
        camera,
        size_px: (800.0, 600.0),
    };
    let none = Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
    };
    editor.set_tool(Tool::Board);
    editor.set_board_stock(Some(stock));
    for p in [DVec3::ZERO, DVec3::new(1.0, 0.0, 0.0)] {
        let px = view.project(p).expect("visible");
        editor.pointer_move(model, &view, px, none);
        editor.click(model, &view, px, none, 1);
    }
    editor.set_tool(Tool::Select);
    model.board_definitions().next().expect("a board").0
}

#[test]
fn a_batch_gives_each_stock_item_its_default_material_in_one_step() {
    let w = stock_world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let result = batch(&w, &[SPF_TITLE, OAK_STUD, PLY_TITLE]);
    let report = apply_batch(&mut editor, &mut model, result);

    assert_eq!((report.added, report.skipped), (3, 0));
    assert!(report.failed.is_empty() && report.without_material.is_empty());
    assert_eq!(batch_summary(&report), "Added 3 items");
    assert_eq!(model.materials().count(), 1, "one White oak, shared");
    assert_eq!(material_name(&model, SPF_NAME), Some("White oak".into()));
    assert_eq!(material_name(&model, OAK_STUD), Some("White oak".into()));
    assert_eq!(material_name(&model, PLY_TITLE), None);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Add from Library"));

    assert!(editor.key(EditKey::Undo, &mut model));
    assert_eq!(model.stock_items().count(), 0);
    assert_eq!(model.materials().count(), 0);
    assert_eq!(model.sources().count(), 0);
    assert!(editor.key(EditKey::Redo, &mut model));
    assert_eq!(model.stock_items().count(), 3);
    assert_eq!(material_name(&model, SPF_NAME), Some("White oak".into()));
}

#[test]
fn a_board_drawn_from_a_batch_added_item_shows_the_material() {
    let w = stock_world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let result = batch(&w, &[SPF_TITLE, PLY_TITLE]);
    apply_batch(&mut editor, &mut model, result);
    let stock = stock_named(&model, SPF_NAME).0;
    let oak = stock_named(&model, SPF_NAME).1.material;
    assert!(oak.is_some());
    let board = draw_board(&mut editor, &mut model, stock);
    assert_eq!(model.stock_material(board), oak);
}

#[test]
fn a_batch_says_why_a_stock_item_has_no_material() {
    let w = stock_world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let result = batch(&w, &[BAD_DEFAULT, PLY_TITLE]);
    let why = result
        .items
        .iter()
        .find_map(|fetched| match fetched {
            Fetched::Stock {
                material: DefaultMaterial::Skipped(why),
                ..
            } => Some(why.clone()),
            _ => None,
        })
        .expect("the bad default is skipped");
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!(report.added, 2);
    assert_eq!(
        report.without_material,
        vec![(BAD_DEFAULT.to_string(), why.clone())]
    );
    assert_eq!(
        batch_summary(&report),
        format!("Added 2 items, 1 without a material ({BAD_DEFAULT}: {why})")
    );
    assert_eq!(model.materials().count(), 0);
}

#[test]
fn a_refused_material_still_adds_the_stock_item() {
    let w = stock_world();
    let (item, material) = parts(single(&w, SPF_TITLE));
    let DefaultMaterial::Ready(mut oak) = material else {
        panic!("White oak");
    };
    oak.material.color[0] = 2.0;
    let fetched = Fetched::Stock {
        item,
        material: DefaultMaterial::Ready(oak),
    };
    let mut editor = Editor::new();
    let mut model = Model::new();
    let report = apply_batch(
        &mut editor,
        &mut model,
        BatchResult {
            items: vec![fetched],
            ..BatchResult::default()
        },
    );
    assert_eq!((report.added, report.failed.len()), (1, 0));
    assert_eq!(report.without_material.len(), 1);
    assert_eq!(report.without_material[0].0, SPF_NAME);
    assert!(!report.without_material[0].1.is_empty());
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(model.materials().count(), 0);
    assert_eq!(editor.message(), None);
}

#[test]
fn the_summary_names_stock_without_a_material_before_the_failures() {
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let report = BatchReport {
        added: 2,
        skipped: 1,
        failed: vec![pair("Hollow", "x")],
        without_material: vec![pair("A", "gone"), pair("B", "bad color")],
        cancelled: true,
    };
    assert_eq!(
        batch_summary(&report),
        "Added 2 items, 1 already in the model, \
         2 without a material (A: gone; B: bad color), 1 failed (Hollow). Cancelled"
    );
}

#[test]
fn a_batch_gives_a_material_to_a_stock_item_that_has_none() {
    let w = stock_world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let stock = add_bare(&w, SPF_TITLE, &mut editor, &mut model);
    let board = draw_board(&mut editor, &mut model, stock);
    assert_eq!(model.stock_material(board), None);
    let steps = editor.undo_stack().undo_count();

    let result = batch(&w, &[SPF_TITLE]);
    let mut library = LibraryPanel::new(None);
    let changed = apply_library_replies(
        &mut library,
        &mut editor,
        &mut model,
        Vec::new(),
        Some(result),
    );
    assert!(changed, "the model changed though nothing was added");
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(material_name(&model, SPF_NAME), Some("White oak".into()));
    assert_eq!(
        model.stock_material(board),
        model.stock_item(stock).unwrap().material
    );
    assert_eq!(model.board_definitions().count(), 1, "still a board");
    assert_eq!(editor.undo_stack().undo_count(), steps + 1);

    assert!(editor.key(EditKey::Undo, &mut model));
    assert_eq!(model.stock_item(stock).unwrap().material, None);
    assert_eq!(model.materials().count(), 0);
    assert_eq!(model.stock_items().count(), 1);
}

#[test]
fn a_batch_of_new_and_bare_items_is_one_undo_step() {
    let w = stock_world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    add_bare(&w, SPF_TITLE, &mut editor, &mut model);
    let steps = editor.undo_stack().undo_count();
    let result = batch(&w, &[SPF_TITLE, OAK_STUD]);
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!((report.added, report.skipped), (1, 1));
    assert!(report.without_material.is_empty());
    assert_eq!(model.materials().count(), 1);
    assert_eq!(editor.undo_stack().undo_count(), steps + 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Add from Library"));
    assert!(editor.key(EditKey::Undo, &mut model));
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(material_name(&model, SPF_NAME), None);
    assert_eq!(model.materials().count(), 0);
}

#[test]
fn adding_one_again_gives_it_the_material() {
    let w = stock_world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    add_bare(&w, SPF_TITLE, &mut editor, &mut model);
    let message = apply_fetched(&mut editor, &mut model, single(&w, SPF_TITLE)).unwrap();
    assert_eq!(
        message,
        format!("Added {SPF_NAME} to the model's stock, made of White oak")
    );
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(material_name(&model, SPF_NAME), Some("White oak".into()));
    assert_eq!(editor.undo_stack().undo_count(), 2);
    assert!(editor.key(EditKey::Undo, &mut model));
    assert_eq!(material_name(&model, SPF_NAME), None);
    assert_eq!(model.materials().count(), 0);
}

/// An SPF stock item the user has made of something else.
fn walnut_spf(w: &World, editor: &mut Editor, model: &mut Model) -> MaterialId {
    let id = add_bare(w, SPF_TITLE, editor, model);
    let walnut = model.add_material(
        Material {
            name: "Walnut".to_string(),
            color: [0.3, 0.2, 0.1, 1.0],
            texture: None,
        },
        &mut ModelEdit::new(),
    );
    let mut item = model.stock_item(id).unwrap().clone();
    item.material = Some(walnut);
    assert!(editor.set_stock_item(model, id, item));
    walnut
}

#[test]
fn a_material_the_item_already_has_is_never_replaced() {
    let w = stock_world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let walnut = walnut_spf(&w, &mut editor, &mut model);
    let steps = editor.undo_stack().undo_count();
    let expected = format!("Added {SPF_NAME} to the model's stock, made of Walnut");

    let message = apply_fetched(&mut editor, &mut model, single(&w, SPF_TITLE)).unwrap();
    assert_eq!(message, expected);

    let (item, _) = parts(single(&w, SPF_TITLE));
    for material in [
        DefaultMaterial::None,
        DefaultMaterial::Skipped("gone".into()),
    ] {
        let fetched = Fetched::Stock {
            item: item.clone(),
            material,
        };
        let message = apply_fetched(&mut editor, &mut model, fetched).unwrap();
        assert_eq!(message, expected);
    }

    let result = batch(&w, &[SPF_TITLE]);
    let report = apply_batch(&mut editor, &mut model, result);
    assert_eq!((report.added, report.skipped), (0, 1));
    assert!(report.without_material.is_empty());

    assert_eq!(stock_named(&model, SPF_NAME).1.material, Some(walnut));
    assert_eq!(model.materials().count(), 1);
    assert_eq!(editor.undo_stack().undo_count(), steps);
}
