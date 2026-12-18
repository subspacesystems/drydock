// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-panel-component-textures: the Library window's insert and multi-add mark a
//! component's textures as library references. See
//! docs/specs/m14-library-panel-component-textures.md.

mod library_common;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::document::Document;
use drydock::editor::Editor;
use drydock::library_panel::{Fetched, LibraryPanel, LibraryTab, apply_batch, apply_fetched};
use drydock::texture_fetch::missing_textures;
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_library::cache::ManualClock;
use drydock_library::fake::FakeServer;
use drydock_library::{BlobHash, Handshake, Kind};
use eframe::egui;
use glam::DVec2;
use library_common::*;

const LEG: &str = "component/furniture/leg-wood";

struct Shop {
    server: Arc<FakeServer>,
    root: PathBuf,
    clock: Arc<ManualClock>,
    grain: Vec<u8>,
}

/// The slab model with its one material textured by `textures/grain.png` (0.5 x 0.25 m).
fn textured_slab() -> Vec<u8> {
    let text = String::from_utf8(slab()).unwrap();
    let plain = "material 0 0 0 1 1 \"blue\" -";
    assert!(text.contains(plain));
    text.replacen("drydock-model 1\n", "drydock-model 3\n", 1)
        .replacen(
            plain,
            "material 0 0.8 0.6 0.4 1 \"Walnut\" \"textures/grain.png\" 0.5 0.25",
            1,
        )
        .into_bytes()
}

/// A fake library with one component, `LEG`, version 1 and version 2: `model.drydock` (textured),
/// `textures/grain.png` and a `thumb.png`.
fn shop() -> Shop {
    let handshake = Handshake {
        api: 1,
        library: LIB.into(),
        title: "Test library".into(),
        base: None,
        min_client: "0.1.0".into(),
        notice: None,
    };
    let server = Arc::new(FakeServer::new(ROOT, handshake));
    let model = textured_slab();
    let model_hash = server.add_blob(&model);
    let grain = png(4, 4);
    let grain_hash = server.add_blob(&grain);
    let thumb = png(8, 8);
    let thumb_hash = server.add_blob(&thumb);
    let versions = (1..=2)
        .map(|n| {
            version(
                LEG,
                n,
                Kind::Component,
                &[
                    ("model.drydock", &model_hash, model.len() as u64),
                    ("textures/grain.png", &grain_hash, grain.len() as u64),
                    ("thumb.png", &thumb_hash, thumb.len() as u64),
                ],
                serde_json::json!({}),
                None,
            )
        })
        .collect();
    server.add_item(
        item(LEG, Kind::Component, "Wood leg", &["leg"], "Furniture", 2),
        versions,
    );
    let root = temp_dir("shop");
    let clock = Arc::new(ManualClock::new(1_000));
    Shop {
        server,
        root,
        clock,
        grain,
    }
}

impl Shop {
    fn grain_hash(&self) -> String {
        BlobHash::of(&self.grain).as_str().to_string()
    }

    fn walnut(&self, model: &Model) -> (MaterialId, Material) {
        let found: Vec<_> = model
            .materials()
            .filter(|(_, m)| m.name == "Walnut")
            .collect();
        assert_eq!(found.len(), 1, "one Walnut");
        (found[0].0, found[0].1.clone())
    }
}

fn panel(shop: &Shop) -> (LibraryPanel, egui::Context) {
    let ctx = egui::Context::default();
    let mut panel = LibraryPanel::new(Some(Arc::new(make_source(
        &shop.server,
        &temp_dir("panel"),
        &shop.clock,
    ))));
    panel.set_tab(&ctx, LibraryTab::Components);
    settle(&mut panel);
    (panel, ctx)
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

fn walnut_of(shop: &Shop, model: &Model) -> (MaterialId, Material) {
    shop.walnut(model)
}

/// The leg's Walnut has the grain blob, a material source naming the item, and a file.
fn assert_referenced(shop: &Shop, model: &Model) {
    let (id, walnut) = walnut_of(shop, model);
    let texture = walnut.texture.expect("textured");
    assert_eq!(
        texture.blob,
        Some(TextureBlob::new(&shop.grain_hash(), "grain.png"))
    );
    assert_eq!(texture.size, DVec2::new(0.5, 0.25));
    let file = texture.local_file().expect("shows now");
    assert_eq!(fs::read(file).unwrap(), shop.grain);
    assert_eq!(
        model.source(SourceTarget::Material(id)),
        Some(&Source::new(LIB, LEG, "2"))
    );
    assert!(missing_textures(model).is_empty());
}

fn assert_saved_as_reference(shop: &Shop, model: Model) {
    let mut document = Document::new_empty();
    *document.kernel.as_mut().unwrap() = model;
    let dir = temp_dir("save");
    let file = document.save_as(&dir.join("table.drydock")).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().next(), Some("drydock-model 11"), "{text}");
    assert!(
        text.lines().any(|l| l.ends_with(&format!(
            "\"Walnut\" library \"{}\" \"grain.png\" 0.5 0.25",
            shop.grain_hash()
        ))),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|l| l.starts_with("source material ") && l.contains(LIB) && l.contains(LEG)),
        "{text}"
    );
    assert!(!text.contains("components"), "no cache path: {text}");
    assert!(!text.contains(shop.root.to_str().unwrap()), "{text}");
}

#[test]
fn inserting_from_the_window_marks_the_texture() {
    let shop = shop();
    let (mut panel, ctx) = panel(&shop);
    panel.fetch(&ctx, 0, false);
    let mut fetched = settle(&mut panel);
    assert_eq!(fetched.len(), 1, "{:?}", panel.error());
    let mut editor = Editor::new();
    let mut model = Model::new();
    apply_fetched(&mut editor, &mut model, fetched.remove(0)).unwrap();
    assert_referenced(&shop, &model);
    assert_saved_as_reference(&shop, model);
}

#[test]
fn multi_add_marks_the_texture() {
    let shop = shop();
    let (mut panel, ctx) = panel(&shop);
    panel.select_all(&ctx);
    assert!(panel.add_chosen(&ctx));
    assert!(settle(&mut panel).is_empty());
    let result = panel.take_batch().expect("the finished batch");
    let mut editor = Editor::new();
    let mut model = Model::new();
    apply_batch(&mut editor, &mut model, result);
    assert_referenced(&shop, &model);
    assert_saved_as_reference(&shop, model);
}
