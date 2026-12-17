// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A library stock item brings its default material (`docs/specs/m14-library-stock-material.md`):
//! reading `default_material` off the fake server, adding stock and material in one undo step,
//! and the panel's fetch and status message.

mod library_common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::editor::Editor;
use drydock::input::EditKey;
use drydock::library_panel::{Fetched, LibraryPanel, LibraryTab, apply_fetched};
use drydock::library_source::{DefaultMaterial, LibraryEntry, LibrarySource};
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_library::Kind;
use eframe::egui;
use library_common::*;
use serde_json::json;

const MISSING: &str = "stock/test/missing-material";
const WRONG_KIND: &str = "stock/test/wrong-kind-material";
const BAD_MATERIAL: &str = "stock/test/bad-material";
const NOT_AN_ID: &str = "stock/test/not-an-id";

/// `world()` plus four stock items whose `default_material` is unusable: an item that doesn't
/// exist, a stock item, a material with a bad color, and text that is no item id.
fn world_with_bad_defaults() -> World {
    let w = world();
    for (stock, default) in [
        (MISSING, "material/wood/nowhere"),
        (WRONG_KIND, PLY),
        (BAD_MATERIAL, BAD_COLOR),
        (NOT_AN_ID, "Not An Id!"),
    ] {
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

fn stock_entry(source: &LibrarySource, item: &str) -> LibraryEntry {
    source
        .entries("", Kind::Stock)
        .unwrap()
        .into_iter()
        .find(|e| e.item == item)
        .unwrap_or_else(|| panic!("{item} not listed"))
}

fn latest_oak_source(source: &LibrarySource) -> Source {
    source
        .entries("", Kind::Material)
        .unwrap()
        .into_iter()
        .find(|e| e.item == OAK)
        .unwrap()
        .source(LIB)
}

fn skipped(stock: &drydock::library_source::LibraryStock) -> &str {
    match &stock.material {
        DefaultMaterial::Skipped(why) => why,
        other => panic!("expected Skipped, got {other:?}"),
    }
}

#[test]
fn a_stock_item_with_a_default_material_brings_the_materials_latest_version() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let stock = source
        .fetch_stock_with_material(&stock_entry(&source, SPF))
        .unwrap();
    assert_eq!(stock.item.material, None, "the editor sets the material");
    assert_eq!(
        stock.item,
        source.fetch_stock(&stock_entry(&source, SPF)).unwrap()
    );
    let DefaultMaterial::Ready(oak) = &stock.material else {
        panic!("expected Ready, got {:?}", stock.material);
    };
    assert_eq!(oak.source, latest_oak_source(&source));
    let direct = source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    assert_eq!(**oak, direct);
}

#[test]
fn a_stock_item_without_a_default_material_says_none() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let stock = source
        .fetch_stock_with_material(&stock_entry(&source, PLY))
        .unwrap();
    assert_eq!(stock.material, DefaultMaterial::None);
}

#[test]
fn an_unusable_default_material_is_skipped_with_a_one_line_reason() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    for id in [MISSING, WRONG_KIND, BAD_MATERIAL, NOT_AN_ID] {
        let stock = source
            .fetch_stock_with_material(&stock_entry(&source, id))
            .unwrap_or_else(|e| panic!("{id}: the stock item itself is fine, got {e}"));
        let why = skipped(&stock);
        assert!(!why.is_empty() && !why.contains('\n'), "{id}: {why:?}");
        assert_eq!(stock.item.material, None);
    }
    // The wrong-kind reason says what the item is.
    let stock = source
        .fetch_stock_with_material(&stock_entry(&source, WRONG_KIND))
        .unwrap();
    assert!(
        skipped(&stock).contains("not a material"),
        "{}",
        skipped(&stock)
    );
}

#[test]
fn an_unreachable_library_skips_the_default_material_not_the_stock_item() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let entry = stock_entry(&source, SPF);
    // Cache the stock item's own version, then lose the server; the material was never read.
    source.fetch_stock(&entry).unwrap();
    w.server.set_offline(true);
    let stock = source.fetch_stock_with_material(&entry).unwrap();
    assert!(matches!(stock.material, DefaultMaterial::Skipped(_)));
}

