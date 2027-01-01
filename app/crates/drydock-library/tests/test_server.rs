// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-test-server: the example server, started on a free port in this process and driven
//! by the real client and cache over the loopback transport (and by plain sockets).
#![cfg(not(windows))]
#![allow(dead_code)]

#[path = "../examples/test_server/sample.rs"]
mod sample;
#[path = "../examples/test_server/server.rs"]
mod server;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use drydock_library::cache::{Cache, CacheConfig, CachedClient, Origin, SystemClock};
use drydock_library::{BlobHash, CatalogQuery, Client, Id, ItemSummary, Kind};
use drydock_net::TlsTransport;
use sample::*;
use serde_json::Value;

const APP: &str = "0.15.0";

fn transport() -> Arc<TlsTransport> {
    Arc::new(TlsTransport::new().allowing_http())
}

fn client(server: &server::TestServer) -> Client {
    Client::connect(transport(), &server.url(), APP).expect("connect")
}

fn id(s: &str) -> Id {
    Id::new(s).unwrap()
}

fn all(client: &Client, query: CatalogQuery) -> Vec<ItemSummary> {
    let mut out = Vec::new();
    let mut cursor = None;
    loop {
        let page = client
            .catalog(&CatalogQuery {
                cursor: cursor.clone(),
                limit: Some(100),
                ..query.clone()
            })
            .expect("catalog");
        out.extend(page.items);
        match page.next {
            Some(next) => cursor = Some(next),
            None => return out,
        }
    }
}

fn ids(items: &[ItemSummary]) -> Vec<&str> {
    items.iter().map(|i| i.id.as_str()).collect()
}

/// A raw HTTP exchange: the status line and the body.
fn raw(server: &server::TestServer, request: &str) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(server.addr()).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    let _ = stream.read_to_end(&mut bytes);
    let split = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(bytes.len(), |p| p + 4);
    let head = String::from_utf8_lossy(&bytes[..split]).into_owned();
    let status = head.lines().next().unwrap_or("").to_owned();
    (status, bytes[split..].to_vec())
}

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "drydock-testserver-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn numbers(value: &Value, n: usize) -> Vec<f64> {
    let list = value.as_array().expect("an array");
    assert_eq!(list.len(), n, "{value}");
    list.iter().map(|v| v.as_f64().expect("a number")).collect()
}

// ---- the server ----

#[test]
fn starts_on_a_free_loopback_port() {
    let server = server::TestServer::start(0).unwrap();
    assert_ne!(server.port(), 0);
    assert!(server.addr().ip().is_loopback());
    assert_eq!(server.url(), format!("http://127.0.0.1:{}", server.port()));
}

