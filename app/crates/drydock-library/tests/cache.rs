// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-cache: the on-disk cache and the cached client, against the fake server.
//! See docs/specs/m14-library-cache.md.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use common::{APP, HINGE, PLY, ROOT, SPF_2X4, World, id, world};
use drydock_library::cache::{
    Cache, CacheConfig, CachedClient, Clock, DEFAULT_FRESH_SECS, DEFAULT_MAX_BLOB_BYTES,
    ManualClock, Origin,
};
use drydock_library::{BlobHash, CatalogQuery, Kind, LibraryError};

const START: u64 = 1_000_000;

/// A fresh, empty directory for one test.
fn scratch(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "drydock-library-cache-{}-{}-{name}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn clock() -> Arc<ManualClock> {
    Arc::new(ManualClock::new(START))
}

fn config(max_blob_bytes: u64) -> CacheConfig {
    CacheConfig {
        fresh_secs: 300,
        max_blob_bytes,
    }
}

fn open(root: &Path, library: &str, cfg: CacheConfig, clock: &Arc<ManualClock>) -> Cache {
    Cache::open(root, library, cfg, clock.clone()).expect("open cache")
}

fn client_with(w: &World, root: &Path, cfg: CacheConfig, clock: &Arc<ManualClock>) -> CachedClient {
    CachedClient::new(
        w.server.clone(),
        ROOT,
        APP,
        open(root, "official", cfg, clock),
    )
}

fn client(w: &World, root: &Path, clock: &Arc<ManualClock>) -> CachedClient {
    client_with(w, root, CacheConfig::default(), clock)
}

fn all_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(all_files(&p));
        } else {
            out.push(p);
        }
    }
    out
}

fn set_mtime(path: &Path, secs: u64) {
    let f = fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

fn bytes_of(n: u8, len: usize) -> Vec<u8> {
    vec![n; len]
}

// ---- the cache on its own -----------------------------------------------------------------

#[test]
fn defaults_match_the_constants() {
    let c = CacheConfig::default();
    assert_eq!(c.fresh_secs, DEFAULT_FRESH_SECS);
    assert_eq!(DEFAULT_FRESH_SECS, 300);
    assert_eq!(c.max_blob_bytes, DEFAULT_MAX_BLOB_BYTES);
    assert_eq!(DEFAULT_MAX_BLOB_BYTES, 512 * 1024 * 1024);
}

#[test]
fn manual_clock_moves_by_hand() {
    let c = ManualClock::new(10);
    assert_eq!(c.now_secs(), 10);
    c.advance(5);
    assert_eq!(c.now_secs(), 15);
    c.set(3);
    assert_eq!(c.now_secs(), 3);
}

#[test]
fn library_ids_that_are_not_safe_folder_names_are_refused() {
    let root = scratch("ids");
    let clock = clock();
    for bad in ["", "..", "a/b", "a\\b", "a b", ".hidden", &"x".repeat(65)] {
        let err = Cache::open(&root, bad, CacheConfig::default(), clock.clone())
            .err()
            .unwrap_or_else(|| panic!("{bad:?} should be refused"));
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "{bad:?}");
    }
    for good in ["official", "My-Lib_2", &"x".repeat(64)] {
        assert!(Cache::open(&root, good, CacheConfig::default(), clock.clone()).is_ok());
    }
    assert!(root.join("official").is_dir());
}

#[test]
fn blobs_are_kept_by_their_hash() {
    let root = scratch("blobs");
    let c = open(&root, "official", CacheConfig::default(), &clock());
    let hash = c.put_blob(b"some bytes").unwrap();
    assert_eq!(hash, BlobHash::of(b"some bytes"));
    assert_eq!(c.get_blob(&hash).as_deref(), Some(&b"some bytes"[..]));
    let path = c.blob_path(&hash);
    assert!(path.is_file());
    assert!(path.starts_with(c.dir()));
    assert!(c.dir().starts_with(&root));
    assert_eq!(path.file_name().unwrap().to_str().unwrap(), hash.as_str());
    assert_eq!(c.library(), "official");
    assert_eq!(c.blob_bytes(), 10);
    // Putting the same bytes again changes nothing.
    assert_eq!(c.put_blob(b"some bytes").unwrap(), hash);
    assert_eq!(c.blob_bytes(), 10);
    // A hash that was never stored is a miss.
    assert_eq!(c.get_blob(&BlobHash::of(b"other")), None);
}

