// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The fake server is test equipment other tasks rely on, so its own behaviour is pinned here.

mod common;

use std::sync::atomic::AtomicBool;

use common::*;
use drydock_net::{Transport, TransportError};

fn get(w: &World, path: &str) -> Result<String, TransportError> {
    w.server
        .get(&format!("{ROOT}{path}"), &[], 1 << 20)
        .map(|b| String::from_utf8(b).unwrap())
}

#[test]
fn unknown_roots_are_offline_and_unknown_paths_404() {
    let w = world();
    assert_eq!(
        w.server.get("https://elsewhere.test/v1", &[], 1000),
        Err(TransportError::Offline)
    );
    assert_eq!(
        w.server.get("https://lib.testing/v1", &[], 1000),
        Err(TransportError::Offline)
    );
    assert_eq!(get(&w, "/v1/nothing"), Err(TransportError::Http(404)));
    assert_eq!(
        get(&w, "/v1/items/stock/nope"),
        Err(TransportError::Http(404))
    );
    assert_eq!(
        get(
            &w,
            "/v1/items/component/hardware/hinges/euro-35mm/versions/x"
        ),
        Err(TransportError::Http(404))
    );
    assert!(get(&w, "/v1").unwrap().contains("\"library\":\"official\""));
}

#[test]
fn bodies_over_max_bytes_are_too_large() {
    let w = world();
    let url = format!("{ROOT}/v1");
    let len = w.server.get(&url, &[], 1 << 20).unwrap().len() as u64;
    assert!(w.server.get(&url, &[], len).is_ok());
    assert_eq!(
        w.server.get(&url, &[], len - 1),
        Err(TransportError::TooLarge)
    );
}

#[test]
fn requests_are_logged_with_their_headers() {
    let w = world();
    let headers = [("Accept".to_string(), "x/y".to_string())];
    let _ = w.server.get(&format!("{ROOT}/v1"), &headers, 1 << 20);
    let log = w.server.requests();
    assert_eq!(
        (log.len(), log[0].url.as_str(), log[0].headers.clone()),
        (1, "https://lib.test/v1", headers.to_vec())
    );
    w.server.clear_requests();
    assert!(w.server.requests().is_empty());
}

#[test]
fn catalog_pages_are_cut_by_page_size_and_limit() {
    let w = world();
    let page = get(&w, "/v1/catalog").unwrap();
    assert!(page.contains(HINGE) && page.contains(FUTURE) && !page.contains(OAK));
    assert!(page.contains("\"next\":\"c2\""));
    let page = get(&w, "/v1/catalog?cursor=c4").unwrap();
    assert!(page.contains(SPF_2X4) && page.contains(PLY) && !page.contains("\"next\":\"c"));
    let page = get(&w, "/v1/catalog?limit=1").unwrap();
    assert!(page.contains(HINGE) && !page.contains(FUTURE) && page.contains("\"next\":\"c1\""));
    w.server.set_page_size(3);
    assert!(get(&w, "/v1/catalog?limit=10").unwrap().contains(OAK));
    assert_eq!(
        get(&w, "/v1/catalog?cursor=zz"),
        Err(TransportError::Http(400))
    );
}

#[test]
fn catalog_filters_match_like_the_protocol_says() {
    let w = world();
    w.server.set_page_size(50);
    let ids = |query: &str| -> Vec<String> {
        let page: drydock_library::CatalogPage =
            serde_json::from_str(&get(&w, &format!("/v1/catalog?{query}")).unwrap()).unwrap();
        page.items.iter().map(|i| i.id.to_string()).collect()
    };
    assert_eq!(ids("q=EURO"), [HINGE]);
    assert_eq!(ids("q=lumber%20spf"), [SPF_2X4]);
    assert_eq!(
        ids("q=softwood"),
        [METRIC_2X4, SPF_2X4],
        "q matches the category too"
    );
    assert_eq!(ids("kind=material"), [OAK]);
    assert_eq!(ids("kind=parametric"), [FUTURE]);
    assert_eq!(ids("category=Sheet%20goods"), [PLY]);
    assert_eq!(
        ids("category=Lumb"),
        Vec::<String>::new(),
        "a category matches whole segments"
    );
    assert_eq!(ids("tag=lumber&region=us"), [SPF_2X4]);
}

#[test]
fn items_versions_and_blobs() {
    let w = world();
    let item = get(&w, "/v1/items/component/hardware/hinges/euro-35mm").unwrap();
    assert!(item.contains("\"version\":3") && item.contains("Euro hinge"));
    let v1 = get(
        &w,
        "/v1/items/component/hardware/hinges/euro-35mm/versions/1",
    )
    .unwrap();
    assert!(v1.contains("\"version\":1") && !v1.contains("Euro hinge"));
    assert_eq!(
        get(&w, &format!("/v1/blobs/{}", w.hinge_model)).unwrap(),
        String::from_utf8(w.hinge_model_bytes.clone()).unwrap()
    );
    w.server.add_blob_as(&w.hinge_model, b"changed");
    assert_eq!(
        get(&w, &format!("/v1/blobs/{}", w.hinge_model)).unwrap(),
        "changed"
    );
}

#[test]
fn overrides_and_offline_switch() {
    let w = world();
    w.server.set_raw("/v1/catalog?q=a", b"raw!");
    assert_eq!(get(&w, "/v1/catalog?q=a").unwrap(), "raw!");
    w.server.set_status("/v1/catalog?q=a", 429);
    assert_eq!(
        get(&w, "/v1/catalog?q=a"),
        Err(TransportError::Http(429)),
        "a status wins over a raw body"
    );
    w.server.set_offline(true);
    assert_eq!(get(&w, "/v1"), Err(TransportError::Offline));
    assert_eq!(w.server.urls().len(), 3, "offline requests are logged too");
}

#[test]
fn download_writes_the_body() {
    let w = world();
    let dir = std::env::temp_dir().join(format!("drydock-library-fake-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("blob.bin");
    let mut seen = Vec::new();
    w.server
        .download(
            &format!("{ROOT}/v1/blobs/{}", w.hinge_model),
            &[],
            1 << 20,
            &dest,
            &AtomicBool::new(false),
            &mut |n| seen.push(n),
        )
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), w.hinge_model_bytes);
    assert_eq!(seen, [w.hinge_model_bytes.len() as u64]);
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        w.server.download(
            &format!("{ROOT}/v1"),
            &[],
            1 << 20,
            &dest,
            &cancelled,
            &mut |_| {}
        ),
        Err(TransportError::Cancelled)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