#[test]
fn dropping_the_server_frees_the_port() {
    let server = server::TestServer::start(0).unwrap();
    let addr = server.addr();
    drop(server);
    for _ in 0..50 {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("still accepting connections after drop");
}

#[test]
fn a_named_port_is_used_and_a_busy_one_is_an_error() {
    let first = server::TestServer::start(0).unwrap();
    assert!(server::TestServer::start(first.port()).is_err());
}

#[test]
fn bad_requests_get_an_error_status_and_the_server_keeps_going() {
    let server = server::TestServer::start(0).unwrap();
    let (status, _) = raw(&server, "POST /v1 HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(status.contains(" 405 "), "{status}");
    let (status, _) = raw(&server, "GET /nothing HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(status.contains(" 404 "), "{status}");
    let (status, _) = raw(&server, "GET /v1/blobs/zz HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(status.contains(" 404 "), "{status}");
    let (status, _) = raw(&server, "this is not http\r\n\r\n");
    assert!(status.contains(" 400 "), "{status}");
    let (status, body) = raw(&server, "GET /v1 HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(status.contains(" 200 "), "{status}");
    assert!(String::from_utf8_lossy(&body).contains(LIBRARY_ID));
}

#[test]
fn several_clients_at_once_all_get_answers() {
    let server = server::TestServer::start(0).unwrap();
    let url = server.url();
    let handles: Vec<_> = (0..6)
        .map(|_| {
            let url = url.clone();
            std::thread::spawn(move || {
                let client = Client::connect(transport(), &url, APP).unwrap();
                all(&client, CatalogQuery::default()).len()
            })
        })
        .collect();
    for handle in handles {
        assert_eq!(handle.join().unwrap(), ALL_IDS.len());
    }
}

#[test]
fn a_response_carries_its_length_and_closes() {
    let server = server::TestServer::start(0).unwrap();
    let mut stream = TcpStream::connect(server.addr()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .write_all(b"GET /v1 HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let text = String::from_utf8_lossy(&bytes).to_lowercase();
    assert!(text.starts_with("http/1.1 200"), "{text}");
    let length: usize = text
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .expect("content-length")
        .trim()
        .parse()
        .unwrap();
    let body_start = text.find("\r\n\r\n").unwrap() + 4;
    assert_eq!(bytes.len() - body_start, length);
}

// ---- the protocol over the real client ----

#[test]
fn handshake_names_the_local_library() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let handshake = client.handshake();
    assert_eq!(handshake.api, 1);
    assert_eq!(handshake.library, LIBRARY_ID);
    assert!(!handshake.title.is_empty());
    assert!(handshake.base.is_none());
    assert_eq!(client.root(), server.url());
}

#[test]
fn the_catalog_lists_every_sample_item_once() {
    let server = server::TestServer::start(0).unwrap();
    let items = all(&client(&server), CatalogQuery::default());
    assert_eq!(ids(&items), ALL_IDS);
    let kinds = |kind: Kind| items.iter().filter(|i| i.kind == kind).count();
    assert_eq!(kinds(Kind::Component), 4);
    assert_eq!(kinds(Kind::Material), 5);
    assert_eq!(kinds(Kind::Stock), 3);
}

#[test]
fn search_kind_and_category_filters_work() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let hits = all(
        &client,
        CatalogQuery {
            q: "hinge".into(),
            ..CatalogQuery::default()
        },
    );
    assert_eq!(ids(&hits), [BUTT_HINGE]);
    let legs = all(
        &client,
        CatalogQuery {
            kind: Some(Kind::Component),
            category: "Furniture".into(),
            ..CatalogQuery::default()
        },
    );
    assert_eq!(ids(&legs), [ROUND_LEG, SQUARE_LEG]);
    let stock = all(
        &client,
        CatalogQuery {
            kind: Some(Kind::Stock),
            ..CatalogQuery::default()
        },
    );
    assert_eq!(ids(&stock), [PINE_1X4, PLY_3_4, BASEBOARD]);
    let none = all(
        &client,
        CatalogQuery {
            q: "zzzz".into(),
            ..CatalogQuery::default()
        },
    );
    assert!(none.is_empty());
}

#[test]
fn components_sit_in_three_categories() {
    let server = server::TestServer::start(0).unwrap();
    let tree = client(&server).categories(Some(&Kind::Component)).unwrap();
    let names: Vec<&str> = tree.categories.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Appliances", "Furniture", "Hardware"]);
    assert_eq!(tree.categories[0].count, 1);
    assert_eq!(tree.categories[1].count, 2);
    assert_eq!(tree.categories[2].count, 1);
    assert!(!tree.categories[1].children.is_empty());
}

#[test]
fn every_item_has_a_checked_png_thumbnail() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for summary in all(&client, CatalogQuery::default()) {
        let thumb = summary
            .thumb
            .unwrap_or_else(|| panic!("{} has no thumb", summary.id));
        let bytes = client.blob(&thumb, None).expect("thumb blob");
        assert_eq!(BlobHash::of(&bytes), thumb);
        let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .unwrap_or_else(|e| panic!("{}: {e}", summary.id));
        assert!(
            image.width() >= 16 && image.width() <= 256,
            "{}",
            summary.id
        );
        assert!(
            image.height() >= 16 && image.height() <= 256,
            "{}",
            summary.id
        );
    }
}

#[test]
fn every_item_and_every_file_checks_out() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for text in ALL_IDS {
        let answer = client.item(&id(text)).expect(text);
        assert_eq!(answer.item.id.as_str(), text);
        assert_eq!(answer.version.id.as_str(), text);
        assert_eq!(answer.version.version, answer.item.latest);
        assert!(!answer.item.license.is_empty());
        assert!(!answer.item.provenance.author.is_empty());
        answer.version.validate().unwrap();
        for (path, entry) in &answer.version.files {
            // `file` checks the size and the sha256 of what arrived.
            let bytes = client.file(&answer.version, path).expect(path);
            assert_eq!(bytes.len() as u64, entry.size, "{text} {path}");
            assert_eq!(BlobHash::of(&bytes), entry.sha256, "{text} {path}");
        }
        let again = client
            .version(&id(text), answer.item.latest)
            .expect("version");
        assert_eq!(again, answer.version);
    }
}

#[test]
fn components_are_native_models_with_one_instance() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for text in [ROUND_LEG, SQUARE_LEG, BUTT_HINGE] {
        let answer = client.item(&id(text)).unwrap();
        assert_eq!(answer.item.kind, Kind::Component);
        let bytes = client.file(&answer.version, "model.drydock").expect(text);
        let model = drydock_kernel::format::from_text(std::str::from_utf8(&bytes).unwrap())
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        assert_eq!(model.root().instances().count(), 1, "{text}");
        assert!(model.definitions().count() >= 1, "{text}");
        let (_, instance) = model.root().instances().next().unwrap();
        let body = model
            .body(drydock_kernel::model::BodyId::Definition(
                instance.definition,
            ))
            .expect("the instance's definition");
        assert!(body.geometry().faces().count() > 0, "{text} has no faces");
    }
}

#[test]
fn materials_carry_a_color_and_the_walnut_a_texture() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    for text in [WALNUT, PINE, BIRCH_PLY, BLUE_PAINT, BRASS] {
        let version = client.item(&id(text)).unwrap().version;
        assert_eq!(version.kind, Kind::Material);
        for channel in numbers(&version.attributes["color"], 4) {
            assert!((0.0..=1.0).contains(&channel), "{text}");
        }
    }
    let walnut = client.item(&id(WALNUT)).unwrap().version;
    let path = walnut.attributes["texture"].as_str().expect("texture path");
    assert!(walnut.files.contains_key(path));
    let size = numbers(&walnut.attributes["texture_size_m"], 2);
    assert!(size.iter().all(|s| *s > 0.0));
    let png = client.file(&walnut, path).unwrap();
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
    assert!(image.width() >= 1 && image.width() <= 4096);
    assert!(image.height() >= 1 && image.height() <= 4096);
    let blue = client.item(&id(BLUE_PAINT)).unwrap().version;
    assert!(!blue.attributes.contains_key("texture"));
    assert!(!blue.attributes.contains_key("texture_size_m"));
}

#[test]
fn stock_has_a_board_and_a_sheet() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let board = client.item(&id(PINE_1X4)).unwrap().version;
    assert_eq!(board.kind, Kind::Stock);
    assert!(board.attributes["nominal"].as_str().is_some());
    assert!(board.attributes["thickness_m"].as_f64().unwrap() > 0.0);
    assert!(board.attributes["width_m"].as_f64().unwrap() > 0.0);
    let lengths = board.attributes["lengths_m"].as_array().unwrap();
    assert!(!lengths.is_empty());
    assert!(lengths.iter().all(|l| l.as_f64().is_some_and(|l| l > 0.0)));
    assert!(!board.attributes.contains_key("sheet_size_m"));
    assert!(matches!(
        board.attributes["grain"].as_str(),
        Some("length" | "width" | "none")
    ));

    let sheet = client.item(&id(PLY_3_4)).unwrap().version;
    assert!(sheet.attributes["nominal"].as_str().is_some());
    assert!(sheet.attributes["thickness_m"].as_f64().unwrap() > 0.0);
    assert!(
        numbers(&sheet.attributes["sheet_size_m"], 2)
            .iter()
            .all(|s| *s > 0.0)
    );
    assert!(!sheet.attributes.contains_key("lengths_m"));
    assert!(!sheet.attributes.contains_key("width_m"));
}