#[test]
fn each_library_has_its_own_folder() {
    let root = scratch("libs");
    let clock = clock();
    let a = open(&root, "official", CacheConfig::default(), &clock);
    let b = open(&root, "shop", CacheConfig::default(), &clock);
    let hash = a.put_blob(b"only in a").unwrap();
    assert_eq!(b.get_blob(&hash), None);
    assert_ne!(a.dir(), b.dir());
    a.put_entry("k", b"va").unwrap();
    assert_eq!(b.get_entry("k"), None);
}

#[test]
fn a_blob_whose_bytes_changed_is_deleted_and_missed() {
    let root = scratch("corrupt");
    let c = open(&root, "official", CacheConfig::default(), &clock());
    let hash = c.put_blob(b"good bytes").unwrap();
    let path = c.blob_path(&hash);
    fs::write(&path, b"evil bytes").unwrap(); // same length, other content
    assert_eq!(c.get_blob(&hash), None);
    assert!(!path.exists(), "the damaged file is deleted");

    let hash = c.put_blob(b"good bytes").unwrap();
    fs::write(&path, b"good").unwrap(); // truncated
    assert_eq!(c.get_blob(&hash), None);
    assert!(!path.exists());

    // And a clean put works again afterwards.
    c.put_blob(b"good bytes").unwrap();
    assert_eq!(c.get_blob(&hash).as_deref(), Some(&b"good bytes"[..]));
}

#[test]
fn the_least_recently_used_blob_is_evicted_first() {
    let root = scratch("lru");
    let clock = clock();
    let c = open(&root, "official", config(300), &clock);
    let a = c.put_blob(&bytes_of(1, 100)).unwrap();
    clock.advance(10);
    let b = c.put_blob(&bytes_of(2, 100)).unwrap();
    clock.advance(10);
    let cc = c.put_blob(&bytes_of(3, 100)).unwrap();
    assert_eq!(c.blob_bytes(), 300, "exactly at the cap is kept");
    clock.advance(10);
    assert!(c.get_blob(&a).is_some(), "reading a makes it recently used");
    clock.advance(10);
    let d = c.put_blob(&bytes_of(4, 100)).unwrap();
    assert!(c.get_blob(&b).is_none(), "b was the least recently used");
    assert!(c.get_blob(&a).is_some());
    assert!(c.get_blob(&cc).is_some());
    assert!(c.get_blob(&d).is_some());
    assert_eq!(c.blob_bytes(), 300);
}

#[test]
fn eviction_can_remove_several_and_never_the_new_blob() {
    let root = scratch("lru2");
    let clock = clock();
    let c = open(&root, "official", config(250), &clock);
    let mut small = Vec::new();
    for n in 0..4u8 {
        clock.advance(1);
        small.push(c.put_blob(&bytes_of(n, 50)).unwrap());
    }
    assert_eq!(c.blob_bytes(), 200);
    clock.advance(1);
    let big = c.put_blob(&bytes_of(9, 200)).unwrap();
    // 200 + 200 > 250: the oldest three go (250 is within the cap, 300 was not).
    assert!(c.get_blob(&big).is_some());
    assert!(c.blob_bytes() <= 250);
    assert!(c.get_blob(&small[0]).is_none());
    assert!(c.get_blob(&small[1]).is_none());
    assert!(c.get_blob(&small[2]).is_none());
    assert!(c.get_blob(&small[3]).is_some());

    // A single blob over the cap is still kept; everything else goes.
    clock.advance(1);
    let huge = c.put_blob(&bytes_of(7, 400)).unwrap();
    assert!(c.get_blob(&huge).is_some());
    assert!(c.get_blob(&big).is_none());
    assert_eq!(c.blob_bytes(), 400);
}

