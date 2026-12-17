// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-sample-thumbnails: the test library's thumbnails are pictures of its items.
#![cfg(not(windows))]
#![allow(dead_code)]

#[path = "../examples/test_server/sample.rs"]
mod sample;
#[path = "../examples/test_server/server.rs"]
mod server;

use std::collections::HashSet;
use std::sync::Arc;

use drydock_library::{Client, Id, Version};
use drydock_net::TlsTransport;
use image::RgbaImage;

const THUMB_PX: u32 = 128;

const ROUND_LEG: &str = "component/furniture/legs/round-leg";
const SQUARE_LEG: &str = "component/furniture/legs/square-leg";
const BUTT_HINGE: &str = "component/hardware/hinges/butt-hinge";
const WALNUT: &str = "material/wood/walnut";
const PINE: &str = "material/wood/pine";
const BIRCH_PLY: &str = "material/wood/birch-ply";
const BLUE_PAINT: &str = "material/paint/blue";
const BRASS: &str = "material/metal/brass";
const PINE_1X4: &str = "stock/us/lumber/1x4-pine";
const PLY_3_4: &str = "stock/us/sheet/ply-3-4";

const ALL: [&str; 10] = [
    ROUND_LEG, SQUARE_LEG, BUTT_HINGE, BRASS, BLUE_PAINT, BIRCH_PLY, PINE, WALNUT, PINE_1X4,
    PLY_3_4,
];
const OBJECTS: [&str; 5] = [ROUND_LEG, SQUARE_LEG, BUTT_HINGE, PINE_1X4, PLY_3_4];
const TEXTURED: [&str; 3] = [WALNUT, PINE, BIRCH_PLY];
const PLAIN: [&str; 2] = [BLUE_PAINT, BRASS];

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

fn thumb_bytes(client: &Client, item: &str) -> Vec<u8> {
    let version = version(client, item);
    client.file(&version, "thumb.png").expect(item).to_vec()
}

fn thumb(client: &Client, item: &str) -> RgbaImage {
    image::load_from_memory_with_format(&thumb_bytes(client, item), image::ImageFormat::Png)
        .unwrap_or_else(|e| panic!("{item}: {e}"))
        .to_rgba8()
}

fn texture_mean(client: &Client, item: &str) -> [f64; 3] {
    let version = version(client, item);
    let path = version.attributes["texture"].as_str().expect("a texture");
    let bytes = client.file(&version, path).expect("texture");
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    mean(image.pixels())
}

fn mean<'a>(pixels: impl Iterator<Item = &'a image::Rgba<u8>>) -> [f64; 3] {
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for p in pixels {
        for c in 0..3 {
            sum[c] += f64::from(p[c]);
        }
        n += 1.0;
    }
    sum.map(|s| s / n)
}

/// The pixels at least 8 px from every edge.
fn inner(image: &RgbaImage) -> Vec<image::Rgba<u8>> {
    let (w, h) = image.dimensions();
    let mut out = Vec::new();
    for y in 8..h - 8 {
        for x in 8..w - 8 {
            out.push(*image.get_pixel(x, y));
        }
    }
    out
}

fn is_background(p: &image::Rgba<u8>) -> bool {
    p[3] == 0 || (p[3] == 255 && p.0[..3].iter().all(|&c| c >= 225))
}

struct Object {
    /// Share of the picture covered by the object.
    cover: f64,
    /// Bounding box (min x, min y, max x, max y) of the object pixels.
    bbox: (u32, u32, u32, u32),
    colors: HashSet<[u8; 4]>,
    mean: [f64; 3],
}

fn object_stats(image: &RgbaImage) -> Object {
    let (w, h) = image.dimensions();
    let mut bbox = (u32::MAX, u32::MAX, 0, 0);
    let mut colors = HashSet::new();
    let mut objects = Vec::new();
    for (x, y, p) in image.enumerate_pixels() {
        if is_background(p) {
            continue;
        }
        bbox = (bbox.0.min(x), bbox.1.min(y), bbox.2.max(x), bbox.3.max(y));
        colors.insert(p.0);
        objects.push(*p);
    }
    Object {
        cover: objects.len() as f64 / f64::from(w * h),
        bbox,
        colors,
        mean: mean(objects.iter()),
    }
}

#[test]
fn every_thumbnail_is_a_128_pixel_png_and_all_differ() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let mut seen = HashSet::new();
    for item in ALL {
        let bytes = thumb_bytes(&client, item);
        assert!(bytes.len() < 200 * 1024, "{item}: {} bytes", bytes.len());
        let image = thumb(&client, item);
        assert_eq!(image.dimensions(), (THUMB_PX, THUMB_PX), "{item}");
        assert!(
            seen.insert(bytes),
            "{item} has the same picture as another item"
        );
    }
    assert_eq!(seen.len(), 10);
}

#[test]
fn thumbnails_are_the_same_on_every_server() {
    let a = server::TestServer::start(0).unwrap();
    let b = server::TestServer::start(0).unwrap();
    let (ca, cb) = (client(&a), client(&b));
    for item in ALL {
        assert_eq!(thumb_bytes(&ca, item), thumb_bytes(&cb, item), "{item}");
    }
}