#[test]
fn stock_has_trim_with_a_shaped_profile() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let trim = client.item(&id(BASEBOARD)).unwrap().version;
    assert_eq!(trim.kind, Kind::Stock);
    assert!(trim.attributes["nominal"].as_str().is_some());
    assert!(!trim.attributes["lengths_m"].as_array().unwrap().is_empty());
    let width = trim.attributes["width_m"].as_f64().unwrap();
    let thickness = trim.attributes["thickness_m"].as_f64().unwrap();
    let points: Vec<glam::DVec2> = trim.attributes["profile"]
        .as_array()
        .expect("a profile")
        .iter()
        .map(|point| {
            let xy = numbers(point, 2);
            glam::DVec2::new(xy[0], xy[1])
        })
        .collect();
    assert!(points.len() > 4, "a moulded outline, not a rectangle");
    assert!(drydock_kernel::stock_items::profile_is_good(
        &points, width, thickness
    ));
}

#[test]
fn a_blob_over_http_has_the_hash_that_names_it() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    let walnut = client.item(&id(WALNUT)).unwrap().version;
    let (path, entry) = walnut
        .files
        .iter()
        .find(|(p, _)| p.as_str() != "thumb.png")
        .expect("a texture file");
    let (status, body) = raw(
        &server,
        &format!("GET /v1/blobs/{} HTTP/1.1\r\nHost: x\r\n\r\n", entry.sha256),
    );
    assert!(status.contains(" 200 "), "{path}: {status}");
    assert_eq!(body.len() as u64, entry.size);
    assert_eq!(BlobHash::of(&body), entry.sha256);
}