#[test]
fn writes_leave_no_temporary_files() {
    let root = scratch("tmp");
    let c = open(&root, "official", CacheConfig::default(), &clock());
    for n in 0..5u8 {
        c.put_blob(&bytes_of(n, 10)).unwrap();
        c.put_entry(&format!("key{n}"), b"body").unwrap();
    }
    let names: Vec<String> = all_files(c.dir())
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().all(|n| !n.starts_with(".tmp")),
        "files: {names:?}"
    );
    assert!(names.len() >= 10);
}

#[test]
fn old_temporary_files_are_removed_when_a_cache_is_opened() {
    let root = scratch("oldtmp");
    let clock = clock();
    let c = open(&root, "official", CacheConfig::default(), &clock);
    let hash = c.put_blob(b"keep me").unwrap();
    let dir = c.blob_path(&hash).parent().unwrap().to_owned();
    drop(c);
    let old = dir.join(".tmp-old");
    let young = dir.join(".tmp-young");
    fs::write(&old, b"half a file").unwrap();
    fs::write(&young, b"being written now").unwrap();
    set_mtime(&old, START - 2 * 3600);
    set_mtime(&young, START - 60);
    let c = open(&root, "official", CacheConfig::default(), &clock);
    assert!(!old.exists(), "older than an hour: removed");
    assert!(young.exists(), "another process may still be writing it");
    assert!(c.get_blob(&hash).is_some());
}

#[test]
fn entries_remember_when_they_were_stored() {
    let root = scratch("entries");
    let clock = clock();
    let c = open(&root, "official", CacheConfig::default(), &clock);
    assert_eq!(c.get_entry("a/key?x=1"), None);
    c.put_entry("a/key?x=1", b"{\"v\":1}").unwrap();
    clock.advance(42);
    c.put_entry("other", b"2").unwrap();
    let e = c.get_entry("a/key?x=1").unwrap();
    assert_eq!(e.body, b"{\"v\":1}");
    assert_eq!(e.fetched_at, START);
    assert_eq!(c.get_entry("other").unwrap().fetched_at, START + 42);
    // Storing again replaces it.
    c.put_entry("a/key?x=1", b"new").unwrap();
    let e = c.get_entry("a/key?x=1").unwrap();
    assert_eq!((e.body.as_slice(), e.fetched_at), (&b"new"[..], START + 42));
    // A new handle on the same folder sees the same entries.
    let again = open(&root, "official", CacheConfig::default(), &clock);
    assert_eq!(again.get_entry("other").unwrap().body, b"2");
}

#[test]
fn a_damaged_entry_is_deleted_and_missed() {
    let root = scratch("badentry");
    let c = open(&root, "official", CacheConfig::default(), &clock());
    c.put_entry("k", b"body").unwrap();
    let path = c.entry_path("k");
    assert!(path.is_file());
    fs::write(&path, b"\x00\x01 not an entry").unwrap();
    assert_eq!(c.get_entry("k"), None);
    assert!(!path.exists());
    // An entry file never answers for another key.
    c.put_entry("k", b"body").unwrap();
    c.put_entry("j", b"other").unwrap();
    fs::copy(c.entry_path("j"), c.entry_path("k")).unwrap();
    assert_eq!(c.get_entry("k"), None);
}

