// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The client against the fake server.

mod common;

use std::sync::Arc;

use common::*;
use drydock_library::fake::FakeServer;
use drydock_library::*;

fn connect(w: &World) -> Client {
    Client::connect(w.server.clone(), ROOT, APP).expect("connect")
}

fn last_url(w: &World) -> String {
    w.server.urls().pop().expect("a request")
}

// ---- connect ----

#[test]
fn connect_reads_the_handshake() {
    let w = world();
    let client = connect(&w);
    assert_eq!(client.root(), ROOT);
    assert_eq!(client.handshake().library, "official");
    assert_eq!(client.handshake().title, "Test library");
    let requests = w.server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://lib.test/v1");
    assert_eq!(
        requests[0].headers,
        vec![("Accept".to_string(), "application/json".to_string())]
    );
}

#[test]
fn a_trailing_slash_on_the_root_is_dropped() {
    let w = world();
    let client = Client::connect(w.server.clone(), "https://lib.test/", APP).unwrap();
    assert_eq!(client.root(), ROOT);
    assert_eq!(w.server.urls(), ["https://lib.test/v1"]);
}

#[test]
fn bad_roots_are_refused_without_a_request() {
    let w = world();
    for root in [
        "",
        "lib.test",
        "ftp://lib.test",
        "https://",
        "https://lib.test/ a",
    ] {
        let err = Client::connect(w.server.clone(), root, APP).err().unwrap();
        assert!(matches!(err, LibraryError::BadUrl(_)), "{root:?}: {err:?}");
    }
    assert!(w.server.requests().is_empty());
}

#[test]
fn another_api_version_is_unsupported() {
    let w = world();
    let mut h = handshake("0.1.0");
    h.api = 2;
    w.server.set_root(ROOT, h);
    assert_eq!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::UnsupportedApi(2))
    );
}

#[test]
fn a_library_that_needs_a_newer_drydock_is_refused() {
    let w = world();
    w.server.set_root(ROOT, handshake("0.15.0"));
    for (app, ok) in [
        ("0.14.9", false),
        ("0.15.0", true),
        ("0.15", true),
        ("1.0.0", true),
    ] {
        let result = Client::connect(w.server.clone(), ROOT, app);
        if ok {
            assert!(result.is_ok(), "{app}");
        } else {
            assert_eq!(
                result.err(),
                Some(LibraryError::NeedsNewerClient {
                    min_client: "0.15.0".into()
                }),
                "{app}"
            );
        }
    }
    w.server.set_root(ROOT, handshake("soon"));
    assert!(matches!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::BadResponse(_))
    ));
}

#[test]
fn a_notice_is_kept() {
    let w = world();
    let mut h = handshake("0.1.0");
    h.notice = Some("Maintenance on Friday".into());
    w.server.set_root(ROOT, h);
    assert_eq!(
        connect(&w).handshake().notice.as_deref(),
        Some("Maintenance on Friday")
    );
}

#[test]
fn bad_handshakes_are_refused() {
    let w = world();
    for body in [
        &b"nonsense"[..],
        br#"{"api":1,"library":"official","min_client":"0.1.0"}"#,
        br#"{"api":1,"library":"bad id!","title":"T","min_client":"0.1.0"}"#,
        br#"{"api":1,"library":"","title":"T","min_client":"0.1.0"}"#,
    ] {
        w.server.set_raw("/v1", body);
        let err = Client::connect(w.server.clone(), ROOT, APP).err().unwrap();
        assert!(
            matches!(err, LibraryError::BadResponse(_)),
            "{}: {err:?}",
            String::from_utf8_lossy(body)
        );
    }
    w.server.set_raw(
        "/v1",
        br#"{"api":1,"library":"official","title":"T","min_client":"0.1.0","future":{"a":[1]}}"#,
    );
    assert!(Client::connect(w.server.clone(), ROOT, APP).is_ok());
    w.server
        .set_raw("/v1", &vec![b' '; MAX_JSON_BYTES as usize + 1]);
    assert_eq!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::TooLarge)
    );
}

