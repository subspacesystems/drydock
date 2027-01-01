// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-sample-assets: the test library's wood textures, materials, stock defaults and the
//! materials its components carry in their model files.
#![cfg(not(windows))]
#![allow(dead_code)]

#[path = "../examples/test_server/sample.rs"]
mod sample;
#[path = "../examples/test_server/server.rs"]
mod server;

use std::collections::HashSet;
use std::sync::Arc;

use drydock_kernel::model::{BodyId, Model};
use drydock_library::{BlobHash, Client, Id, Kind, Version};
use drydock_net::TlsTransport;
use sample::*;
use serde_json::Value;

const WOODS: [&str; 3] = [WALNUT, PINE, BIRCH_PLY];

fn client(server: &server::TestServer) -> Client {
    let transport = Arc::new(TlsTransport::new().allowing_http());
    Client::connect(transport, &server.url(), "0.15.0").expect("connect")
}

fn id(s: &str) -> Id {
    Id::new(s).unwrap()
}

fn version(client: &Client, item: &str) -> Version {
    client.item(&id(item)).expect(item).version
}

fn pair(value: &Value) -> [f64; 2] {
    let list = value.as_array().expect("an array");
    assert_eq!(list.len(), 2);
    [list[0].as_f64().unwrap(), list[1].as_f64().unwrap()]
}

fn color(value: &Value) -> [f64; 4] {
    let list = value.as_array().expect("an array");
    assert_eq!(list.len(), 4);
    std::array::from_fn(|i| list[i].as_f64().unwrap())
}

/// The decoded texture of a material item, and its PNG's byte length.
fn texture_of(client: &Client, item: &str) -> (image::RgbaImage, usize) {
    let version = version(client, item);
    let path = version.attributes["texture"].as_str().expect("a texture");
    let bytes = client.file(&version, path).expect("texture file");
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .expect("a PNG")
        .to_rgba8();
    (image, bytes.len())
}

fn luma(p: &image::Rgba<u8>) -> f64 {
    0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2])
}

fn mean_color(image: &image::RgbaImage) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for p in image.pixels() {
        for c in 0..3 {
            sum[c] += f64::from(p[c]);
        }
    }
    let n = f64::from(image.width() * image.height());
    sum.map(|s| s / n)
}

/// Mean absolute difference over the three color channels between the pixels at `(x, y)` and
/// `(x + dx, y + dy)` taken modulo the size, over every `(x, y)` where `keep(x, y)` holds.
fn mean_step(image: &image::RgbaImage, dx: u32, dy: u32, keep: impl Fn(u32, u32) -> bool) -> f64 {
    let (w, h) = image.dimensions();
    let (mut sum, mut n) = (0.0, 0.0);
    for y in 0..h {
        for x in 0..w {
            if !keep(x, y) {
                continue;
            }
            let a = image.get_pixel(x, y);
            let b = image.get_pixel((x + dx) % w, (y + dy) % h);
            for c in 0..3 {
                sum += (f64::from(a[c]) - f64::from(b[c])).abs();
            }
            n += 3.0;
        }
    }
    sum / n
}

#[test]
fn wood_textures_are_large_square_pngs_covering_sixty_centimeters() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in WOODS {
        let (image, len) = texture_of(&client, item);
        assert_eq!(image.dimensions(), (TEXTURE_PX, TEXTURE_PX), "{item}");
        assert_eq!(TEXTURE_PX, 1024);
        assert!(len < 6 * 1024 * 1024, "{item}: {len} bytes is too big");
        let version = version(&client, item);
        assert_eq!(
            pair(&version.attributes["texture_size_m"]),
            [0.6, 0.6],
            "{item}"
        );
        assert_eq!(TEXTURE_SIZE_M, [0.6, 0.6]);
        version.validate().unwrap();
    }
}

#[test]
fn wood_textures_are_smooth_not_blocky() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in WOODS {
        let (image, _) = texture_of(&client, item);
        let colors: HashSet<[u8; 3]> = image.pixels().map(|p| [p[0], p[1], p[2]]).collect();
        assert!(colors.len() > 2000, "{item}: only {} colors", colors.len());
        // Neighbors are close: no pixel-sized steps like the old 6 px stripes.
        let step = mean_step(&image, 1, 0, |_, _| true).max(mean_step(&image, 0, 1, |_, _| true));
        assert!(step < 12.0, "{item}: neighbors differ by {step}");
        let spread = {
            let mean = image.pixels().map(luma).sum::<f64>() / f64::from(TEXTURE_PX * TEXTURE_PX);
            (image
                .pixels()
                .map(|p| (luma(p) - mean).powi(2))
                .sum::<f64>()
                / f64::from(TEXTURE_PX * TEXTURE_PX))
            .sqrt()
        };
        assert!(spread > 4.0, "{item}: flat (spread {spread})");
        assert!(image.pixels().all(|p| p[3] == 255), "{item}: not opaque");
    }
}

