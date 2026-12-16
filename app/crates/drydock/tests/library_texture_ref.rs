// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-texture-ref: a library material's texture is kept and saved as a reference to
//! its library blob, never as a path into this computer's library cache.
//! See docs/specs/m14-library-texture-ref.md.

mod library_common;

use std::fs;
use std::path::PathBuf;

use drydock::document::Document;
use drydock::editor::Editor;
use drydock::materials_panel::MaterialForm;
use drydock_kernel::format;
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_library::{BlobHash, Kind};
use glam::DVec2;
use library_common::*;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-texref-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn only_texture(model: &Model) -> Texture {
    let textured: Vec<Texture> = model
        .materials()
        .filter_map(|(_, m)| m.texture.clone())
        .collect();
    assert_eq!(textured.len(), 1, "{textured:?}");
    textured.into_iter().next().unwrap()
}

fn library_oak(path: &str) -> Material {
    let mut texture = Texture::library(TextureBlob::new(SHA, "oak.png"), DVec2::new(0.6, 0.3));
    texture.path = path.to_string();
    let mut material = Material::new("Oak", [0.75, 0.5, 0.25, 1.0]);
    material.texture = Some(texture);
    material
}

fn oak_source() -> Source {
    Source::new("official", "oak-white", "2")
}

fn model_with_oak(path: &str) -> (Model, MaterialId) {
    let mut model = Model::new();
    let id = model.add_material(library_oak(path), &mut ModelEdit::new());
    model
        .set_source(
            SourceTarget::Material(id),
            Some(oak_source()),
            &mut ModelEdit::new(),
        )
        .unwrap();
    (model, id)
}

// ---- from the library ----

#[test]
fn a_library_material_carries_its_blob_and_its_local_file() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let texture = got.material.texture.expect("texture");
    let hash = BlobHash::of(&w.oak_png);
    assert_eq!(
        texture.blob,
        Some(TextureBlob::new(hash.as_str(), "oak.png")),
        "the hash of the image and its file name in the item"
    );
    // The app still shows the file it already has.
    let expected = w
        .files
        .join("textures")
        .join(format!("{}.png", hash.as_str()));
    assert_eq!(texture.local_file().map(PathBuf::from), Some(expected));
    assert_eq!(texture.size, DVec2::new(0.6, 0.3));
}

#[test]
fn a_model_with_a_library_material_saves_no_cache_path() {
    let w = world();
    let mut editor = Editor::new();
    let mut document = Document::new_empty();
    let oak = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    editor
        .add_library_material(document.kernel.as_mut().unwrap(), oak.material, oak.source)
        .unwrap();

    let dir = scratch("save");
    let file = document.save_as(&dir.join("cabinet.drydock")).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let hash = BlobHash::of(&w.oak_png);
    assert!(text.starts_with("drydock-model 11\n"), "{text}");
    assert!(
        text.lines().any(|l| l.ends_with(&format!(
            "\"White oak\" library \"{}\" \"oak.png\" 0.6 0.3",
            hash.as_str()
        ))),
        "{text}"
    );
    assert!(!text.contains("textures/"), "no cache path: {text}");
    assert!(
        !text.contains(&w.root.to_string_lossy().into_owned()),
        "{text}"
    );

    // The document in memory still has this computer's file.
    let kept = only_texture(document.kernel.as_ref().unwrap());
    assert!(kept.local_file().is_some());
}

// ---- opening and saving files ----

#[test]
fn opening_a_library_texture_keeps_the_reference_without_a_file() {
    let dir = scratch("open");
    let (model, _) = model_with_oak("/somewhere/else/oak.png");
    let file = dir.join("model.drydock");
    format::save(&model, &file).unwrap();

    let mut document = Document::open(&file).unwrap();
    let texture = only_texture(document.kernel.as_ref().unwrap());
    assert_eq!(texture.blob, Some(TextureBlob::new(SHA, "oak.png")));
    assert_eq!(
        texture.path, "",
        "no file on this computer, and not the folder"
    );
    assert_eq!(texture.local_file(), None);
    // The viewport draws the material's color: no texture to load.
    assert_eq!(document.scene.materials.len(), 1);
    assert_eq!(document.scene.materials[0].texture, None);

    // Saved to another folder, the reference is unchanged.
    let other = scratch("open-other").join("nested");
    fs::create_dir_all(&other).unwrap();
    let again = document.save_as(&other.join("copy.drydock")).unwrap();
    assert_eq!(
        fs::read_to_string(&again).unwrap(),
        fs::read_to_string(&file).unwrap()
    );
}