#[test]
fn connect_failures_are_reported() {
    let w = world();
    w.server.set_offline(true);
    assert_eq!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::Offline)
    );
    w.server.set_offline(false);
    w.server.set_status("/v1", 500);
    assert_eq!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::Http(500))
    );
    w.server.set_status("/v1", 404);
    assert_eq!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::NotFound)
    );
    let nowhere = FakeServer::new("https://other.test", handshake("0.1.0"));
    assert_eq!(
        Client::connect(Arc::new(nowhere), ROOT, APP).err(),
        Some(LibraryError::Offline)
    );
}

fn moved(from: &str, to: &str) -> Handshake {
    let mut h = handshake("0.1.0");
    h.base = Some(to.to_owned());
    let _ = from;
    h
}

#[test]
fn a_base_moves_the_client() {
    let w = world();
    w.server.set_root(ROOT, moved(ROOT, "https://moved.test/"));
    w.server.set_root("https://moved.test", handshake("0.1.0"));
    let client = connect(&w);
    assert_eq!(client.root(), "https://moved.test");
    assert_eq!(
        w.server.urls(),
        ["https://lib.test/v1", "https://moved.test/v1"]
    );
    client.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(last_url(&w), "https://moved.test/v1/catalog");
}

#[test]
fn a_base_equal_to_the_root_is_not_a_move() {
    let w = world();
    w.server.set_root(ROOT, moved(ROOT, "https://lib.test/"));
    let client = connect(&w);
    assert_eq!(client.root(), ROOT);
    assert_eq!(w.server.urls().len(), 1);
}

#[test]
fn up_to_three_moves_are_followed() {
    let w = world();
    let roots = [
        "https://m0.test",
        "https://m1.test",
        "https://m2.test",
        "https://m3.test",
        "https://m4.test",
    ];
    w.server.set_root(ROOT, moved(ROOT, roots[0]));
    for pair in roots.windows(2) {
        w.server.set_root(pair[0], moved(pair[0], pair[1]));
    }
    w.server.set_root(roots[4], handshake("0.1.0"));
    // ROOT -> m0 -> m1 -> m2 is three moves, so start further along to stay inside the limit.
    w.server.set_root("https://m2.test", handshake("0.1.0"));
    let client = connect(&w);
    assert_eq!(client.root(), "https://m2.test");
    // m0 and m1 point on, m2 does not: now make m2 point on too, which is a fourth move.
    w.server
        .set_root("https://m2.test", moved("", "https://m3.test"));
    w.server.set_root("https://m3.test", handshake("0.1.0"));
    assert!(matches!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::BadUrl(_))
    ));
}

#[test]
fn a_loop_of_moves_ends() {
    let w = world();
    w.server.set_root(ROOT, moved(ROOT, "https://b.test"));
    w.server.set_root("https://b.test", moved("", ROOT));
    assert!(matches!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::BadUrl(_))
    ));
    assert!(w.server.urls().len() <= 5);
}

#[test]
fn a_base_must_be_https() {
    let w = world();
    for base in ["http://moved.test", "ftp://moved.test", "moved.test", ""] {
        w.server.clear_requests();
        w.server.set_root(ROOT, moved(ROOT, base));
        assert!(
            matches!(
                Client::connect(w.server.clone(), ROOT, APP).err(),
                Some(LibraryError::BadUrl(_))
            ),
            "{base:?}"
        );
        assert_eq!(w.server.urls(), ["https://lib.test/v1"], "{base:?}");
    }
}

#[test]
fn a_moved_library_that_needs_a_newer_drydock_is_refused() {
    let w = world();
    w.server.set_root(ROOT, moved(ROOT, "https://moved.test"));
    w.server.set_root("https://moved.test", handshake("9.0.0"));
    assert!(matches!(
        Client::connect(w.server.clone(), ROOT, APP).err(),
        Some(LibraryError::NeedsNewerClient { .. })
    ));
}

// ---- catalog and categories ----

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.items.iter().map(|i| i.id.as_str()).collect()
}

