// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-texture-ref: a library texture this computer has no file for draws as the
//! material's color. See docs/specs/m14-library-texture-ref.md.

use std::path::PathBuf;

use drydock_dae::kernel_scene;
use drydock_kernel::model::*;
use glam::DVec2;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn model_with(textures: &[Option<Texture>]) -> Model {
    let mut model = Model::new();
    for (i, texture) in textures.iter().enumerate() {
        let mut material = Material::new(&format!("M{i}"), [0.5, 0.25, 0.125, 1.0]);
        material.texture = texture.clone();
        model.add_material(material, &mut ModelEdit::new());
    }
    model
}

#[test]
fn a_library_texture_without_a_file_is_drawn_as_its_color() {
    let blob = TextureBlob::new(SHA, "oak.png");
    let mut fetched = Texture::library(blob.clone(), DVec2::new(0.6, 0.3));
    fetched.path = "/cache/oak.png".into();
    let model = model_with(&[
        Some(Texture::library(blob, DVec2::new(0.6, 0.3))),
        Some(fetched),
        Some(Texture::new("/home/me/brick.png", DVec2::ONE)),
        None,
    ]);
    let scene = kernel_scene(&model);
    let textures: Vec<Option<PathBuf>> =
        scene.materials.iter().map(|m| m.texture.clone()).collect();
    assert_eq!(
        textures,
        vec![
            None,
            Some(PathBuf::from("/cache/oak.png")),
            Some(PathBuf::from("/home/me/brick.png")),
            None,
        ]
    );
    assert_eq!(scene.materials[0].color, [0.5, 0.25, 0.125, 1.0]);
}
