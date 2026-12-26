// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Shared builders for the library source tests: a fake library server (from `drydock-library`),
//! a cache folder in the temp dir and a `LibrarySource` over them.
#![allow(dead_code)]

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use drydock::library_source::{LibraryEntry, LibrarySource};
use drydock_library::cache::{Cache, CacheConfig, CachedClient, ManualClock};
use drydock_library::fake::FakeServer;
use drydock_library::{
    BlobHash, FileEntry, Handshake, Id, Item, Kind, Provenance, Version, VersionNumber,
};
use serde_json::{Value, json};

pub const ROOT: &str = "https://lib.test";
pub const APP: &str = "0.13.4";
pub const LIB: &str = "official";

pub const HINGE: &str = "component/hardware/hinges/euro-35mm";
pub const ODD: &str = "component/misc/odd-title";
pub const NO_MODEL: &str = "component/misc/no-model";
pub const NEWER: &str = "component/misc/needs-new";
pub const BIG_TEX: &str = "component/misc/big-texture";
pub const OAK: &str = "material/wood/white-oak";
pub const RED: &str = "material/paint/red";
pub const BAD_COLOR: &str = "material/bad/color";
pub const NO_SIZE: &str = "material/bad/no-size";
pub const SIZE_ONLY: &str = "material/bad/size-only";
pub const BIG_MAT: &str = "material/bad/big";
pub const BMP: &str = "material/bad/bmp";
pub const SPF: &str = "stock/us/lumber/2x4-spf";
pub const PLY: &str = "stock/us/sheet/ply-3-4";
pub const MDF: &str = "stock/us/sheet/mdf-1-2";
pub const BOTH: &str = "stock/bad/both";
pub const BAD_GRAIN: &str = "stock/bad/grain";
pub const NO_LENGTHS: &str = "stock/bad/no-lengths";
pub const FUTURE: &str = "future/thing-1";

pub fn id(s: &str) -> Id {
    Id::new(s).expect("valid id")
}

pub fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba([120, 80, 40, 255]));
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("encode png");
    out.into_inner()
}

/// A native model file with one slab (the same fixture the model source tests use).
pub fn slab() -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slab.drydock")).unwrap()
}

pub fn slab_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slab.drydock")
}