fn all_ids(client: &Client, query: &CatalogQuery) -> Vec<String> {
    let mut query = query.clone();
    let mut out = Vec::new();
    for _ in 0..20 {
        let page = client.catalog(&query).unwrap();
        out.extend(page.items.iter().map(|i| i.id.as_str().to_owned()));
        match page.next {
            Some(next) => query.cursor = Some(next),
            None => return out,
        }
    }
    panic!("too many pages");
}

#[test]
fn catalog_urls_carry_only_the_filters_given() {
    let w = world();
    let client = connect(&w);
    client.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(last_url(&w), "https://lib.test/v1/catalog");
    let query = CatalogQuery {
        q: "oak wood".into(),
        kind: Some(Kind::Stock),
        category: "Lumber/Softwood".into(),
        tag: "spf".into(),
        region: "us".into(),
        cursor: Some("c2".into()),
        limit: Some(500),
    };
    client.catalog(&query).unwrap();
    assert_eq!(
        last_url(&w),
        "https://lib.test/v1/catalog?q=oak%20wood&kind=stock&category=Lumber%2FSoftwood&tag=spf&region=us&cursor=c2&limit=100"
    );
    client
        .catalog(&CatalogQuery {
            limit: Some(0),
            ..CatalogQuery::default()
        })
        .unwrap();
    assert_eq!(last_url(&w), "https://lib.test/v1/catalog?limit=1");
    client
        .catalog(&CatalogQuery {
            limit: Some(50),
            tag: "x".into(),
            ..CatalogQuery::default()
        })
        .unwrap();
    assert_eq!(last_url(&w), "https://lib.test/v1/catalog?tag=x&limit=50");
    assert!(
        w.server
            .requests()
            .iter()
            .skip(1)
            .all(|r| r.headers == [("Accept".to_string(), "application/json".to_string())])
    );
}

#[test]
fn paging_follows_next_and_skips_unknown_kinds() {
    let w = world();
    let client = connect(&w);
    let first = client.catalog(&CatalogQuery::default()).unwrap();
    // The first server page is the hinge and the unknown kind; only the hinge is returned.
    assert_eq!(ids(&first), [HINGE]);
    assert_eq!(first.next.as_deref(), Some("c2"));
    assert_eq!(first.items[0].thumb.as_ref(), Some(&w.hinge_thumb));
    assert_eq!(first.items[0].latest, 3);
    assert_eq!(
        all_ids(&client, &CatalogQuery::default()),
        [HINGE, OAK, METRIC_2X4, SPF_2X4, PLY]
    );
}

#[test]
fn catalog_filters_reach_the_server() {
    let w = world();
    w.server.set_page_size(50);
    let client = connect(&w);
    let by = |query: CatalogQuery| all_ids(&client, &query);
    assert_eq!(
        by(CatalogQuery {
            q: "hinge".into(),
            ..Default::default()
        }),
        [HINGE]
    );
    assert_eq!(
        by(CatalogQuery {
            q: "oak WOOD".into(),
            ..Default::default()
        }),
        [OAK]
    );
    assert_eq!(
        by(CatalogQuery {
            kind: Some(Kind::Stock),
            ..Default::default()
        }),
        [METRIC_2X4, SPF_2X4, PLY]
    );
    assert_eq!(
        by(CatalogQuery {
            category: "Lumber".into(),
            ..Default::default()
        }),
        [METRIC_2X4, SPF_2X4]
    );
    assert_eq!(
        by(CatalogQuery {
            category: "Lumber/Softwood".into(),
            ..Default::default()
        }),
        [METRIC_2X4, SPF_2X4]
    );
    assert_eq!(
        by(CatalogQuery {
            region: "us".into(),
            ..Default::default()
        }),
        [SPF_2X4, PLY]
    );
    assert_eq!(
        by(CatalogQuery {
            tag: "spf".into(),
            ..Default::default()
        }),
        [SPF_2X4]
    );
    assert_eq!(
        by(CatalogQuery {
            q: "nothing like this".into(),
            ..Default::default()
        }),
        Vec::<String>::new()
    );
}

