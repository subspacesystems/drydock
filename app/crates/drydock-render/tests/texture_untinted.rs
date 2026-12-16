// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-texture-untinted: a face whose texture loaded shows the texture's own colors; the
//! material's color shows only without a loaded texture (`docs/specs/m14-texture-untinted.md`).
//! Headless on lavapipe like `overhang_render.rs`.

use std::path::{Path, PathBuf};

use drydock_dae::{Aabb, Batch, FlatScene, Material};
use drydock_render::{Style, render_headless};
use drydock_view::{Camera, Projection, StandardView};
use glam::DVec3;

const W: u32 = 32;
const H: u32 = 32;

fn temp_png(name: &str, rgba: [u8; 4]) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("drydock-texuntinted-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba(rgba))
        .save(&path)
        .unwrap();
    path
}

fn material(color: [f32; 4], texture: Option<&Path>, opacity: f32) -> Material {
    Material {
        id: "m".into(),
        name: "m".into(),
        color,
        texture: texture.map(Path::to_path_buf),
        opacity,
        unlit: true,
    }
}

/// A 2 x 2 square facing up that fills the view.
fn scene(m: Material) -> FlatScene {
    FlatScene {
        materials: vec![m],
        batches: vec![Batch {
            material: Some(0),
            positions: vec![
                [-1.0, -1.0, 0.0],
                [1.0, -1.0, 0.0],
                [1.0, 1.0, 0.0],
                [-1.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            texcoords: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
        }],
        lines: vec![],
        bounds: Some(Aabb {
            min: [-1.0, -1.0, 0.0],
            max: [1.0, 1.0, 0.0],
        }),
    }
}

fn camera() -> Camera {
    let mut c = Camera {
        target: DVec3::ZERO,
        distance: 5.0,
        yaw: 0.0,
        pitch: 0.0,
        fov_y: 35f64.to_radians(),
        projection: Projection::Parallel,
    };
    c.set_standard_view(StandardView::Top);
    c
}

fn center(s: &FlatScene) -> [u8; 4] {
    let (img, _) = render_headless(s, &camera(), W, H, &Style::default())
        .expect("headless device (lavapipe) available");
    img.get_pixel(W / 2, H / 2).0
}

fn near(got: [u8; 4], want: [u8; 3], tolerance: u8) -> bool {
    (0..3).all(|i| got[i].abs_diff(want[i]) <= tolerance)
}

#[test]
fn a_dark_color_with_a_bright_texture_shows_the_texture() {
    // Dark brown color, as a library material keeps next to its texture.
    let path = temp_png("bright", [200, 150, 100, 255]);
    let got = center(&scene(material([0.35, 0.2, 0.1, 1.0], Some(&path), 1.0)));
    assert!(
        near(got, [200, 150, 100], 12),
        "texel colors expected, got {got:?}"
    );
}

#[test]
fn a_texture_with_a_white_color_is_unchanged() {
    let path = temp_png("white", [200, 150, 100, 255]);
    let got = center(&scene(material([1.0, 1.0, 1.0, 1.0], Some(&path), 1.0)));
    assert!(
        near(got, [200, 150, 100], 12),
        "texel colors expected, got {got:?}"
    );
}

#[test]
fn a_missing_texture_file_shows_the_color() {
    let path = temp_png("gone", [200, 150, 100, 255]);
    std::fs::remove_file(&path).unwrap();
    let got = center(&scene(material([0.0, 0.0, 1.0, 1.0], Some(&path), 1.0)));
    assert!(
        near(got, [0, 0, 255], 12),
        "the color expected, got {got:?}"
    );
}

#[test]
fn an_untextured_material_shows_its_color() {
    let got = center(&scene(material([1.0, 0.0, 0.0, 1.0], None, 1.0)));
    assert!(
        near(got, [255, 0, 0], 12),
        "the color expected, got {got:?}"
    );
}

#[test]
fn a_textured_material_keeps_its_opacity() {
    // Half opacity over the default background: lighter than the texel's own dark color.
    let path = temp_png("alpha", [0, 0, 0, 255]);
    let got = center(&scene(material([0.9, 0.9, 0.9, 1.0], Some(&path), 0.5)));
    assert!(
        got[0] > 20,
        "the background must show through a half-open texture, got {got:?}"
    );
    assert!(
        got[0] < 240,
        "the black texel must still darken it, got {got:?}"
    );
}
