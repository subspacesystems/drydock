// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Shared builders for the acceptance tests: a fake library with six items.
#![allow(dead_code)]

use std::sync::Arc;

use drydock_library::fake::FakeServer;
use drydock_library::{
    BlobHash, FileEntry, Handshake, Id, Item, Kind, Provenance, Version, VersionNumber,
};

pub const ROOT: &str = "https://lib.test";
pub const APP: &str = "0.13.4";
pub const HINGE: &str = "component/hardware/hinges/euro-35mm";
pub const FUTURE: &str = "future/thing-1";
pub const OAK: &str = "material/wood/white-oak";
pub const METRIC_2X4: &str = "stock/metric/lumber/45x95";
pub const SPF_2X4: &str = "stock/us/lumber/2x4-spf";
pub const PLY: &str = "stock/us/sheet/ply-3-4";

pub fn handshake(min_client: &str) -> Handshake {
    Handshake {
        api: 1,
        library: "official".into(),
        title: "Test library".into(),
        base: None,
        min_client: min_client.into(),
        notice: None,
    }
}

pub fn id(s: &str) -> Id {
    Id::new(s).expect("valid id")
}

pub fn item(
    id_text: &str,
    kind: Kind,
    title: &str,
    tags: &[&str],
    category: &str,
    region: Option<&str>,
    latest: VersionNumber,
) -> Item {
    Item {
        id: id(id_text),
        kind,
        title: title.into(),
        description: format!("About {title}"),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        category: category.into(),
        region: region.map(str::to_owned),
        license: "CC0-1.0".into(),
        provenance: Provenance {
            author: "Test".into(),
            source_url: None,
            method: Some("made for the tests".into()),
        },
        latest,
    }
}

pub fn version(
    id_text: &str,
    number: VersionNumber,
    kind: Kind,
    files: &[(&str, &BlobHash, u64)],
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
        attributes: Default::default(),
        min_client: None,
    }
}

/// The fake library and the blobs it serves.
pub struct World {
    pub server: Arc<FakeServer>,
    pub hinge_model: BlobHash,
    pub hinge_model_bytes: Vec<u8>,
    pub hinge_thumb: BlobHash,
}

/// Six items, ids in this order: the hinge (component, versions 1 to 3, latest 3), `FUTURE` (kind
/// `parametric`), `OAK` (material), `METRIC_2X4`, `SPF_2X4`, `PLY` (stock). Page size 2.
pub fn world() -> World {
    let server = Arc::new(FakeServer::new(ROOT, handshake("0.1.0")));
    let hinge_model_bytes = b"drydock model of a hinge".to_vec();
    let hinge_model = server.add_blob(&hinge_model_bytes);
    let hinge_thumb = server.add_blob(b"\x89PNG not really");
    let files = [
        (
            "model.drydock",
            &hinge_model,
            hinge_model_bytes.len() as u64,
        ),
        ("thumb.png", &hinge_thumb, 14),
    ];
    server.add_item(
        item(
            HINGE,
            Kind::Component,
            "Euro hinge 35 mm",
            &["hinge", "hardware"],
            "Hardware/Hinges",
            None,
            3,
        ),
        (1..=3)
            .map(|n| version(HINGE, n, Kind::Component, &files))
            .collect(),
    );
    let other = Kind::Other("parametric".into());
    server.add_item(
        item(FUTURE, other.clone(), "Parametric thing", &[], "", None, 1),
        vec![version(FUTURE, 1, other, &[])],
    );
    server.add_item(
        item(
            OAK,
            Kind::Material,
            "White oak",
            &["wood", "oak"],
            "Wood",
            None,
            1,
        ),
        vec![version(OAK, 1, Kind::Material, &[])],
    );
    server.add_item(
        item(
            METRIC_2X4,
            Kind::Stock,
            "45 x 95 spruce",
            &["lumber"],
            "Lumber/Softwood",
            Some("metric"),
            1,
        ),
        vec![version(METRIC_2X4, 1, Kind::Stock, &[])],
    );
    server.add_item(
        item(
            SPF_2X4,
            Kind::Stock,
            "2x4 SPF",
            &["lumber", "spf"],
            "Lumber/Softwood",
            Some("us"),
            2,
        ),
        (1..=2)
            .map(|n| version(SPF_2X4, n, Kind::Stock, &[]))
            .collect(),
    );
    server.add_item(
        item(
            PLY,
            Kind::Stock,
            "3/4 plywood",
            &["plywood"],
            "Sheet goods",
            Some("us"),
            1,
        ),
        vec![version(PLY, 1, Kind::Stock, &[])],
    );
    World {
        server,
        hinge_model,
        hinge_model_bytes,
        hinge_thumb,
    }
}