#[test]
fn two_handles_on_one_folder_do_not_corrupt_it() {
    let root = scratch("threads");
    let clock = clock();
    let shared: Vec<Vec<u8>> = (0..6u8).map(|n| bytes_of(n, 1000 + n as usize)).collect();
    // No eviction: whatever a thread puts it can read back at once.
    std::thread::scope(|s| {
        for t in 0..8u8 {
            let (root, clock, shared) = (&root, &clock, &shared);
            s.spawn(move || {
                let c = open(root, "official", CacheConfig::default(), clock);
                for round in 0..20u8 {
                    for bytes in shared {
                        let h = c.put_blob(bytes).unwrap();
                        assert_eq!(c.get_blob(&h).as_deref(), Some(bytes.as_slice()));
                    }
                    let own = bytes_of(100 + t, 300 + round as usize);
                    let h = c.put_blob(&own).unwrap();
                    assert_eq!(c.get_blob(&h), Some(own));
                    c.put_entry("shared", format!("{t}-{round}").as_bytes())
                        .unwrap();
                    assert!(c.get_entry("shared").is_some(), "never half written");
                }
            });
        }
    });
    let c = open(&root, "official", CacheConfig::default(), &clock);
    for bytes in &shared {
        assert!(c.get_blob(&BlobHash::of(bytes)).is_some());
    }
    // With a small cap and eviction racing: a hit is always right, and nothing is left damaged.
    std::thread::scope(|s| {
        for t in 0..8u8 {
            let (root, clock, shared) = (&root, &clock, &shared);
            s.spawn(move || {
                let c = open(root, "official", config(3000), clock);
                for round in 0..20u8 {
                    for bytes in shared {
                        let h = c.put_blob(bytes).unwrap();
                        if let Some(got) = c.get_blob(&h) {
                            assert_eq!(&got, bytes);
                        }
                    }
                    c.put_blob(&bytes_of(t, 200 + round as usize)).unwrap();
                }
            });
        }
    });
    for path in all_files(c.dir()) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!name.starts_with(".tmp"), "left over: {name}");
        if let Ok(hash) = BlobHash::new(&name)
            && c.blob_path(&hash) == path
        {
            let got = fs::read(&path).unwrap();
            assert_eq!(BlobHash::of(&got), hash, "damaged blob");
        }
    }
}

// ---- the cached client: short-lived answers -----------------------------------------------

#[test]
fn a_fresh_answer_is_served_without_a_request() {
    let (w, root, clock) = (world(), scratch("fresh"), clock());
    let c = client(&w, &root, &clock);
    assert!(
        w.server.urls().is_empty(),
        "creating the client sends nothing"
    );
    let first = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(first.origin, Origin::Network);
    assert_eq!((first.age_secs, first.offline), (0, false));
    assert_eq!(
        first.value.items.len(),
        1,
        "two on the page, one of an unknown kind dropped"
    );
    assert_eq!(
        w.server.urls(),
        ["https://lib.test/v1", "https://lib.test/v1/catalog"]
    );
    w.server.clear_requests();
    clock.advance(299);
    let second = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(second.origin, Origin::Cache);
    assert_eq!((second.age_secs, second.offline), (299, false));
    assert_eq!(second.value, first.value);
    assert!(w.server.urls().is_empty());
}

#[test]
fn an_answer_goes_stale_at_exactly_the_freshness_limit() {
    let (w, root, clock) = (world(), scratch("limit"), clock());
    let c = client(&w, &root, &clock);
    c.catalog(&CatalogQuery::default()).unwrap();
    w.server.clear_requests();
    clock.advance(300);
    let again = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(again.origin, Origin::Network);
    let urls = w.server.urls();
    assert!(urls.iter().any(|u| u.ends_with("/v1/catalog")), "{urls:?}");
    // The new answer starts a new freshness period.
    w.server.clear_requests();
    clock.advance(10);
    assert_eq!(
        c.catalog(&CatalogQuery::default()).unwrap().origin,
        Origin::Cache
    );
    assert!(w.server.urls().is_empty());
}