#[test]
fn an_old_file_with_a_cache_path_opens_as_a_reference() {
    let dir = scratch("v10");
    let cache = dir.join("home/.cache/drydock/library/files/textures");
    fs::create_dir_all(&cache).unwrap();
    let image = cache.join(format!("{SHA}.png"));
    fs::write(&image, png(4, 4)).unwrap();
    let models = dir.join("models");
    fs::create_dir_all(&models).unwrap();
    let file = models.join("old.drydock");
    fs::write(
        &file,
        format!(
            "drydock-model 10
material 0 0.75 0.5 0.25 1 \"Oak\" \"../home/.cache/drydock/library/files/textures/{SHA}.png\" 0.6 0.3
source material 0 \"official\" \"oak-white\" \"2\"
body root
end
"
        ),
    )
    .unwrap();

    let mut document = Document::open(&file).unwrap();
    let texture = only_texture(document.kernel.as_ref().unwrap());
    assert_eq!(
        texture.blob,
        Some(TextureBlob::new(SHA, &format!("{SHA}.png")))
    );
    // The path resolves against the file's folder as before, so this computer still shows it.
    assert_eq!(
        texture.local_file().map(|p| fs::canonicalize(p).unwrap()),
        Some(fs::canonicalize(&image).unwrap())
    );
    assert_eq!(
        document.scene.materials[0]
            .texture
            .as_ref()
            .map(|p| fs::canonicalize(p).unwrap()),
        Some(fs::canonicalize(&image).unwrap())
    );

    let saved = document.save().unwrap();
    let text = fs::read_to_string(saved).unwrap();
    assert_eq!(
        text,
        format!(
            "drydock-model 11
material 0 0.75 0.5 0.25 1 \"Oak\" library \"{SHA}\" \"{SHA}.png\" 0.6 0.3
source material 0 \"official\" \"oak-white\" \"2\"
body root
end
"
        )
    );
}

#[test]
fn the_users_own_textures_still_save_relative_to_the_file() {
    let dir = scratch("own");
    let mut document = Document::new_empty();
    let mut brick = Material::new("Brick", [1.0, 1.0, 1.0, 1.0]);
    brick.texture = Some(Texture::new(
        &dir.join("tex/brick.png").to_string_lossy(),
        DVec2::new(1.0, 0.25),
    ));
    document
        .kernel
        .as_mut()
        .unwrap()
        .add_material(brick, &mut ModelEdit::new());
    let file = document.save_as(&dir.join("wall.drydock")).unwrap();
    let back = format::load(&file).unwrap();
    assert_eq!(
        only_texture(&back),
        Texture::new("tex/brick.png", DVec2::new(1.0, 0.25))
    );
}

// ---- editing a library material ----

fn edit_color(model: &mut Model, id: MaterialId, editor: &mut Editor) {
    let mut form = MaterialForm::edit(id, model.material(id).unwrap());
    form.color = [0.9, 0.1, 0.1];
    form.name = "Red oak".into();
    let material = form.material().expect("a valid form");
    assert!(editor.edit_material(model, id, material));
}

#[test]
fn editing_a_library_materials_color_keeps_its_texture_reference() {
    let file = std::env::temp_dir().join(format!("{SHA}.png"));
    let (mut model, id) = model_with_oak(&file.to_string_lossy());
    let mut editor = Editor::new();
    edit_color(&mut model, id, &mut editor);
    let material = model.material(id).unwrap();
    assert_eq!(material.name, "Red oak");
    assert_eq!(material.color, [0.9, 0.1, 0.1, 1.0]);
    assert_eq!(
        material.texture,
        library_oak(&file.to_string_lossy()).texture
    );
    assert!(
        format::to_text(&model)
            .unwrap()
            .starts_with("drydock-model 11\n")
    );
}

#[test]
fn editing_a_library_material_without_its_file_keeps_its_texture_reference() {
    let (mut model, id) = model_with_oak("");
    let mut editor = Editor::new();
    edit_color(&mut model, id, &mut editor);
    let material = model.material(id).unwrap();
    assert_eq!(material.color, [0.9, 0.1, 0.1, 1.0]);
    assert_eq!(material.texture, library_oak("").texture);
}

#[test]
fn choosing_another_image_makes_it_the_users_own_texture() {
    let (mut model, id) = model_with_oak("/cache/oak.png");
    let mut editor = Editor::new();
    let mut form = MaterialForm::edit(id, model.material(id).unwrap());
    form.texture = "/home/me/my-oak.png".into();
    assert!(editor.edit_material(&mut model, id, form.material().unwrap()));
    assert_eq!(
        model.material(id).unwrap().texture,
        Some(Texture::new("/home/me/my-oak.png", DVec2::new(0.6, 0.3)))
    );
}