#[test]
fn a_bad_stock_item_is_still_an_error() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let entry = stock_entry(&source, "stock/bad/grain");
    assert!(source.fetch_stock_with_material(&entry).is_err());
}

fn ready(
    source: &LibrarySource,
    id: &str,
) -> (drydock_kernel::stock_items::StockItem, DefaultMaterial) {
    let stock = source
        .fetch_stock_with_material(&stock_entry(source, id))
        .unwrap();
    (stock.item, stock.material)
}

fn oak_pair(material: DefaultMaterial) -> Option<(Material, Source)> {
    match material {
        DefaultMaterial::Ready(m) => Some((m.material, m.source)),
        _ => None,
    }
}

#[test]
fn the_editor_adds_stock_and_material_in_one_undo_step() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let (item, material) = ready(&source, SPF);
    let mut editor = Editor::new();
    let mut model = Model::new();
    let id = editor
        .add_library_stock_with_material(&mut model, item, oak_pair(material))
        .unwrap();

    assert_eq!(model.materials().count(), 1);
    let (oak_id, oak) = model.materials().next().unwrap();
    assert_eq!(oak.name, "White oak");
    assert!(
        oak.texture.as_ref().is_some_and(|t| t.blob.is_some()),
        "a library texture ref"
    );
    assert_eq!(
        model
            .sources()
            .find_map(|(t, s)| (t == SourceTarget::Material(oak_id)).then(|| s.clone())),
        Some(latest_oak_source(&source))
    );
    let stock = model.stock_item(id).unwrap();
    assert_eq!(stock.material, Some(oak_id));
    assert!(stock.source.is_some());
    assert_eq!(
        editor.undo_stack().undo_count(),
        1,
        "one undo step for both"
    );

    editor.key(EditKey::Undo, &mut model);
    assert_eq!(model.stock_items().count(), 0);
    assert_eq!(model.materials().count(), 0);
    assert_eq!(model.sources().count(), 0, "no leftover source records");

    editor.key(EditKey::Redo, &mut model);
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(model.materials().count(), 1);
    let (oak_id, _) = model.materials().next().unwrap();
    assert_eq!(model.stock_items().next().unwrap().1.material, Some(oak_id));
}

#[test]
fn adding_twice_reuses_the_stock_item_and_its_material() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let (item, material) = ready(&source, SPF);
    let first = editor
        .add_library_stock_with_material(&mut model, item.clone(), oak_pair(material.clone()))
        .unwrap();
    let again = editor
        .add_library_stock_with_material(&mut model, item, oak_pair(material))
        .unwrap();
    assert_eq!(again, first);
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(model.materials().count(), 1);
    assert_eq!(editor.undo_stack().undo_count(), 1);
}

#[test]
fn another_stock_item_with_the_same_material_reuses_the_model_material() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let mut editor = Editor::new();
    let mut model = Model::new();
    // The material is already in the model (added from the Materials tab).
    let oak = source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let oak_id = editor
        .add_library_material(&mut model, oak.material, oak.source)
        .unwrap();
    let (item, material) = ready(&source, SPF);
    let id = editor
        .add_library_stock_with_material(&mut model, item, oak_pair(material))
        .unwrap();
    assert_eq!(model.materials().count(), 1, "no duplicate");
    assert_eq!(model.stock_item(id).unwrap().material, Some(oak_id));
    assert_eq!(editor.undo_stack().undo_count(), 2, "material, then stock");
    editor.key(EditKey::Undo, &mut model);
    assert_eq!(model.stock_items().count(), 0);
    assert_eq!(model.materials().count(), 1, "the earlier material stays");
}

#[test]
fn without_a_material_it_is_add_library_stock() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let (item, _) = ready(&source, PLY);
    let mut editor = Editor::new();
    let mut model = Model::new();
    let id = editor
        .add_library_stock_with_material(&mut model, item, None)
        .unwrap();
    assert_eq!(model.stock_item(id).unwrap().material, None);
    assert_eq!(model.materials().count(), 0);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Add Stock"));
}