#[test]
fn every_query_and_page_has_its_own_entry() {
    let (w, root, clock) = (world(), scratch("pages"), clock());
    let c = client(&w, &root, &clock);
    let page1 = c.catalog(&CatalogQuery::default()).unwrap().value;
    let cursor = page1.next.clone().expect("six items, two a page");
    let q2 = CatalogQuery {
        cursor: Some(cursor),
        ..CatalogQuery::default()
    };
    let page2 = c.catalog(&q2).unwrap();
    assert_eq!(page2.origin, Origin::Network);
    assert_ne!(page2.value.items, page1.items);
    let oak = CatalogQuery {
        q: "oak".into(),
        ..CatalogQuery::default()
    };
    let found = c.catalog(&oak).unwrap();
    assert_eq!(found.origin, Origin::Network);
    assert_eq!(found.value.items.len(), 1);
    let stock = CatalogQuery {
        kind: Some(Kind::Stock),
        ..CatalogQuery::default()
    };
    assert_eq!(c.catalog(&stock).unwrap().origin, Origin::Network);
    // All four come back from the cache now, each its own.
    w.server.clear_requests();
    assert_eq!(c.catalog(&CatalogQuery::default()).unwrap().value, page1);
    assert_eq!(c.catalog(&q2).unwrap().value, page2.value);
    assert_eq!(c.catalog(&oak).unwrap().value, found.value);
    assert_eq!(c.catalog(&stock).unwrap().origin, Origin::Cache);
    assert!(w.server.urls().is_empty());
}

#[test]
fn categories_and_items_are_cached_too() {
    let (w, root, clock) = (world(), scratch("cats"), clock());
    let c = client(&w, &root, &clock);
    let all = c.categories(None).unwrap();
    let stock = c.categories(Some(&Kind::Stock)).unwrap();
    assert_ne!(all.value, stock.value, "the kind is part of the entry");
    let item = c.item(&id(SPF_2X4)).unwrap();
    assert_eq!(item.value.item.latest, 2);
    w.server.clear_requests();
    assert_eq!(c.categories(None).unwrap().value, all.value);
    assert_eq!(c.categories(Some(&Kind::Stock)).unwrap().value, stock.value);
    let item_again = c.item(&id(SPF_2X4)).unwrap();
    assert_eq!(item_again.origin, Origin::Cache);
    assert_eq!(item_again.value, item.value);
    assert!(w.server.urls().is_empty());
    // A different item is a different entry.
    assert_eq!(c.item(&id(PLY)).unwrap().origin, Origin::Network);
}

#[test]
fn the_handshake_is_cached_and_a_later_client_reuses_it() {
    let (w, root, clock) = (world(), scratch("hs"), clock());
    {
        let c = client(&w, &root, &clock);
        let hs = c.handshake().unwrap();
        assert_eq!(hs.origin, Origin::Network);
        assert_eq!(hs.value.library, "official");
        assert_eq!(c.handshake().unwrap().origin, Origin::Cache);
        assert_eq!(w.server.urls().len(), 1);
    }
    // A new run: the stored handshake is still fresh, so the first catalog call is one request.
    w.server.clear_requests();
    clock.advance(100);
    let c = client(&w, &root, &clock);
    assert_eq!(c.handshake().unwrap().origin, Origin::Cache);
    c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(w.server.urls(), ["https://lib.test/v1/catalog"]);
    // Past the limit the handshake is read again.
    w.server.clear_requests();
    clock.advance(400);
    let c = client(&w, &root, &clock);
    let hs = c.handshake().unwrap();
    assert_eq!(hs.origin, Origin::Network);
    assert_eq!(w.server.urls(), ["https://lib.test/v1"]);
}

#[test]
fn a_moved_library_is_remembered() {
    let (w, root, clock) = (world(), scratch("moved"), clock());
    let mut moved = common::handshake("0.1.0");
    moved.base = Some("https://moved.test".into());
    w.server.set_root(ROOT, moved);
    w.server
        .set_root("https://moved.test", common::handshake("0.1.0"));
    let c = client(&w, &root, &clock);
    c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(c.root(), "https://moved.test");
    // The next run starts at the new root without asking the old one.
    let next = client(&w, &root, &clock);
    assert_eq!(next.root(), "https://moved.test");
    w.server.clear_requests();
    next.catalog(&CatalogQuery {
        q: "oak".into(),
        ..CatalogQuery::default()
    })
    .unwrap();
    let urls = w.server.urls();
    assert_eq!(urls.len(), 1, "{urls:?}");
    assert!(
        urls[0].starts_with("https://moved.test/v1/catalog"),
        "{urls:?}"
    );
}