#[test]
fn catalog_ignores_unknown_fields_and_drops_unknown_kinds_from_raw_pages() {
    let w = world();
    let client = connect(&w);
    w.server.set_raw(
        "/v1/catalog",
        br#"{"items":[{"id":"x/new","kind":"design","title":"N","latest":1,"colour":"red"},
                      {"id":"stock/a","kind":"stock","title":"A","latest":4,"extra":{"a":1}}],
             "next":"opaque","total":9}"#,
    );
    let page = client.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(ids(&page), ["stock/a"]);
    assert_eq!(page.items[0].latest, 4);
    assert_eq!(page.next.as_deref(), Some("opaque"));
}

#[test]
fn bad_catalog_answers_are_errors() {
    let w = world();
    let client = connect(&w);
    let q = CatalogQuery::default();
    w.server.set_raw(
        "/v1/catalog",
        br#"{"items":[{"id":"Bad Id","kind":"stock","title":"A","latest":1}]}"#,
    );
    assert!(matches!(
        client.catalog(&q),
        Err(LibraryError::BadResponse(_))
    ));
    w.server.set_raw("/v1/catalog", b"[]");
    assert!(matches!(
        client.catalog(&q),
        Err(LibraryError::BadResponse(_))
    ));
    w.server
        .set_raw("/v1/catalog", &vec![b' '; MAX_JSON_BYTES as usize + 1]);
    assert_eq!(client.catalog(&q), Err(LibraryError::TooLarge));
    w.server.set_status("/v1/catalog", 503);
    assert_eq!(client.catalog(&q), Err(LibraryError::Http(503)));
    w.server.set_offline(true);
    assert_eq!(client.catalog(&q), Err(LibraryError::Offline));
}

fn names(nodes: &[CategoryNode]) -> Vec<(&str, u64)> {
    nodes.iter().map(|n| (n.name.as_str(), n.count)).collect()
}

#[test]
fn categories_come_as_a_tree() {
    let w = world();
    let client = connect(&w);
    let all = client.categories(None).unwrap();
    assert_eq!(last_url(&w), "https://lib.test/v1/categories");
    assert_eq!(
        names(&all.categories),
        [
            ("Hardware", 1),
            ("Lumber", 2),
            ("Sheet goods", 1),
            ("Wood", 1)
        ]
    );
    assert_eq!(names(&all.categories[0].children), [("Hinges", 1)]);
    let stock = client.categories(Some(&Kind::Stock)).unwrap();
    assert_eq!(last_url(&w), "https://lib.test/v1/categories?kind=stock");
    assert_eq!(
        names(&stock.categories),
        [("Lumber", 2), ("Sheet goods", 1)]
    );
    assert_eq!(names(&stock.categories[0].children), [("Softwood", 2)]);
}

// ---- items and versions ----

#[test]
fn an_item_comes_with_its_latest_version() {
    let w = world();
    let client = connect(&w);
    let got = client.item(&id(HINGE)).unwrap();
    assert_eq!(
        last_url(&w),
        "https://lib.test/v1/items/component/hardware/hinges/euro-35mm"
    );
    assert_eq!(
        (
            got.item.title.as_str(),
            got.item.latest,
            got.version.version
        ),
        ("Euro hinge 35 mm", 3, 3)
    );
    assert_eq!(got.version.kind, Kind::Component);
    assert_eq!(got.version.files["model.drydock"].sha256, w.hinge_model);
    assert_eq!(got.item.provenance.author, "Test");
    assert_eq!(client.item(&id(SPF_2X4)).unwrap().version.version, 2);
}

#[test]
fn a_version_is_fetched_by_number() {
    let w = world();
    let client = connect(&w);
    let v2 = client.version(&id(HINGE), 2).unwrap();
    assert_eq!(
        last_url(&w),
        "https://lib.test/v1/items/component/hardware/hinges/euro-35mm/versions/2"
    );
    assert_eq!((v2.id.as_str(), v2.version), (HINGE, 2));
    assert_eq!(
        client.version(&id(HINGE), 3).unwrap(),
        client.item(&id(HINGE)).unwrap().version
    );
}