#[test]
fn a_stock_item_without_a_good_source_changes_nothing() {
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let (mut item, material) = ready(&source, SPF);
    item.source = None;
    let mut editor = Editor::new();
    let mut model = Model::new();
    assert!(
        editor
            .add_library_stock_with_material(&mut model, item, oak_pair(material))
            .is_err()
    );
    assert_eq!(model.stock_items().count(), 0);
    assert_eq!(
        model.materials().count(),
        0,
        "the material is not left behind"
    );
    assert_eq!(editor.undo_stack().undo_count(), 0);
}

// -- the panel ------------------------------------------------------------------------------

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

/// Fetch the stock item titled `title` through the panel (a worker thread) and apply it.
fn add_through_panel(
    w: &World,
    title: &str,
    editor: &mut Editor,
    model: &mut Model,
) -> (Fetched, Result<String, String>) {
    let ctx = egui::Context::default();
    let mut panel = LibraryPanel::new(Some(Arc::new(w.fresh_source())));
    panel.set_tab(&ctx, LibraryTab::Stock);
    settle(&mut panel);
    let index = panel
        .listing()
        .unwrap()
        .entries
        .iter()
        .position(|e| e.title == title)
        .unwrap_or_else(|| panic!("{title} not listed"));
    panel.fetch(&ctx, index, true);
    let mut got = settle(&mut panel);
    assert_eq!(got.len(), 1, "error: {:?}", panel.error());
    let fetched = got.remove(0);
    let result = apply_fetched(editor, model, fetched.clone());
    (fetched, result)
}

#[test]
fn the_panel_fetches_the_default_material_and_says_so() {
    let w = world_with_bad_defaults();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let (fetched, result) = add_through_panel(&w, "2×4 SPF", &mut editor, &mut model);
    assert!(matches!(
        &fetched,
        Fetched::Stock {
            material: DefaultMaterial::Ready(_),
            ..
        }
    ));
    assert_eq!(
        result.unwrap(),
        "Added 2×4 SPF to the model's stock, made of White oak"
    );
    let (oak_id, _) = model.materials().next().unwrap();
    assert_eq!(model.stock_items().next().unwrap().1.material, Some(oak_id));
    assert_eq!(editor.undo_stack().undo_count(), 1);
}

#[test]
fn the_panel_adds_the_stock_item_alone_and_says_why_when_the_material_is_unusable() {
    let w = world_with_bad_defaults();
    for title in [MISSING, WRONG_KIND, BAD_MATERIAL, NOT_AN_ID] {
        let mut editor = Editor::new();
        let mut model = Model::new();
        let (_, result) = add_through_panel(&w, title, &mut editor, &mut model);
        let message = result.unwrap_or_else(|e| panic!("{title}: {e}"));
        assert!(
            message.starts_with(&format!(
                "Added {title} to the model's stock without a material: "
            )),
            "{message}"
        );
        assert!(!message.contains('\n'));
        assert_eq!(model.stock_items().count(), 1, "{title}");
        assert_eq!(model.materials().count(), 0, "{title}");
        assert_eq!(model.stock_items().next().unwrap().1.material, None);
    }
}

#[test]
fn the_panel_message_for_a_stock_item_with_no_default_is_unchanged() {
    let w = world_with_bad_defaults();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let (_, result) = add_through_panel(&w, "3/4 plywood", &mut editor, &mut model);
    assert_eq!(result.unwrap(), "Added 3/4 plywood to the model's stock");
}

#[test]
fn apply_fetched_adds_the_stock_item_without_a_material_when_the_editor_refuses_it() {
    // A material whose source is not a good source: the editor refuses it, the stock item still
    // goes in and the message says why.
    let w = world_with_bad_defaults();
    let source = w.fresh_source();
    let (item, material) = ready(&source, SPF);
    let DefaultMaterial::Ready(mut oak) = material else {
        panic!("expected Ready");
    };
    oak.source = Source::new("", "", "");
    let mut editor = Editor::new();
    let mut model = Model::new();
    let message = apply_fetched(
        &mut editor,
        &mut model,
        Fetched::Stock {
            item,
            material: DefaultMaterial::Ready(oak),
        },
    )
    .unwrap();
    assert!(
        message.starts_with("Added 2×4 SPF to the model's stock without a material: "),
        "{message}"
    );
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(model.materials().count(), 0);
}