pub fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    // Several test files each compile their own copy of this module (and of `NEXT`) into one
    // program, so the module's path keeps their folders apart.
    let dir = std::env::temp_dir().join(format!(
        "drydock-libsrc-{}-{label}-{}-{}",
        module_path!().replace("::", "-"),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn item(
    id_text: &str,
    kind: Kind,
    title: &str,
    tags: &[&str],
    category: &str,
    latest: u32,
) -> Item {
    Item {
        id: id(id_text),
        kind,
        title: title.into(),
        description: format!("About {title}"),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        category: category.into(),
        region: None,
        license: "CC0-1.0".into(),
        provenance: Provenance {
            author: "Test".into(),
            source_url: None,
            method: None,
        },
        latest,
    }
}

pub fn version(
    id_text: &str,
    number: VersionNumber,
    kind: Kind,
    files: &[(&str, &BlobHash, u64)],
    attributes: Value,
    min_client: Option<&str>,
) -> Version {
    Version {
        id: id(id_text),
        version: number,
        kind,
        schema: 1,
        files: files
            .iter()
            .map(|(path, hash, size)| {
                (
                    path.to_string(),
                    FileEntry {
                        sha256: (*hash).clone(),
                        size: *size,
                    },
                )
            })
            .collect(),
        attributes: attributes
            .as_object()
            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default(),
        min_client: min_client.map(str::to_owned),
    }
}

/// The fake library, a cache folder and a source over them.
pub struct World {
    pub server: Arc<FakeServer>,
    pub root: PathBuf,
    /// `LibrarySource`'s files folder.
    pub files: PathBuf,
    pub source: LibrarySource,
    /// The two hinge models: version 1 and version 2 differ (version 2 is the slab, version 1
    /// is the slab with a comment line after the first line).
    pub hinge_v1: Vec<u8>,
    pub hinge_v2: Vec<u8>,
    pub oak_png: Vec<u8>,
    pub clock: Arc<ManualClock>,
}

impl World {
    pub fn entry(&self, kind: Kind, item: &str) -> LibraryEntry {
        self.source
            .entries("", kind)
            .unwrap()
            .into_iter()
            .find(|e| e.item == item)
            .unwrap_or_else(|| panic!("{item} not listed"))
    }

    /// The same entry at an older version.
    pub fn at(&self, kind: Kind, item: &str, version: u32) -> LibraryEntry {
        LibraryEntry {
            version,
            ..self.entry(kind, item)
        }
    }

    pub fn source_entry(&self, item: &str) -> drydock::model_source::SourceEntry {
        use drydock::model_source::ModelSource;
        self.source
            .list("")
            .unwrap()
            .into_iter()
            .find(|e| e.id.starts_with(&format!("{item}#")))
            .unwrap_or_else(|| panic!("{item} not listed"))
    }

    /// A second source over the same server, with its own empty cache and folders (so nothing
    /// is cached).
    pub fn fresh_source(&self) -> LibrarySource {
        make_source(&self.server, &temp_dir("fresh"), &self.clock)
    }
}

pub fn make_source(
    server: &Arc<FakeServer>,
    root: &Path,
    clock: &Arc<ManualClock>,
) -> LibrarySource {
    let cache = Cache::open(
        &root.join("cache"),
        LIB,
        CacheConfig::default(),
        clock.clone(),
    )
    .expect("open cache");
    let client = CachedClient::new(server.clone(), ROOT, APP, cache);
    LibrarySource::new(Arc::new(client), LIB, APP, root.join("files"))
}

/// Components (id order): `HINGE` (versions 1 and 2, latest 2), `BIG_TEX`, `NEWER`, `NO_MODEL`,
/// `ODD`. Materials: `BIG_MAT`, `BMP`, `BAD_COLOR`, `NO_SIZE`, `SIZE_ONLY`, `RED`, `OAK`
/// (versions 1 and 2). Stock: `BAD_GRAIN`, `BOTH`, `MDF`, `NO_LENGTHS`, `PLY`, `SPF`
/// (versions 1 and 2). One item of kind `parametric`. A catalog page holds 2 items.
pub fn world() -> World {
    let handshake = Handshake {
        api: 1,
        library: LIB.into(),
        title: "Test library".into(),
        base: None,
        min_client: "0.1.0".into(),
        notice: None,
    };
    let server = Arc::new(FakeServer::new(ROOT, handshake));
    let slab = slab();
    let hinge_v1 = String::from_utf8(slab.clone())
        .unwrap()
        .replacen('\n', "\n# older\n", 1)
        .into_bytes();
    let hinge_v2 = slab.clone();
    let thumb = png(8, 8);
    let thumb_hash = server.add_blob(&thumb);
    let v1_hash = server.add_blob(&hinge_v1);
    let v2_hash = server.add_blob(&hinge_v2);
    let grain = png(4, 4);
    let grain_hash = server.add_blob(&grain);
    let oak_png = png(16, 16);
    let oak_hash = server.add_blob(&oak_png);
    let big = png(4097, 1);
    let big_hash = server.add_blob(&big);
    let t = thumb.len() as u64;

    // Components.
    server.add_item(
        item(
            HINGE,
            Kind::Component,
            "Euro hinge 35 mm",
            &["hinge", "hardware"],
            "Hardware/Hinges",
            2,
        ),
        vec![
            version(
                HINGE,
                1,
                Kind::Component,
                &[
                    ("model.drydock", &v1_hash, hinge_v1.len() as u64),
                    ("thumb.png", &thumb_hash, t),
                ],
                json!({}),
                None,
            ),
            version(
                HINGE,
                2,
                Kind::Component,
                &[
                    ("model.drydock", &v2_hash, hinge_v2.len() as u64),
                    ("textures/grain.png", &grain_hash, grain.len() as u64),
                    ("thumb.png", &thumb_hash, t),
                ],
                json!({}),
                None,
            ),
        ],
    );
    server.add_item(
        item(ODD, Kind::Component, "A/B: c?", &["odd"], "Misc", 1),
        vec![version(
            ODD,
            1,
            Kind::Component,
            &[("model.drydock", &v2_hash, hinge_v2.len() as u64)],
            json!({}),
            None,
        )],
    );
    server.add_item(
        item(NO_MODEL, Kind::Component, "Hollow", &["misc"], "Misc", 1),
        vec![version(
            NO_MODEL,
            1,
            Kind::Component,
            &[("thumb.png", &thumb_hash, t)],
            json!({}),
            None,
        )],
    );
    server.add_item(
        item(
            NEWER,
            Kind::Component,
            "From the future",
            &["misc"],
            "Misc",
            1,
        ),
        vec![version(
            NEWER,
            1,
            Kind::Component,
            &[("model.drydock", &v2_hash, hinge_v2.len() as u64)],
            json!({}),
            Some("99.0.0"),
        )],
    );
    server.add_item(
        item(
            BIG_TEX,
            Kind::Component,
            "Huge texture",
            &["misc"],
            "Misc",
            1,
        ),
        vec![version(
            BIG_TEX,
            1,
            Kind::Component,
            &[
                ("model.drydock", &v2_hash, hinge_v2.len() as u64),
                ("tex.png", &big_hash, big.len() as u64),
            ],
            json!({}),
            None,
        )],
    );

    // Materials.
    let mat = |id_text: &str, title: &str, latest: u32, versions: Vec<Version>| {
        server.add_item(
            item(
                id_text,
                Kind::Material,
                title,
                &["material"],
                "Wood",
                latest,
            ),
            versions,
        );
    };
    let oak_len = oak_png.len() as u64;
    mat(
        OAK,
        "White oak",
        2,
        vec![
            version(
                OAK,
                1,
                Kind::Material,
                &[
                    ("oak.png", &oak_hash, oak_len),
                    ("thumb.png", &thumb_hash, t),
                ],
                json!({"color": [0.7, 0.55, 0.4, 1.0], "texture": "oak.png", "texture_size_m": [0.5, 0.25]}),
                None,
            ),
            version(
                OAK,
                2,
                Kind::Material,
                &[
                    ("oak.png", &oak_hash, oak_len),
                    ("thumb.png", &thumb_hash, t),
                ],
                json!({
                    "color": [0.75, 0.5, 0.25, 1.0], "texture": "oak.png", "texture_size_m": [0.6, 0.3],
                    "wood.species": "Quercus alba", "wood.cut": "quarter", "finish": "oil"
                }),
                None,
            ),
        ],
    );
    mat(
        RED,
        "Red paint",
        1,
        vec![version(
            RED,
            1,
            Kind::Material,
            &[],
            json!({"color": [1.0, 0.0, 0.0, 0.5], "texture": null}),
            None,
        )],
    );
    mat(
        BAD_COLOR,
        "Bad color",
        1,
        vec![version(
            BAD_COLOR,
            1,
            Kind::Material,
            &[],
            json!({"color": [2.0, 0.0, 0.0, 1.0]}),
            None,
        )],
    );
    mat(
        NO_SIZE,
        "No size",
        1,
        vec![version(
            NO_SIZE,
            1,
            Kind::Material,
            &[("oak.png", &oak_hash, oak_len)],
            json!({"color": [0.5, 0.5, 0.5, 1.0], "texture": "oak.png"}),
            None,
        )],
    );
    mat(
        SIZE_ONLY,
        "Size only",
        1,
        vec![version(
            SIZE_ONLY,
            1,
            Kind::Material,
            &[],
            json!({"color": [0.5, 0.5, 0.5, 1.0], "texture_size_m": [1.0, 1.0]}),
            None,
        )],
    );
    mat(
        BIG_MAT,
        "Big texture",
        1,
        vec![version(
            BIG_MAT,
            1,
            Kind::Material,
            &[("big.png", &big_hash, big.len() as u64)],
            json!({"color": [0.5, 0.5, 0.5, 1.0], "texture": "big.png", "texture_size_m": [1.0, 1.0]}),
            None,
        )],
    );
    mat(
        BMP,
        "Bitmap texture",
        1,
        vec![version(
            BMP,
            1,
            Kind::Material,
            &[("oak.bmp", &oak_hash, oak_len)],
            json!({"color": [0.5, 0.5, 0.5, 1.0], "texture": "oak.bmp", "texture_size_m": [1.0, 1.0]}),
            None,
        )],
    );

    // Stock.
    let stock = |id_text: &str, title: &str, latest: u32, versions: Vec<Version>| {
        server.add_item(
            item(id_text, Kind::Stock, title, &["stock"], "Stock", latest),
            versions,
        );
    };
    let spf = |n: u32, nominal: &str| {
        version(
            SPF,
            n,
            Kind::Stock,
            &[],
            json!({"thickness_m": 0.0381, "width_m": 0.0889, "nominal": nominal,
                   "lengths_m": [2.4384, 3.048], "grain": "length", "default_material": "material/wood/white-oak"}),
            None,
        )
    };
    stock(
        SPF,
        "2×4 SPF",
        2,
        vec![spf(1, "2x4"), spf(2, "2x4 kiln dried")],
    );
    stock(
        PLY,
        "3/4 plywood",
        1,
        vec![version(
            PLY,
            1,
            Kind::Stock,
            &[],
            json!({"thickness_m": 0.0183, "nominal": "3/4 plywood", "sheet_size_m": [2.4384, 1.2192], "grain": "length"}),
            None,
        )],
    );
    stock(
        MDF,
        "1/2 MDF",
        1,
        vec![version(
            MDF,
            1,
            Kind::Stock,
            &[],
            json!({"thickness_m": 0.0127, "nominal": "1/2 MDF", "sheet_size_m": [2.4384, 1.2192], "grain": "none"}),
            None,
        )],
    );
    stock(
        BOTH,
        "Both sizes",
        1,
        vec![version(
            BOTH,
            1,
            Kind::Stock,
            &[],
            json!({"thickness_m": 0.02, "width_m": 0.1, "lengths_m": [1.0], "sheet_size_m": [2.0, 1.0],
                   "nominal": "x", "grain": "length"}),
            None,
        )],
    );
    stock(
        BAD_GRAIN,
        "Bad grain",
        1,
        vec![version(
            BAD_GRAIN,
            1,
            Kind::Stock,
            &[],
            json!({"thickness_m": 0.02, "width_m": 0.1, "lengths_m": [1.0], "nominal": "x", "grain": "diagonal"}),
            None,
        )],
    );
    stock(
        NO_LENGTHS,
        "No lengths",
        1,
        vec![version(
            NO_LENGTHS,
            1,
            Kind::Stock,
            &[],
            json!({"thickness_m": 0.02, "width_m": 0.1, "nominal": "x", "grain": "length"}),
            None,
        )],
    );
    server.add_item(
        item(
            FUTURE,
            Kind::Other("parametric".into()),
            "Parametric thing",
            &["misc"],
            "Misc",
            1,
        ),
        vec![version(
            FUTURE,
            1,
            Kind::Other("parametric".into()),
            &[],
            json!({}),
            None,
        )],
    );

    let root = temp_dir("world");
    let clock = Arc::new(ManualClock::new(1_000_000));
    let source = make_source(&server, &root, &clock);
    World {
        files: root.join("files"),
        root,
        server,
        source,
        hinge_v1,
        hinge_v2,
        oak_png,
        clock,
    }
}