#[test]
fn a_library_cannot_fill_another_librarys_cache() {
    let (w, root, clock) = (world(), scratch("mismatch"), clock());
    let c = CachedClient::new(
        w.server.clone(),
        ROOT,
        APP,
        open(&root, "other", CacheConfig::default(), &clock),
    );
    let err = c.catalog(&CatalogQuery::default()).err().unwrap();
    assert!(matches!(err, LibraryError::BadResponse(_)), "{err:?}");
    assert!(
        all_files(c.cache().dir()).is_empty(),
        "nothing from that library was stored"
    );
}

// ---- offline ------------------------------------------------------------------------------

/// A client that has seen the catalog, the categories, an item and a blob, a day ago.
fn warmed(w: &World, root: &Path, clock: &Arc<ManualClock>) -> BlobHash {
    let c = client(w, root, clock);
    c.catalog(&CatalogQuery::default()).unwrap();
    c.categories(None).unwrap();
    let item = c.item(&id(HINGE)).unwrap().value;
    let entry = &item.version.files["model.drydock"];
    let blob = c.blob(&entry.sha256, Some(entry.size)).unwrap();
    assert_eq!(blob.value, w.hinge_model_bytes);
    clock.advance(86_400);
    entry.sha256.clone()
}

#[test]
fn when_the_library_is_down_old_answers_are_served_and_marked() {
    let (w, root, clock) = (world(), scratch("down"), clock());
    let model = warmed(&w, &root, &clock);
    w.server.set_offline(true);
    // A new run (a new client on the same folder): nothing is in memory.
    let c = client(&w, &root, &clock);
    let page = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!(page.origin, Origin::Stale);
    assert!(page.offline);
    assert_eq!(page.age_secs, 86_400);
    assert_eq!(page.value.items.len(), 1);
    let cats = c.categories(None).unwrap();
    assert_eq!((cats.origin, cats.offline), (Origin::Stale, true));
    let item = c.item(&id(HINGE)).unwrap();
    assert_eq!((item.origin, item.offline), (Origin::Stale, true));
    assert_eq!(item.value.item.latest, 3);
    let hs = c.handshake().unwrap();
    assert_eq!((hs.origin, hs.offline), (Origin::Stale, true));
    // Blobs and versions never go stale; they are just offline.
    let blob = c.blob(&model, None).unwrap();
    assert_eq!(blob.origin, Origin::Cache);
    assert_eq!(blob.value, w.hinge_model_bytes);
    let version = c.version(&id(HINGE), 3).unwrap();
    assert_eq!(version.origin, Origin::Cache);
    // What was never fetched is an error, not an empty answer.
    let never = CatalogQuery {
        q: "never asked".into(),
        ..CatalogQuery::default()
    };
    assert_eq!(c.catalog(&never).err(), Some(LibraryError::Offline));
    assert_eq!(c.item(&id(PLY)).err(), Some(LibraryError::Offline));
    assert_eq!(
        c.blob(&BlobHash::of(b"never"), None).err(),
        Some(LibraryError::Offline)
    );
}

#[test]
fn nothing_cached_and_no_network_is_offline() {
    let (w, root, clock) = (world(), scratch("empty"), clock());
    w.server.set_offline(true);
    let c = client(&w, &root, &clock);
    assert_eq!(
        c.catalog(&CatalogQuery::default()).err(),
        Some(LibraryError::Offline)
    );
    assert_eq!(c.handshake().err(), Some(LibraryError::Offline));
}

