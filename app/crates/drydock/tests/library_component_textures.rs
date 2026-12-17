// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-component-textures: textures inside a library component's model are saved as
//! library references. See docs/specs/m14-library-component-textures.md.

mod library_common;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use drydock::document::Document;
use drydock::editor::Editor;
use drydock::library_source::{LibrarySource, import_library_component, mark_component_textures};
use drydock::model_source::ModelSource;
use drydock::texture_fetch::{fetch_textures, missing_textures, set_texture_files};
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_library::cache::ManualClock;
use drydock_library::fake::FakeServer;
use drydock_library::{BlobHash, FileEntry, Handshake, Kind, Version};
use glam::DVec2;
use library_common::*;

const LEG: &str = "component/furniture/leg-wood";

struct Shop {
    server: Arc<FakeServer>,
    root: PathBuf,
    source: LibrarySource,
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
    let source = make_source(&server, &root, &clock);
    Shop {
        server,
        root,
        source,
        clock,
        grain,
    }
}

impl Shop {
    fn entry(&self) -> drydock::model_source::SourceEntry {
        self.source
            .list("")
            .unwrap()
            .into_iter()
            .find(|e| e.id.starts_with(&format!("{LEG}#")))
            .expect("leg listed")
    }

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

fn insert(shop: &Shop, editor: &mut Editor, model: &mut Model) -> DefinitionId {
    import_library_component(editor, model, &shop.source, &shop.entry()).unwrap()
}

// ---- importing ----

#[test]
fn an_imported_components_texture_is_a_library_reference_with_its_file() {
    let shop = shop();
    let mut model = Model::new();
    insert(&shop, &mut Editor::new(), &mut model);

    let (id, walnut) = shop.walnut(&model);
    let texture = walnut.texture.expect("textured");
    assert_eq!(
        texture.blob,
        Some(TextureBlob::new(&shop.grain_hash(), "grain.png"))
    );
    assert_eq!(texture.size, DVec2::new(0.5, 0.25));
    // Still shows right away: the file in this computer's cache.
    let file = texture.local_file().expect("a local file");
    assert!(file.starts_with(shop.root.to_str().unwrap()), "{file}");
    assert_eq!(fs::read(file).unwrap(), shop.grain);
    // The material says which library to ask.
    assert_eq!(
        model.source(SourceTarget::Material(id)),
        Some(&Source::new(LIB, LEG, "2"))
    );
    assert!(missing_textures(&model).is_empty(), "nothing to fetch yet");
}

#[test]
fn inserting_the_item_again_reuses_the_definition_and_its_material() {
    let shop = shop();
    let mut model = Model::new();
    let mut editor = Editor::new();
    let first = insert(&shop, &mut editor, &mut model);
    let materials = model.materials().count();
    let second = insert(&shop, &mut editor, &mut model);
    assert_eq!(first, second);
    assert_eq!(model.materials().count(), materials, "no duplicate");
}

// ---- saving and opening ----

#[test]
fn the_saved_model_has_no_cache_path_and_names_the_blob() {
    let shop = shop();
    let mut document = Document::new_empty();
    insert(&shop, &mut Editor::new(), document.kernel.as_mut().unwrap());
    let dir = temp_dir("save");
    let file = document.save_as(&dir.join("table.drydock")).unwrap();
    let text = fs::read_to_string(&file).unwrap();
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
    assert!(!text.contains("textures/grain.png"), "{text}");
}

#[test]
fn opening_the_saved_model_with_an_empty_cache_gets_the_texture_from_the_library() {
    let shop = shop();
    let mut document = Document::new_empty();
    insert(&shop, &mut Editor::new(), document.kernel.as_mut().unwrap());
    let dir = temp_dir("elsewhere");
    let file = document.save_as(&dir.join("table.drydock")).unwrap();

    // Another computer: its own cache folders, the same library.
    let other = Arc::new(make_source(&shop.server, &temp_dir("other"), &shop.clock));
    let mut opened = Document::open(&file).unwrap();
    let model = opened.kernel.as_mut().unwrap();
    let (_, walnut) = shop.walnut(model);
    assert_eq!(walnut.texture.as_ref().unwrap().local_file(), None);

    let missing = missing_textures(model);
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0].library, LIB);
    assert_eq!(missing[0].sha256, shop.grain_hash());
    assert_eq!(missing[0].file, "grain.png");

    let fetched = fetch_textures(&[other], &missing);
    assert_eq!(fetched.failed, Vec::<String>::new());
    assert_eq!(fetched.found.len(), 1);
    assert_eq!(fs::read(&fetched.found[0].1).unwrap(), shop.grain);
    assert_eq!(set_texture_files(model, &fetched.found), 1);
    assert!(missing_textures(model).is_empty());
    let (_, walnut) = shop.walnut(model);
    assert!(walnut.texture.unwrap().local_file().is_some());
}