#[test]
fn missing_items_and_versions_are_not_found() {
    let w = world();
    let client = connect(&w);
    assert_eq!(client.item(&id("stock/nope")), Err(LibraryError::NotFound));
    assert_eq!(client.version(&id(HINGE), 9), Err(LibraryError::NotFound));
    assert_eq!(
        client.version(&id("stock/nope"), 1),
        Err(LibraryError::NotFound)
    );
}

#[test]
fn an_unknown_kind_is_refused_by_name() {
    let w = world();
    let client = connect(&w);
    assert_eq!(
        client.item(&id(FUTURE)).err(),
        Some(LibraryError::UnknownKind("parametric".into()))
    );
    assert_eq!(
        client.version(&id(FUTURE), 1).err(),
        Some(LibraryError::UnknownKind("parametric".into()))
    );
}

#[test]
fn answers_for_something_else_are_refused() {
    let w = world();
    let client = connect(&w);
    let hinge_path = "/v1/items/component/hardware/hinges/euro-35mm";
    let other = serde_json::to_vec(&client.item(&id(SPF_2X4)).unwrap()).unwrap();
    w.server.set_raw(hinge_path, &other);
    assert!(
        matches!(client.item(&id(HINGE)), Err(LibraryError::BadResponse(_))),
        "another item"
    );

    let oak = client.item(&id(OAK)).unwrap();
    let mut answer = oak.clone();
    answer.version.id = id(PLY);
    w.server.set_raw(
        "/v1/items/material/wood/white-oak",
        &serde_json::to_vec(&answer).unwrap(),
    );
    assert!(
        matches!(client.item(&id(OAK)), Err(LibraryError::BadResponse(_))),
        "version of another id"
    );

    let mut answer = oak.clone();
    answer.version.version = 7;
    w.server.set_raw(
        "/v1/items/material/wood/white-oak",
        &serde_json::to_vec(&answer).unwrap(),
    );
    assert!(
        matches!(client.item(&id(OAK)), Err(LibraryError::BadResponse(_))),
        "not the latest"
    );

    let mut answer = oak;
    answer.version.kind = Kind::Stock;
    w.server.set_raw(
        "/v1/items/material/wood/white-oak",
        &serde_json::to_vec(&answer).unwrap(),
    );
    assert!(
        matches!(client.item(&id(OAK)), Err(LibraryError::BadResponse(_))),
        "version of another kind"
    );

    let v1 = serde_json::to_vec(&client.version(&id(HINGE), 1).unwrap()).unwrap();
    w.server.set_raw(&format!("{hinge_path}/versions/2"), &v1);
    assert!(
        matches!(
            client.version(&id(HINGE), 2),
            Err(LibraryError::BadResponse(_))
        ),
        "another number"
    );
}

