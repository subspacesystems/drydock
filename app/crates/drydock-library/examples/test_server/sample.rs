// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The test library's built-in data. Also compiled into `tests/test_server.rs`.
#![allow(dead_code)]

use std::collections::BTreeMap;

use drydock_kernel::board::{BoardParams, EndCut, PartParams, board_corners};
use drydock_kernel::format::to_text;
use drydock_kernel::model::{BodyId, DefinitionInfo, Instance, Model, ModelEdit};
use drydock_kernel::stock_items::StockItem;
use drydock_kernel::topology::{EdgeUse, Face, Loop};
use drydock_library::fake::FakeServer;
use drydock_library::{BlobHash, FileEntry, Handshake, Id, Item, Kind, Provenance, Version};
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

pub fn walnut_texture() -> Vec<u8> {
    png(64, 64, |x, y| {
        let stripe = ((x / 6 + y / 13) % 4) as u8;
        let light = 120u8.saturating_sub(stripe * 14);
        [light, light / 2, light / 3, 255]
    })
}

/// Pine: light yellow with darker growth rings; same size, tiling and grain direction as
/// `walnut_texture` (see `docs/specs/m14-library-sample-assets.md`).
pub fn pine_texture() -> Vec<u8> {
    unimplemented!("m14-library-sample-assets")
}

/// Birch ply face: pale with a soft grain; same size, tiling and grain direction as
/// `walnut_texture`.
pub fn birch_texture() -> Vec<u8> {
    unimplemented!("m14-library-sample-assets")
}

/// A native model with one definition holding `shape`, and one instance at the root's origin.
fn model_bytes(name: &str, shape: Shape) -> Vec<u8> {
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
                ctx.insert_face(
                    Face {
                        outer: Loop { uses },
                        inner: Vec::new(),
                    },
                    log,
                )
                .expect("insert face");
            }
        })
        .expect("edit geometry");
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
    to_text(&model).expect("write model").into_bytes()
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
) {
    let files = add_files(
        server,
        [
            ("model.drydock".to_owned(), model_bytes(title, shape)),
            ("thumb.png".to_owned(), thumbnail(color)),
        ],
    );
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
    texture: Option<(Vec<u8>, [f64; 2])>,
    species: Option<&str>,
    thumb: [u8; 4],
) {
    let mut attributes = Map::new();
    attributes.insert("color".to_owned(), json!(color));
    let mut entries = vec![("thumb.png".to_owned(), thumbnail(thumb))];
    if let Some((bytes, size)) = texture {
        attributes.insert("texture".to_owned(), json!("walnut.png"));
        attributes.insert("texture_size_m".to_owned(), json!(size));
        entries.push(("walnut.png".to_owned(), bytes));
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
    );

    add_material(
        &server,
        WALNUT,
        "Walnut",
        "Dark brown walnut with a subtle stripe.",
        &["wood", "walnut", "hardwood"],
        "Wood",
        [0.35, 0.2, 0.1, 1.0],
        Some((walnut_texture(), [0.3, 0.3])),
        Some("walnut"),
        [110, 70, 40, 255],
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