#[test]
fn server_errors_also_fall_back_to_stale_answers() {
    let (w, root, clock) = (world(), scratch("5xx"), clock());
    warmed(&w, &root, &clock);
    w.server.set_status("/v1/catalog", 503);
    let c = client(&w, &root, &clock);
    let page = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!((page.origin, page.offline), (Origin::Stale, true));
    // With no stale copy the failure is reported as it is.
    let other = CatalogQuery {
        q: "oak".into(),
        ..CatalogQuery::default()
    };
    w.server.set_status("/v1/catalog?q=oak", 503);
    assert_eq!(c.catalog(&other).err(), Some(LibraryError::Http(503)));
}

#[test]
fn a_missing_item_is_not_papered_over_with_a_stale_copy() {
    let (w, root, clock) = (world(), scratch("gone"), clock());
    warmed(&w, &root, &clock);
    w.server.set_status(&format!("/v1/items/{HINGE}"), 404);
    let c = client(&w, &root, &clock);
    assert_eq!(c.item(&id(HINGE)).err(), Some(LibraryError::NotFound));
}

#[test]
fn a_refusal_from_the_library_is_not_papered_over_either() {
    let (w, root, clock) = (world(), scratch("refused"), clock());
    warmed(&w, &root, &clock);
    w.server.set_root(ROOT, common::handshake("99.0.0"));
    let c = client(&w, &root, &clock);
    let err = c.catalog(&CatalogQuery::default()).err().unwrap();
    assert!(
        matches!(err, LibraryError::NeedsNewerClient { .. }),
        "{err:?}"
    );
}

#[test]
fn offline_mode_sends_no_request_at_all() {
    let (w, root, clock) = (world(), scratch("mode"), clock());
    let model = warmed(&w, &root, &clock);
    let c = client(&w, &root, &clock);
    assert!(!c.is_offline());
    c.set_offline(true);
    assert!(c.is_offline());
    w.server.clear_requests();
    let page = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!((page.origin, page.offline), (Origin::Stale, true));
    assert_eq!(c.handshake().unwrap().origin, Origin::Stale);
    assert_eq!(c.item(&id(HINGE)).unwrap().origin, Origin::Stale);
    assert_eq!(c.blob(&model, None).unwrap().value, w.hinge_model_bytes);
    assert!(
        c.catalog(&CatalogQuery {
            q: "x".into(),
            ..CatalogQuery::default()
        })
        .is_err()
    );
    assert!(c.item(&id(PLY)).is_err());
    assert!(c.blob(&BlobHash::of(b"never"), None).is_err());
    assert!(w.server.urls().is_empty(), "{:?}", w.server.urls());
    // A fresh answer in offline mode is still marked: the library was not asked. (`warmed`
    // let a day pass; rewind the manual clock so the entry is fresh again.)
    clock.set(START + 1);
    let page = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!((page.origin, page.offline), (Origin::Cache, true));
    assert!(w.server.urls().is_empty());
    // Back online: requests flow again.
    clock.advance(1000);
    c.set_offline(false);
    w.server.clear_requests();
    let page = c.catalog(&CatalogQuery::default()).unwrap();
    assert_eq!((page.origin, page.offline), (Origin::Network, false));
    assert!(!w.server.urls().is_empty());
}

// ---- versions, blobs ----------------------------------------------------------------------

#[test]
fn a_version_manifest_is_immutable_and_never_refetched() {
    let (w, root, clock) = (world(), scratch("versions"), clock());
    let c = client(&w, &root, &clock);
    let v2 = c.version(&id(HINGE), 2).unwrap();
    assert_eq!((v2.origin, v2.value.version), (Origin::Network, 2));
    w.server.clear_requests();
    clock.advance(10 * 365 * 86_400);
    let again = c.version(&id(HINGE), 2).unwrap();
    assert_eq!(again.origin, Origin::Cache);
    assert!(!again.offline);
    assert_eq!(again.value, v2.value);
    assert!(w.server.urls().is_empty());
    // Fetching an item stores its latest version too.
    c.item(&id(HINGE)).unwrap();
    w.server.clear_requests();
    let v3 = c.version(&id(HINGE), 3).unwrap();
    assert_eq!((v3.origin, v3.value.version), (Origin::Cache, 3));
    assert!(w.server.urls().is_empty());
    // A version that does not exist is NotFound.
    assert_eq!(c.version(&id(HINGE), 9).err(), Some(LibraryError::NotFound));
}