#[test]
fn wood_textures_tile_without_a_seam() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in WOODS {
        let (image, _) = texture_of(&client, item);
        let (w, h) = image.dimensions();
        // The step across the wrap-around is no bigger than an ordinary step.
        let inner_x = mean_step(&image, 1, 0, |x, _| x != w - 1);
        let wrap_x = mean_step(&image, 1, 0, |x, _| x == w - 1);
        assert!(
            wrap_x <= 2.0 * inner_x + 1.0,
            "{item}: x seam {wrap_x} vs {inner_x}"
        );
        let inner_y = mean_step(&image, 0, 1, |_, y| y != h - 1);
        let wrap_y = mean_step(&image, 0, 1, |_, y| y == h - 1);
        assert!(
            wrap_y <= 2.0 * inner_y + 1.0,
            "{item}: y seam {wrap_y} vs {inner_y}"
        );
    }
}

#[test]
fn wood_grain_runs_along_x() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in WOODS {
        let (image, _) = texture_of(&client, item);
        // Along the grain the color changes slowly; across it, faster.
        let along = mean_step(&image, 8, 0, |_, _| true);
        let across = mean_step(&image, 0, 8, |_, _| true);
        assert!(
            along < 0.6 * across,
            "{item}: along {along}, across {across}"
        );
    }
}

#[test]
fn wood_colors_look_like_their_wood() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let mean = |item| mean_color(&texture_of(&client, item).0);
    let walnut = mean(WALNUT);
    let pine = mean(PINE);
    let birch = mean(BIRCH_PLY);
    let l = |c: [f64; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    assert!(
        l(walnut) < 110.0 && walnut[0] > walnut[2] + 15.0,
        "walnut {walnut:?}"
    );
    assert!(l(pine) > 150.0 && pine[0] > pine[2] + 30.0, "pine {pine:?}");
    assert!(
        l(birch) > 170.0 && l(birch) > l(pine) - 5.0,
        "birch {birch:?}"
    );
    assert!(l(walnut) + 40.0 < l(pine), "walnut is darker than pine");
}

#[test]
fn textures_are_the_same_every_time() {
    let first = server::TestServer::start(0).unwrap();
    let second = server::TestServer::start(0).unwrap();
    let (a, b) = (client(&first), client(&second));
    for item in WOODS {
        let hash = |client: &Client| {
            let version = version(client, item);
            let path = version.attributes["texture"].as_str().unwrap().to_owned();
            version.files[&path].sha256.clone()
        };
        assert_eq!(hash(&a), hash(&b), "{item}");
    }
    assert_eq!(
        BlobHash::of(&walnut_texture()),
        BlobHash::of(&walnut_texture())
    );
    assert_eq!(pine_texture(), pine_texture());
    assert_eq!(birch_texture(), birch_texture());
}

#[test]
fn the_three_woods_are_different_images() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let hashes: HashSet<_> = WOODS
        .iter()
        .map(|item| {
            let version = version(&client, item);
            let path = version.attributes["texture"].as_str().unwrap().to_owned();
            version.files[&path].sha256.to_string()
        })
        .collect();
    assert_eq!(hashes.len(), 3);
}

#[test]
fn materials_are_wood_textured_paint_and_a_plain_metal() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in WOODS {
        let version = version(&client, item);
        assert_eq!(version.kind, Kind::Material, "{item}");
        for channel in color(&version.attributes["color"]) {
            assert!((0.0..=1.0).contains(&channel), "{item}");
        }
        assert!(version.attributes.contains_key("texture"), "{item}");
    }
    let brass = version(&client, BRASS);
    assert_eq!(brass.kind, Kind::Material);
    let c = color(&brass.attributes["color"]);
    assert!(
        c[0] > c[2] + 0.2 && c[3] == 1.0,
        "brass is a golden color: {c:?}"
    );
    assert!(!brass.attributes.contains_key("texture"));
    assert!(!brass.attributes.contains_key("texture_size_m"));
    let blue = version(&client, BLUE_PAINT);
    assert!(!blue.attributes.contains_key("texture"));
    assert_eq!(color(&blue.attributes["color"]), [0.1, 0.3, 0.8, 1.0]);
    // Each item has a checked thumbnail still.
    for item in [BRASS, PINE, BIRCH_PLY] {
        assert!(version_has_thumb(&client, item), "{item}");
    }
}

fn version_has_thumb(client: &Client, item: &str) -> bool {
    version(client, item).files.contains_key("thumb.png")
}

#[test]
fn stock_items_name_a_default_material_that_exists() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for (stock, material) in [(PINE_1X4, PINE), (PLY_3_4, BIRCH_PLY)] {
        let version = version(&client, stock);
        let named = version.attributes["default_material"]
            .as_str()
            .unwrap_or_else(|| panic!("{stock} has no default_material"));
        assert_eq!(named, material, "{stock}");
        let target = client.item(&id(named)).expect("the material resolves");
        assert_eq!(target.item.kind, Kind::Material);
        assert!(version.validate().is_ok());
    }
}