#[test]
fn only_one_version_of_each_item_is_needed_and_unknown_ones_are_not_found() {
    let server = server::TestServer::start(0).unwrap();
    let client = client(&server);
    assert!(client.item(&id("component/nothing/here")).is_err());
    assert!(client.version(&id(ROUND_LEG), 99).is_err());
}

// ---- the cache, offline ----

#[test]
fn cached_items_are_still_listed_when_the_server_is_gone() {
    let dir = temp_dir("offline");
    let make = |url: &str| {
        let cache = Cache::open(
            &dir,
            LIBRARY_ID,
            CacheConfig::default(),
            Arc::new(SystemClock),
        )
        .expect("the handshake's library id fits the cache");
        CachedClient::new(transport(), url, APP, cache)
    };
    let server = server::TestServer::start(0).unwrap();
    let url = server.url();
    let cached = make(&url);
    let page = cached.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(page.origin, Origin::Network);
    assert_eq!(page.value.items.len(), ALL_IDS.len());
    let tree = cached.categories(Some(&Kind::Component)).unwrap();
    assert_eq!(tree.value.categories.len(), 2);
    let item = cached.item(&id(WALNUT)).unwrap();
    let thumb = page
        .value
        .items
        .iter()
        .find(|i| i.id.as_str() == WALNUT)
        .and_then(|i| i.thumb.clone())
        .unwrap();
    cached.blob(&thumb, None).unwrap();
    for path in item.value.version.files.keys() {
        cached.file(&item.value.version, path).unwrap();
    }
    drop(server);

    // A new client over the same cache folder, with nothing listening at the address any more.
    let offline = make(&url);
    offline.set_offline(true);
    let again = offline.catalog(&CatalogQuery::default()).unwrap();
    assert!(again.offline);
    assert_eq!(again.value, page.value);
    assert_eq!(
        offline
            .categories(Some(&Kind::Component))
            .unwrap()
            .value
            .categories
            .len(),
        2
    );
    assert_eq!(offline.item(&id(WALNUT)).unwrap().value, item.value);
    assert!(offline.blob(&thumb, None).unwrap().offline);
}
