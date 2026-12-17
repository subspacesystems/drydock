// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The test library's built-in data. Also compiled into `tests/test_server.rs`.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::OnceLock;

use drydock_kernel::board::{BoardParams, EndCut, PartParams, board_corners};
use drydock_kernel::format::to_text;
use drydock_kernel::model::{
    BodyId, DefinitionInfo, FaceMaterials, Instance, Material, Model, ModelEdit, Texture,
};
use drydock_kernel::stock_items::StockItem;
use drydock_kernel::topology::{EdgeUse, Face, FaceId, Loop};
use drydock_library::fake::FakeServer;
use drydock_library::{BlobHash, FileEntry, Handshake, Id, Item, Kind, Provenance, Version};
use glam::DVec2;
use serde_json::{Map, Value, json};

/// The handshake's `library` id (and so the app's cache id for it).
pub const LIBRARY_ID: &str = "local-test";

pub const ROUND_LEG: &str = "component/furniture/legs/round-leg";
pub const SQUARE_LEG: &str = "component/furniture/legs/square-leg";
pub const BUTT_HINGE: &str = "component/hardware/hinges/butt-hinge";
pub const WALNUT: &str = "material/wood/walnut";
pub const PINE: &str = "material/wood/pine";
pub const BIRCH_PLY: &str = "material/wood/birch-ply";
pub const BLUE_PAINT: &str = "material/paint/blue";
pub const BRASS: &str = "material/metal/brass";
pub const PINE_1X4: &str = "stock/us/lumber/1x4-pine";
pub const PLY_3_4: &str = "stock/us/sheet/ply-3-4";

/// All ten ids, in id order.
pub const ALL_IDS: [&str; 10] = [
    ROUND_LEG, SQUARE_LEG, BUTT_HINGE, BRASS, BLUE_PAINT, BIRCH_PLY, PINE, WALNUT, PINE_1X4,
    PLY_3_4,
];

/// The side of the square wood textures, in pixels.
pub const TEXTURE_PX: u32 = 1024;
/// The width and height one tile of a wood texture covers, in meters.
pub const TEXTURE_SIZE_M: [f64; 2] = [0.6, 0.6];

const INCH: f64 = 0.0254;

enum Shape {
    Box {
        x: f64,
        y: f64,
        z: f64,
    },
    Prism {
        radius: f64,
        height: f64,
        sides: usize,
    },
}

/// The material a component's faces carry, and the image file its texture names, if any: the
/// path within the model and of the version's files, and the meters one tile covers.
struct ComponentMaterial {
    name: &'static str,
    color: [f64; 4],
    texture: Option<(&'static str, Vec<u8>, [f64; 2])>,
}

fn png<F>(width: u32, height: u32, pixel: F) -> Vec<u8>
where
    F: Fn(u32, u32) -> [u8; 4],
{
    let image = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)));
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("encode png");
    out.into_inner()
}

fn thumbnail(color: [u8; 4]) -> Vec<u8> {
    png(64, 64, |x, y| {
        let stripe = ((x / 8 + y / 8) % 2) as u8;
        let shade = |channel: u8| channel.saturating_sub(stripe * 12);
        [shade(color[0]), shade(color[1]), shade(color[2]), color[3]]
    })
}

// -- Wood texture noise ----------------------------------------------------