#[test]
fn blobs_are_fetched_once_and_checked_when_read() {
    let (w, root, clock) = (world(), scratch("blobread"), clock());
    let c = client(&w, &root, &clock);
    let first = c
        .blob(&w.hinge_model, Some(w.hinge_model_bytes.len() as u64))
        .unwrap();
    assert_eq!((first.origin, first.offline), (Origin::Network, false));
    assert_eq!(first.value, w.hinge_model_bytes);
    w.server.clear_requests();
    clock.advance(10 * 365 * 86_400);
    let second = c.blob(&w.hinge_model, None).unwrap();
    assert_eq!(
        (second.origin, second.value),
        (Origin::Cache, w.hinge_model_bytes.clone())
    );
    assert!(w.server.urls().is_empty(), "a blob never goes stale");

    // The file on disk is damaged: it is deleted and fetched again.
    let path = c.cache().blob_path(&w.hinge_model);
    fs::write(&path, b"garbage").unwrap();
    let healed = c.blob(&w.hinge_model, None).unwrap();
    assert_eq!(healed.origin, Origin::Network);
    assert_eq!(healed.value, w.hinge_model_bytes);
    assert_eq!(fs::read(&path).unwrap(), w.hinge_model_bytes);
    assert_eq!(w.server.urls().len(), 2, "the handshake and the blob");

    // Damaged and the library unreachable: an error, and the bad file is gone.
    fs::write(&path, b"garbage").unwrap();
    w.server.set_offline(true);
    assert_eq!(
        c.blob(&w.hinge_model, None).err(),
        Some(LibraryError::Offline)
    );
    assert!(!path.exists());
}

#[test]
fn a_tampered_blob_is_refused_and_not_stored() {
    let (w, root, clock) = (world(), scratch("tamper"), clock());
    let hash = BlobHash::of(b"what the manifest promised");
    w.server.add_blob_as(&hash, b"what the CDN sent");
    let c = client(&w, &root, &clock);
    assert_eq!(c.blob(&hash, None).err(), Some(LibraryError::HashMismatch));
    assert!(!c.cache().blob_path(&hash).exists());
    assert_eq!(c.cache().blob_bytes(), 0);
}

#[test]
fn files_come_through_the_cache_by_manifest_path() {
    let (w, root, clock) = (world(), scratch("files"), clock());
    let c = client(&w, &root, &clock);
    let version = c.version(&id(HINGE), 3).unwrap().value;
    let model = c.file(&version, "model.drydock").unwrap();
    assert_eq!(
        (model.origin, model.value),
        (Origin::Network, w.hinge_model_bytes.clone())
    );
    w.server.clear_requests();
    let again = c.file(&version, "model.drydock").unwrap();
    assert_eq!(again.origin, Origin::Cache);
    assert!(w.server.urls().is_empty());
    assert_eq!(
        c.file(&version, "no/such.png").err(),
        Some(LibraryError::NoSuchFile("no/such.png".into()))
    );
}

#[test]
fn the_cap_applies_to_blobs_fetched_through_the_client() {
    let (w, root, clock) = (world(), scratch("cap"), clock());
    // The model is 24 bytes and the thumbnail 15: both do not fit in 30.
    let c = client_with(&w, &root, config(30), &clock);
    let version = c.version(&id(HINGE), 3).unwrap().value;
    c.file(&version, "model.drydock").unwrap();
    clock.advance(5);
    c.blob(&w.hinge_thumb, None).unwrap();
    assert!(c.cache().blob_bytes() <= 30);
    w.server.clear_requests();
    assert_eq!(c.blob(&w.hinge_thumb, None).unwrap().origin, Origin::Cache);
    assert_eq!(
        c.file(&version, "model.drydock").unwrap().origin,
        Origin::Network,
        "the older blob was evicted"
    );
}