#[test]
fn manifests_are_limited_and_validated() {
    let w = world();
    let client = connect(&w);
    let path = "/v1/items/material/wood/white-oak/versions/1";
    w.server.set_raw(path, &vec![b' '; MAX_MANIFEST_BYTES + 1]);
    assert_eq!(client.version(&id(OAK), 1), Err(LibraryError::TooLarge));
    w.server.set_raw(path, br#"{"id":"material/wood/white-oak","version":1,"kind":"material","schema":1,"files":{"../x":{"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","size":1}}}"#);
    assert!(matches!(
        client.version(&id(OAK), 1),
        Err(LibraryError::BadResponse(_))
    ));
    w.server.set_raw(path, br#"{"id":"material/wood/white-oak","version":1,"kind":"material","schema":1,"extra":[1,2],"attributes":{"color":[1,0,0,1]}}"#);
    assert_eq!(
        client.version(&id(OAK), 1).unwrap().attributes["color"],
        serde_json::json!([1, 0, 0, 1])
    );
    w.server.set_status(path, 500);
    assert_eq!(client.version(&id(OAK), 1), Err(LibraryError::Http(500)));
}

// ---- blobs ----

#[test]
fn a_blob_is_fetched_and_checked() {
    let w = world();
    let client = connect(&w);
    let bytes = client
        .blob(&w.hinge_model, Some(w.hinge_model_bytes.len() as u64))
        .unwrap();
    assert_eq!(bytes, w.hinge_model_bytes);
    let request = w.server.requests().pop().unwrap();
    assert_eq!(
        request.url,
        format!("https://lib.test/v1/blobs/{}", w.hinge_model)
    );
    assert!(request.headers.is_empty(), "{:?}", request.headers);
    assert_eq!(
        client.blob(&w.hinge_thumb, None).unwrap(),
        b"\x89PNG not really"
    );
}

#[test]
fn a_tampered_blob_is_refused() {
    let w = world();
    let client = connect(&w);
    let wanted = BlobHash::of(b"good bytes");
    w.server.add_blob_as(&wanted, b"evil bytes");
    assert_eq!(client.blob(&wanted, None), Err(LibraryError::HashMismatch));
    assert_eq!(
        client.blob(&wanted, Some(10)),
        Err(LibraryError::HashMismatch)
    );
}

#[test]
fn a_blob_must_have_the_declared_size() {
    let w = world();
    let client = connect(&w);
    let len = w.hinge_model_bytes.len() as u64;
    // Longer than declared: the transport stops reading at the declared size.
    assert_eq!(
        client.blob(&w.hinge_model, Some(len - 1)),
        Err(LibraryError::TooLarge)
    );
    // Shorter than declared.
    assert_eq!(
        client.blob(&w.hinge_model, Some(len + 5)),
        Err(LibraryError::SizeMismatch {
            expected: len + 5,
            actual: len
        })
    );
}

#[test]
fn a_blob_over_the_limit_is_never_requested() {
    let w = world();
    let client = connect(&w);
    w.server.clear_requests();
    assert_eq!(
        client.blob(&w.hinge_model, Some(MAX_BLOB_BYTES + 1)),
        Err(LibraryError::TooLarge)
    );
    assert!(w.server.requests().is_empty());
}

#[test]
fn a_blob_with_no_declared_size_is_limited_to_the_blob_limit() {
    let w = world();
    let client = connect(&w);
    let big = vec![7u8; MAX_BLOB_BYTES as usize + 1];
    let hash = w.server.add_blob(&big);
    assert_eq!(client.blob(&hash, None), Err(LibraryError::TooLarge));
}

#[test]
fn missing_blobs_and_failures() {
    let w = world();
    let client = connect(&w);
    assert_eq!(
        client.blob(&BlobHash::of(b"unknown"), None),
        Err(LibraryError::NotFound)
    );
    w.server.set_offline(true);
    assert_eq!(
        client.blob(&w.hinge_model, None),
        Err(LibraryError::Offline)
    );
}

#[test]
fn a_version_file_is_fetched_by_path() {
    let w = world();
    let client = connect(&w);
    let version = client.item(&id(HINGE)).unwrap().version;
    assert_eq!(
        client.file(&version, "model.drydock").unwrap(),
        w.hinge_model_bytes
    );
    assert_eq!(
        client.file(&version, "nope.txt"),
        Err(LibraryError::NoSuchFile("nope.txt".into()))
    );

    // The manifest's size is enforced too.
    let mut wrong_size = version.clone();
    wrong_size.files.get_mut("model.drydock").unwrap().size += 1;
    assert!(matches!(
        client.file(&wrong_size, "model.drydock"),
        Err(LibraryError::SizeMismatch { .. })
    ));

    // And its hash.
    let mut wrong_hash = version;
    wrong_hash.files.get_mut("model.drydock").unwrap().sha256 = BlobHash::of(b"other");
    w.server
        .add_blob_as(&BlobHash::of(b"other"), &w.hinge_model_bytes);
    assert_eq!(
        client.file(&wrong_hash, "model.drydock"),
        Err(LibraryError::HashMismatch)
    );
}