/// A fixed-seed integer hash mapped to [0, 1): the only randomness in the textures, so every
/// server serves the same bytes.
fn noise_hash(ix: u64, iy: u64, seed: u64) -> f64 {
    let mut h = ix.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ iy.wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Smoothstep fade: flat at both ends, so the noise is smooth where cells meet.
fn fade(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Smoothstep of `t`, clamped to [0, 1].
fn smooth01(t: f64) -> f64 {
    fade(t.clamp(0.0, 1.0))
}

/// Value noise on a wrapping lattice: `cx` cells across the image and `cy` down it, both
/// dividing `TEXTURE_PX`, so the lattice meets itself at the edges and the noise tiles. `x` and
/// `y` are pixels and may run past an edge; the lattice wraps. The result is in [0, 1).
fn value_noise(x: f64, y: f64, cx: u32, cy: u32, seed: u64) -> f64 {
    let gx = x * f64::from(cx) / f64::from(TEXTURE_PX);
    let gy = y * f64::from(cy) / f64::from(TEXTURE_PX);
    let (cell_x, cell_y) = (gx.floor() as i64, gy.floor() as i64);
    let (fx, fy) = (fade(gx - cell_x as f64), fade(gy - cell_y as f64));
    let wrap = |v: i64, n: i64| v.rem_euclid(n) as u64;
    let x0 = wrap(cell_x, i64::from(cx));
    let y0 = wrap(cell_y, i64::from(cy));
    let x1 = wrap(cell_x + 1, i64::from(cx));
    let y1 = wrap(cell_y + 1, i64::from(cy));
    let mix = |a: f64, b: f64| a + (b - a) * fx;
    let top = mix(noise_hash(x0, y0, seed), noise_hash(x1, y0, seed));
    let bottom = mix(noise_hash(x0, y1, seed), noise_hash(x1, y1, seed));
    top + (bottom - top) * fy
}

/// A little per-pixel noise in [-2, 2): breaks up banding. Every pair of neighbours, across a
/// wrap or not, is equally likely to differ by this much, so it makes no seam.
fn fine_noise(x: u32, y: u32, seed: u64) -> f64 {
    noise_hash(u64::from(x), u64::from(y), seed) * 4.0 - 2.0
}

fn clamp255(value: f64) -> u8 {
    value.clamp(0.0, 255.0) as u8
}

const WALNUT_SEED: u64 = 0x5EA701;
const PINE_SEED: u64 = 0x91E502;
const BIRCH_SEED: u64 = 0x31E503;

/// Walnut: dark brown, long grain lines that wander slightly along the board, fine dark pores.
fn walnut_pixel(x: u32, y: u32) -> [u8; 4] {
    let xf = f64::from(x);
    let yf = f64::from(y);
    // The grain lines wander: a low-frequency periodic noise of x shifts where the grain reads.
    let warp = (value_noise(xf, 0.0, 2, 1, WALNUT_SEED + 1) - 0.5) * 48.0;
    // Stretched noise, few cells along x and many along y: long streaks running along x.
    let grain = value_noise(xf, yf + warp, 4, 64, WALNUT_SEED);
    let line = smooth01((grain - 0.52) * 4.0);
    // Fine pores: short dark streaks from a finer stretched noise.
    let pore = smooth01((value_noise(xf, yf, 16, 64, WALNUT_SEED + 2) - 0.72) * 6.0);
    let mottle = value_noise(xf, yf, 8, 32, WALNUT_SEED + 3);
    let shade = 1.0 - 0.42 * line - 0.16 * pore + 0.10 * (mottle - 0.5);
    [
        clamp255(104.0 * shade + fine_noise(x, y, WALNUT_SEED + 4)),
        clamp255(70.0 * shade + fine_noise(x, y, WALNUT_SEED + 5)),
        clamp255(46.0 * shade + fine_noise(x, y, WALNUT_SEED + 6)),
        255,
    ]
}

/// Pine: light yellow with darker growth rings, stripes across y that bend and space unevenly.
fn pine_pixel(x: u32, y: u32) -> [u8; 4] {
    let xf = f64::from(x);
    let yf = f64::from(y);
    // A periodic warp of x bends the rings and a slower wander spaces them unevenly. The ring
    // period divides the image, so the rings meet themselves at the edges.
    let warp = (value_noise(xf, 0.0, 4, 1, PINE_SEED + 1) - 0.5) * 60.0;
    let wander = (value_noise(xf, yf, 8, 8, PINE_SEED + 2) - 0.5) * 24.0;
    let period = f64::from(TEXTURE_PX) / 20.0;
    let angle = (yf + warp + wander) / period * std::f64::consts::TAU;
    // A smooth band per ring: narrow and dark at the ring, soft between rings.
    let band = (0.5 + 0.5 * angle.cos()).powi(3);
    // A soft stretched grain between the rings.
    let grain = value_noise(xf, yf, 4, 64, PINE_SEED);
    let shade = 1.0 - 0.18 * band - 0.04 * grain;
    [
        clamp255(214.0 * shade + fine_noise(x, y, PINE_SEED + 3)),
        clamp255(182.0 * shade + fine_noise(x, y, PINE_SEED + 4)),
        clamp255(126.0 * shade + fine_noise(x, y, PINE_SEED + 5)),
        255,
    ]
}

/// Birch ply face: pale with a soft, low-contrast grain.
fn birch_pixel(x: u32, y: u32) -> [u8; 4] {
    let xf = f64::from(x);
    let yf = f64::from(y);
    // Soft grain: stretched noise at a few scales, all slow along x.
    let fine_grain = value_noise(xf, yf, 4, 64, BIRCH_SEED);
    let soft = value_noise(xf, yf, 4, 16, BIRCH_SEED + 1);
    let mid = value_noise(xf, yf, 8, 32, BIRCH_SEED + 2);
    let shade = 1.0 - 0.12 * fine_grain - 0.08 * soft - 0.04 * mid;
    [
        clamp255(234.0 * shade + fine_noise(x, y, BIRCH_SEED + 3)),
        clamp255(223.0 * shade + fine_noise(x, y, BIRCH_SEED + 4)),
        clamp255(200.0 * shade + fine_noise(x, y, BIRCH_SEED + 5)),
        255,
    ]
}

static WALNUT_PNG: OnceLock<Vec<u8>> = OnceLock::new();
static PINE_PNG: OnceLock<Vec<u8>> = OnceLock::new();
static BIRCH_PNG: OnceLock<Vec<u8>> = OnceLock::new();
static WALNUT_AVG: OnceLock<[f64; 4]> = OnceLock::new();
static PINE_AVG: OnceLock<[f64; 4]> = OnceLock::new();
static BIRCH_AVG: OnceLock<[f64; 4]> = OnceLock::new();

/// The pixel function of a wood, and the cache its PNG bytes go in.
fn wood_asset(pixel: fn(u32, u32) -> [u8; 4], png_cache: &OnceLock<Vec<u8>>) -> Vec<u8> {
    png_cache
        .get_or_init(|| png(TEXTURE_PX, TEXTURE_PX, pixel))
        .clone()
}

/// The average color of a wood's pixels, in its cache. The material's `color` attribute is the
/// texture's average hue: the app draws the texture alone once loaded.
fn wood_average(pixel: fn(u32, u32) -> [u8; 4], cache: &OnceLock<[f64; 4]>) -> [f64; 4] {
    *cache.get_or_init(|| {
        let mut sum = [0.0; 3];
        for y in 0..TEXTURE_PX {
            for x in 0..TEXTURE_PX {
                let p = pixel(x, y);
                for c in 0..3 {
                    sum[c] += f64::from(p[c]);
                }
            }
        }
        let n = f64::from(TEXTURE_PX) * f64::from(TEXTURE_PX);
        [
            sum[0] / n / 255.0,
            sum[1] / n / 255.0,
            sum[2] / n / 255.0,
            1.0,
        ]
    })
}

pub fn walnut_texture() -> Vec<u8> {
    wood_asset(walnut_pixel, &WALNUT_PNG)
}

/// Pine: light yellow with darker growth rings; same size, tiling and grain direction as
/// `walnut_texture` (see `docs/specs/m14-library-sample-assets.md`).
pub fn pine_texture() -> Vec<u8> {
    wood_asset(pine_pixel, &PINE_PNG)
}

/// Birch ply face: pale with a soft grain; same size, tiling and grain direction as
/// `walnut_texture`.
pub fn birch_texture() -> Vec<u8> {
    wood_asset(birch_pixel, &BIRCH_PNG)
}

/// A native model with one definition holding `shape`, and one instance at the root's origin.
/// Every face of the definition carries `material` on both sides.
fn component_model(name: &str, shape: Shape, material: &ComponentMaterial) -> Model {
    // Take unit axes from a box the kernel itself builds, so this needs no geometry crate.
    let mut scratch = Model::new();
    let mut scratch_edit = ModelEdit::new();
    let stock = scratch
        .add_stock_item(StockItem::board("unit", 1.0, 1.0), &mut scratch_edit)
        .expect("add unit stock");
    let params = PartParams::Board(BoardParams::new(stock, 1.0));
    let size = scratch.board_size(&params).expect("unit board size");
    let corners = board_corners(size, &[EndCut::SQUARE; 2]);
    let origin = corners[0];
    let ex = (corners[1] - corners[0]).normalize();
    let ey = (corners[3] - corners[0]).normalize();
    let ez = (corners[4] - corners[0]).normalize();

    let (points, faces) = match shape {
        Shape::Box { x, y, z } => {
            let point = |a: f64, b: f64, c: f64| origin + ex * a + ey * b + ez * c;
            (
                vec![
                    point(0.0, 0.0, 0.0),
                    point(x, 0.0, 0.0),
                    point(x, y, 0.0),
                    point(0.0, y, 0.0),
                    point(0.0, 0.0, z),
                    point(x, 0.0, z),
                    point(x, y, z),
                    point(0.0, y, z),
                ],
                vec![
                    vec![0, 3, 2, 1],
                    vec![4, 5, 6, 7],
                    vec![0, 1, 5, 4],
                    vec![1, 2, 6, 5],
                    vec![2, 3, 7, 6],
                    vec![3, 0, 4, 7],
                ],
            )
        }
        Shape::Prism {
            radius,
            height,
            sides,
        } => {
            let mut points = Vec::with_capacity(sides * 2);
            for z in [0.0, height] {
                for i in 0..sides {
                    let angle = std::f64::consts::TAU * i as f64 / sides as f64;
                    points.push(
                        origin + ex * (radius * angle.cos()) + ey * (radius * angle.sin()) + ez * z,
                    );
                }
            }
            let mut faces = Vec::with_capacity(sides + 2);
            faces.push((0..sides).rev().collect::<Vec<_>>());
            faces.push((sides..sides * 2).collect::<Vec<_>>());
            for i in 0..sides {
                let next = (i + 1) % sides;
                faces.push(vec![i, next, sides + next, sides + i]);
            }
            (points, faces)
        }
    };

    let mut model = Model::new();
    let mut edit = ModelEdit::new();
    let definition = model.add_definition(
        DefinitionInfo {
            name: name.to_owned(),
            group: false,
        },
        &mut edit,
    );
    let mut face_ids: Vec<FaceId> = Vec::with_capacity(faces.len());
    model
        .edit_geometry(BodyId::Definition(definition), &mut edit, |ctx, log| {
            let vertices: Vec<_> = points
                .iter()
                .map(|&point| ctx.insert_vertex(point, log))
                .collect();
            let mut edges = BTreeMap::new();
            for face in &faces {
                let mut uses = Vec::with_capacity(face.len());
                for i in 0..face.len() {
                    let a = face[i];
                    let b = face[(i + 1) % face.len()];
                    let key = (a.min(b), a.max(b));
                    let edge = *edges.entry(key).or_insert_with(|| {
                        ctx.insert_edge(vertices[key.0], vertices[key.1], log)
                            .expect("insert edge")
                    });
                    uses.push(if a < b {
                        EdgeUse::forward(edge)
                    } else {
                        EdgeUse::backward(edge)
                    });
                }
                face_ids.push(
                    ctx.insert_face(
                        Face {
                            outer: Loop { uses },
                            inner: Vec::new(),
                        },
                        log,
                    )
                    .expect("insert face"),
                );
            }
        })
        .expect("edit geometry");
    let material_id = model.add_material(
        Material {
            name: material.name.to_owned(),
            color: material.color.map(|channel| channel as f32),
            texture: material
                .texture
                .as_ref()
                .map(|(path, _, size)| Texture::new(path, DVec2::new(size[0], size[1]))),
        },
        &mut edit,
    );
    for face in &face_ids {
        model
            .set_face_materials(
                BodyId::Definition(definition),
                *face,
                FaceMaterials {
                    front: Some(material_id),
                    back: Some(material_id),
                    front_map: None,
                    back_map: None,
                },
                &mut edit,
            )
            .expect("set face materials");
    }
    model
        .add_instance(
            BodyId::Root,
            Instance {
                definition,
                transform: Default::default(),
                name: String::new(),
                material: None,
            },
            &mut edit,
        )
        .expect("add instance");
    model
}

fn add_files(
    server: &FakeServer,
    entries: impl IntoIterator<Item = (String, Vec<u8>)>,
) -> BTreeMap<String, FileEntry> {
    entries
        .into_iter()
        .map(|(path, bytes)| {
            let hash: BlobHash = server.add_blob(&bytes);
            let entry = FileEntry {
                sha256: hash,
                size: bytes.len() as u64,
            };
            (path, entry)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn add_item(
    server: &FakeServer,
    id: &str,
    kind: Kind,
    title: &str,
    description: &str,
    tags: &[&str],
    category: &str,
    region: Option<&str>,
    files: BTreeMap<String, FileEntry>,
    attributes: Map<String, Value>,
) {
    let id = Id::new(id).expect("valid item id");
    let item = Item {
        id: id.clone(),
        kind: kind.clone(),
        title: title.to_owned(),
        description: description.to_owned(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        category: category.to_owned(),
        region: region.map(str::to_owned),
        license: "CC0-1.0".to_owned(),
        provenance: Provenance {
            author: "Drydock test data".to_owned(),
            source_url: None,
            method: Some("generated for the local test library".to_owned()),
        },
        latest: 1,
    };
    let version = Version {
        id,
        version: 1,
        kind,
        schema: 1,
        files,
        attributes: attributes.into_iter().collect(),
        min_client: None,
    };
    server.add_item(item, vec![version]);
}

#[allow(clippy::too_many_arguments)]
fn add_component(
    server: &FakeServer,
    id: &str,
    title: &str,
    description: &str,
    tags: &[&str],
    category: &str,
    shape: Shape,
    color: [u8; 4],
    material: ComponentMaterial,
) {
    let model = component_model(title, shape, &material);
    let mut entries = vec![
        (
            "model.drydock".to_owned(),
            to_text(&model).expect("write model").into_bytes(),
        ),
        ("thumb.png".to_owned(), thumbnail(color)),
    ];
    if let Some((path, bytes, _)) = &material.texture {
        entries.push(((*path).to_owned(), bytes.clone()));
    }
    let files = add_files(server, entries);
    add_item(
        server,
        id,
        Kind::Component,
        title,
        description,
        tags,
        category,
        None,
        files,
        Map::new(),
    );
}

#[allow(clippy::too_many_arguments)]
fn add_material(
    server: &FakeServer,
    id: &str,
    title: &str,
    description: &str,
    tags: &[&str],
    category: &str,
    color: [f64; 4],
    texture: Option<(Vec<u8>, &'static str, [f64; 2])>,
    species: Option<&str>,
    thumb: [u8; 4],
) {
    let mut attributes = Map::new();
    attributes.insert("color".to_owned(), json!(color));
    let mut entries = vec![("thumb.png".to_owned(), thumbnail(thumb))];
    if let Some((bytes, file, size)) = texture {
        attributes.insert("texture".to_owned(), json!(file));
        attributes.insert("texture_size_m".to_owned(), json!(size));
        entries.push((file.to_owned(), bytes));
    }
    if let Some(species) = species {
        attributes.insert("wood.species".to_owned(), json!(species));
    }
    let files = add_files(server, entries);
    add_item(
        server,
        id,
        Kind::Material,
        title,
        description,
        tags,
        category,
        None,
        files,
        attributes,
    );
}

/// The fake server with every sample item, answering at `root` (such as
/// `http://127.0.0.1:4000`), with a page size of 50.
pub fn build(root: &str) -> FakeServer {
    let server = FakeServer::new(
        root,
        Handshake {
            api: 1,
            library: LIBRARY_ID.to_owned(),
            title: "Local test library".to_owned(),
            base: None,
            min_client: "0.1.0".to_owned(),
            notice: None,
        },
    );
    server.set_page_size(50);

    add_component(
        &server,
        ROUND_LEG,
        "Round leg",
        "A round turned leg, 40 mm across and 700 mm long.",
        &["leg", "furniture", "round"],
        "Furniture/Legs",
        Shape::Prism {
            radius: 0.02,
            height: 0.7,
            sides: 24,
        },
        [140, 90, 50, 255],
        ComponentMaterial {
            name: "Walnut",
            color: wood_average(walnut_pixel, &WALNUT_AVG),
            texture: Some(("textures/walnut.png", walnut_texture(), TEXTURE_SIZE_M)),
        },
    );
    add_component(
        &server,
        SQUARE_LEG,
        "Square leg",
        "A square leg, 40 by 40 mm and 700 mm long.",
        &["leg", "furniture", "square"],
        "Furniture/Legs",
        Shape::Box {
            x: 0.04,
            y: 0.04,
            z: 0.7,
        },
        [120, 80, 60, 255],
        ComponentMaterial {
            name: "Walnut",
            color: wood_average(walnut_pixel, &WALNUT_AVG),
            texture: Some(("textures/walnut.png", walnut_texture(), TEXTURE_SIZE_M)),
        },
    );
    add_component(
        &server,
        BUTT_HINGE,
        "Butt hinge",
        "A flat hinge plate, 30 by 60 by 2 mm.",
        &["hinge", "hardware"],
        "Hardware/Hinges",
        Shape::Box {
            x: 0.03,
            y: 0.06,
            z: 0.002,
        },
        [180, 180, 190, 255],
        ComponentMaterial {
            name: "Brass",
            color: [0.78, 0.6, 0.2, 1.0],
            texture: None,
        },
    );

    add_material(
        &server,
        BRASS,
        "Brass",
        "A plain golden brass.",
        &["metal", "brass"],
        "Metal",
        [0.78, 0.6, 0.2, 1.0],
        None,
        None,
        [200, 165, 60, 255],
    );
    add_material(
        &server,
        BLUE_PAINT,
        "Blue paint",
        "A plain blue paint.",
        &["paint", "blue"],
        "Paint",
        [0.1, 0.3, 0.8, 1.0],
        None,
        None,
        [60, 100, 200, 255],
    );
    add_material(
        &server,
        BIRCH_PLY,
        "Birch ply",
        "A pale birch plywood face with a soft grain.",
        &["wood", "birch", "plywood"],
        "Wood",
        wood_average(birch_pixel, &BIRCH_AVG),
        Some((birch_texture(), "textures/birch-ply.png", TEXTURE_SIZE_M)),
        Some("birch"),
        [230, 220, 198, 255],
    );
    add_material(
        &server,
        PINE,
        "Pine",
        "Light yellow pine with darker growth rings.",
        &["wood", "pine", "softwood"],
        "Wood",
        wood_average(pine_pixel, &PINE_AVG),
        Some((pine_texture(), "textures/pine.png", TEXTURE_SIZE_M)),
        Some("pine"),
        [214, 182, 126, 255],
    );
    add_material(
        &server,
        WALNUT,
        "Walnut",
        "Dark brown walnut with a subtle stripe.",
        &["wood", "walnut", "hardwood"],
        "Wood",
        wood_average(walnut_pixel, &WALNUT_AVG),
        Some((walnut_texture(), "textures/walnut.png", TEXTURE_SIZE_M)),
        Some("walnut"),
        [110, 70, 40, 255],
    );

    let board_files = add_files(
        &server,
        [("thumb.png".to_owned(), thumbnail([200, 170, 110, 255]))],
    );
    let mut board = Map::new();
    board.insert("nominal".to_owned(), json!("1x4"));
    board.insert("thickness_m".to_owned(), json!(0.75 * INCH));
    board.insert("width_m".to_owned(), json!(3.5 * INCH));
    board.insert(
        "lengths_m".to_owned(),
        json!([6.0 * 12.0 * INCH, 8.0 * 12.0 * INCH, 10.0 * 12.0 * INCH]),
    );
    board.insert("grain".to_owned(), json!("length"));
    board.insert("default_material".to_owned(), json!(PINE));
    add_item(
        &server,
        PINE_1X4,
        Kind::Stock,
        "1x4 pine board",
        "A nominal 1x4 pine board in 6, 8 and 10 foot lengths.",
        &["lumber", "pine", "board"],
        "Lumber",
        Some("us"),
        board_files,
        board,
    );

    let sheet_files = add_files(
        &server,
        [("thumb.png".to_owned(), thumbnail([190, 160, 120, 255]))],
    );
    let mut sheet = Map::new();
    sheet.insert("nominal".to_owned(), json!("3/4 plywood"));
    sheet.insert("thickness_m".to_owned(), json!(0.75 * INCH));
    sheet.insert(
        "sheet_size_m".to_owned(),
        json!([8.0 * 12.0 * INCH, 4.0 * 12.0 * INCH]),
    );
    sheet.insert("grain".to_owned(), json!("length"));
    sheet.insert("default_material".to_owned(), json!(BIRCH_PLY));
    add_item(
        &server,
        PLY_3_4,
        Kind::Stock,
        "3/4 in plywood sheet",
        "A 3/4 inch plywood sheet, 8 by 4 feet.",
        &["plywood", "sheet"],
        "Sheet goods",
        Some("us"),
        sheet_files,
        sheet,
    );

    server
}