// ---- mark_component_textures ----

fn file(bytes: &[u8]) -> FileEntry {
    FileEntry {
        sha256: BlobHash::of(bytes),
        size: bytes.len() as u64,
    }
}

fn version_with(files: &[(&str, &[u8])]) -> Version {
    let mut v = version(LEG, 1, Kind::Component, &[], serde_json::json!({}), None);
    for (path, bytes) in files {
        v.files.insert(path.to_string(), file(bytes));
    }
    v
}

fn textured(model: &mut Model, name: &str, path: &str) -> MaterialId {
    let mut material = Material::new(name, [0.5, 0.5, 0.5, 1.0]);
    material.texture = Some(Texture::new(path, DVec2::ONE));
    model.add_material(material, &mut ModelEdit::new())
}

#[test]
fn only_textures_that_are_files_of_the_version_become_references() {
    let folder = temp_dir("mark");
    let version = version_with(&[
        ("model.drydock", b"m"),
        ("textures/grain.png", b"grain"),
        ("deep/er/plank.JPG", b"plank"),
        ("textures/notes.txt", b"txt"),
        ("thumb.png", b"thumb"),
    ]);
    let from = Source::new(LIB, LEG, "1");
    let mut model = Model::new();
    let at = |p: &str| folder.join(p).to_string_lossy().into_owned();
    let grain = textured(&mut model, "grain", &at("textures/grain.png"));
    let plank = textured(&mut model, "plank", &at("deep/er/plank.JPG"));
    let outside = textured(&mut model, "outside", "/elsewhere/textures/grain.png");
    let unlisted = textured(&mut model, "unlisted", &at("textures/other.png"));
    let text = textured(&mut model, "text", &at("textures/notes.txt"));
    let thumb = textured(&mut model, "thumb", &at("thumb.png"));
    let plain = model.add_material(Material::new("plain", [1.0; 4]), &mut ModelEdit::new());
    let own = textured(&mut model, "own source", &at("textures/grain.png"));
    let theirs = Source::new(LIB, "material/other", "3");
    model
        .set_source(
            SourceTarget::Material(own),
            Some(theirs.clone()),
            &mut ModelEdit::new(),
        )
        .unwrap();

    let changed = mark_component_textures(&mut model, &folder, &version, &from);
    assert_eq!(changed, 3);

    let blob = |id| {
        model
            .material(id)
            .unwrap()
            .texture
            .as_ref()
            .unwrap()
            .blob
            .clone()
    };
    assert_eq!(
        blob(grain),
        Some(TextureBlob::new(
            BlobHash::of(b"grain").as_str(),
            "grain.png"
        ))
    );
    assert_eq!(
        blob(plank),
        Some(TextureBlob::new(
            BlobHash::of(b"plank").as_str(),
            "plank.JPG"
        ))
    );
    for id in [outside, unlisted, text, thumb] {
        assert_eq!(blob(id), None);
        assert_eq!(model.source(SourceTarget::Material(id)), None);
    }
    assert!(model.material(plain).unwrap().texture.is_none());
    assert_eq!(model.source(SourceTarget::Material(grain)), Some(&from));
    assert_eq!(model.source(SourceTarget::Material(plank)), Some(&from));
    // A material with its own source keeps it, and still becomes a reference.
    assert!(blob(own).is_some());
    assert_eq!(model.source(SourceTarget::Material(own)), Some(&theirs));
    // The local path stays, so the texture shows now.
    assert_eq!(
        model
            .material(grain)
            .unwrap()
            .texture
            .as_ref()
            .unwrap()
            .path,
        at("textures/grain.png")
    );
}

#[test]
fn marking_twice_changes_nothing_the_second_time() {
    let folder = temp_dir("mark-twice");
    let version = version_with(&[("textures/grain.png", b"grain")]);
    let from = Source::new(LIB, LEG, "1");
    let mut model = Model::new();
    textured(
        &mut model,
        "grain",
        &folder.join("textures/grain.png").to_string_lossy(),
    );
    assert_eq!(
        mark_component_textures(&mut model, &folder, &version, &from),
        1
    );
    assert_eq!(
        mark_component_textures(&mut model, &folder, &version, &from),
        0
    );
}