/// The model of a component item, with the version it came from.
fn component(client: &Client, item: &str) -> (Model, Version) {
    let version = version(client, item);
    let bytes = client.file(&version, "model.drydock").expect(item);
    let model = drydock_kernel::format::from_text(std::str::from_utf8(&bytes).unwrap())
        .unwrap_or_else(|e| panic!("{item}: {e:?}"));
    (model, version)
}

/// Every face of the component's definition has a material on both sides: all the same one.
fn the_one_material(model: &Model, item: &str) -> drydock_kernel::model::Material {
    let (_, instance) = model.root().instances().next().expect("an instance");
    let body = model
        .body(BodyId::Definition(instance.definition))
        .expect("definition");
    let mut seen = HashSet::new();
    let mut faces = 0;
    for (face, _) in body.geometry().faces() {
        let materials = body.face_materials(face);
        let front = materials
            .front
            .unwrap_or_else(|| panic!("{item}: face without material"));
        let back = materials
            .back
            .unwrap_or_else(|| panic!("{item}: face without back material"));
        seen.insert(front);
        seen.insert(back);
        faces += 1;
    }
    assert!(faces > 0, "{item}");
    assert_eq!(seen.len(), 1, "{item}: one material on every face");
    model
        .material(*seen.iter().next().unwrap())
        .unwrap()
        .clone()
}

#[test]
fn legs_are_walnut_with_their_texture_in_the_version() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let walnut = version(&client, WALNUT);
    let walnut_color = color(&walnut.attributes["color"]);
    for item in [ROUND_LEG, SQUARE_LEG] {
        let (model, version) = component(&client, item);
        let material = the_one_material(&model, item);
        assert_eq!(material.name, "Walnut", "{item}");
        for (a, b) in material.color.iter().zip(walnut_color) {
            assert!((f64::from(*a) - b).abs() < 1e-5, "{item}");
        }
        let texture = material.texture.expect("a texture");
        assert!(
            texture.blob.is_none(),
            "a file path in the model, as written"
        );
        assert!(
            !texture.path.starts_with('/') && !texture.path.contains(".."),
            "{item}"
        );
        assert_eq!(texture.size.to_array(), [0.6, 0.6], "{item}");
        let entry = version
            .files
            .get(&texture.path)
            .unwrap_or_else(|| panic!("{item}: {} is not a file of the version", texture.path));
        let bytes = client.file(&version, &texture.path).unwrap();
        assert_eq!(BlobHash::of(&bytes), entry.sha256);
        let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap();
        assert_eq!((image.width(), image.height()), (TEXTURE_PX, TEXTURE_PX));
        // The same picture the Walnut material item serves.
        let item_path = walnut.attributes["texture"].as_str().unwrap();
        assert_eq!(entry.sha256, walnut.files[item_path].sha256, "{item}");
    }
}

#[test]
fn the_hinge_is_brass_without_a_texture() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let brass = version(&client, BRASS);
    let brass_color = color(&brass.attributes["color"]);
    let (model, version) = component(&client, BUTT_HINGE);
    let material = the_one_material(&model, BUTT_HINGE);
    assert_eq!(material.name, "Brass");
    assert!(material.texture.is_none());
    for (a, b) in material.color.iter().zip(brass_color) {
        assert!((f64::from(*a) - b).abs() < 1e-5);
    }
    let names: Vec<&String> = version.files.keys().collect();
    assert!(
        names
            .iter()
            .all(|n| *n == "model.drydock" || *n == "thumb.png"),
        "no stray files: {names:?}"
    );
}

#[test]
fn components_keep_their_shape_and_one_instance() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in [ROUND_LEG, SQUARE_LEG, BUTT_HINGE] {
        let (model, _) = component(&client, item);
        assert_eq!(model.root().instances().count(), 1, "{item}");
        assert_eq!(model.definitions().count(), 1, "{item}");
    }
}

#[test]
fn the_refrigerator_carries_its_finish_on_the_instance() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let (model, version) = component(&client, "component/appliances/refrigerator");
    assert_eq!(model.root().instances().count(), 1);
    assert_eq!(model.definitions().count(), 1);
    let (_, instance) = model.root().instances().next().unwrap();
    let material = model
        .material(instance.material.expect("a finish on the instance"))
        .expect("the material");
    assert_eq!(material.name, "Stainless steel");
    assert!(material.texture.is_none());
    let body = model
        .body(BodyId::Definition(instance.definition))
        .expect("definition");
    assert!(body.geometry().faces().count() > 0);
    for (face, _) in body.geometry().faces() {
        let painted = body.face_materials(face);
        assert_eq!((painted.front, painted.back), (None, None));
    }
    assert!(version.files.contains_key("thumb.png"));
}