#[test]
fn objects_sit_on_a_plain_background_and_fill_the_picture() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in OBJECTS {
        let image = thumb(&client, item);
        let last = THUMB_PX - 1;
        for (x, y) in [(0, 0), (last, 0), (0, last), (last, last)] {
            assert!(
                is_background(image.get_pixel(x, y)),
                "{item}: corner ({x}, {y}) is not background: {:?}",
                image.get_pixel(x, y)
            );
        }
        let o = object_stats(&image);
        assert!(
            o.cover > 0.02 && o.cover < 0.85,
            "{item}: cover {}",
            o.cover
        );
        let (x0, y0, x1, y1) = o.bbox;
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        assert!(
            (100..=124).contains(&w.max(h)),
            "{item}: bounding box {w}x{h} is not fitted"
        );
        let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
        assert!(
            cx.abs_diff(64) <= 6 && cy.abs_diff(64) <= 6,
            "{item}: off center ({cx}, {cy})"
        );
        assert!(o.colors.len() >= 2, "{item}: a single color");
    }
}

#[test]
fn legs_and_stock_show_their_faces_in_different_shades() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in [ROUND_LEG, SQUARE_LEG, PINE_1X4, PLY_3_4] {
        let o = object_stats(&thumb(&client, item));
        assert!(o.colors.len() >= 3, "{item}: {} colors", o.colors.len());
    }
}

#[test]
fn legs_are_drawn_tall() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in [ROUND_LEG, SQUARE_LEG] {
        let o = object_stats(&thumb(&client, item));
        let (x0, y0, x1, y1) = o.bbox;
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        assert!(h >= 3 * w, "{item}: {w}x{h} is not a tall thing");
    }
}

#[test]
fn objects_take_their_color_from_their_materials() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    // Walnut legs and wood stock are brown or yellow-brown: red above green above blue.
    for item in [ROUND_LEG, SQUARE_LEG, PINE_1X4, PLY_3_4] {
        let m = object_stats(&thumb(&client, item)).mean;
        assert!(m[0] > m[2] + 10.0, "{item}: mean {m:?} is not warm");
        assert!(m[0] >= m[1], "{item}: mean {m:?}");
    }
    // The brass hinge is golden: clearly more red and green than blue.
    let m = object_stats(&thumb(&client, BUTT_HINGE)).mean;
    assert!(m[0] > m[2] + 40.0 && m[1] > m[2] + 25.0, "hinge mean {m:?}");
    // A walnut leg is darker than the pine board.
    let luma = |m: [f64; 3]| 0.299 * m[0] + 0.587 * m[1] + 0.114 * m[2];
    let leg = luma(object_stats(&thumb(&client, ROUND_LEG)).mean);
    let pine = luma(object_stats(&thumb(&client, PINE_1X4)).mean);
    assert!(leg < pine, "leg {leg} should be darker than pine {pine}");
}

#[test]
fn textured_material_swatches_match_their_textures() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in TEXTURED {
        let image = thumb(&client, item);
        let pixels = inner(&image);
        let thumb_mean = mean(pixels.iter());
        let tex = texture_mean(&client, item);
        for c in 0..3 {
            assert!(
                (thumb_mean[c] - tex[c]).abs() <= 20.0,
                "{item}: channel {c}: swatch {thumb_mean:?} vs texture {tex:?}"
            );
        }
        let colors: HashSet<[u8; 4]> = pixels.iter().map(|p| p.0).collect();
        assert!(colors.len() >= 20, "{item}: only {} colors", colors.len());
        // Not a checker: no 8 px period flip in the horizontal direction.
        let flips = (0..THUMB_PX - 8)
            .filter(|&x| {
                let a = image.get_pixel(x, 64)[0] as i32;
                let b = image.get_pixel(x + 8, 64)[0] as i32;
                (a - b).abs() >= 30
            })
            .count();
        assert!(flips < 20, "{item}: looks like a checker ({flips})");
    }
}

#[test]
fn plain_material_swatches_are_their_flat_color() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for item in PLAIN {
        let version = version(&client, item);
        let list = version.attributes["color"].as_array().expect("color");
        let want: Vec<f64> = list.iter().map(|v| v.as_f64().unwrap() * 255.0).collect();
        let pixels = inner(&thumb(&client, item));
        let got = mean(pixels.iter());
        for c in 0..3 {
            assert!(
                (got[c] - want[c]).abs() <= 12.0,
                "{item}: channel {c}: swatch {got:?} vs color {want:?}"
            );
        }
        let colors: HashSet<[u8; 4]> = pixels.iter().map(|p| p.0).collect();
        assert!(
            colors.len() <= 8,
            "{item}: {} colors in a flat swatch",
            colors.len()
        );
        assert!(
            pixels.iter().all(|p| p[3] == 255),
            "{item}: swatch is opaque"
        );
    }
}
