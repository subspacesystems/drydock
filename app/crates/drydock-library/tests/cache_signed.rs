// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m21-library-signed-cache: the cached client with trusted keys, against the fake server.
//! See docs/specs/m21-library-signed-cache.md.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{APP, HINGE, ROOT, World, id, world};
use drydock_library::cache::{Cache, CacheConfig, CachedClient, ManualClock, Origin};
use drydock_library::{CatalogQuery, LibraryError, PublicKey};
use drydock_net::Transport;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::Value;

const SEED_A: [u8; 32] = [7; 32];
const SEED_B: [u8; 32] = [9; 32];

const MANIFEST_PATH: &str = "/v1/items/component/hardware/hinges/euro-35mm/versions/2";
const SIGNATURE_PATH: &str = "/v1/items/component/hardware/hinges/euro-35mm/versions/2/signature";

fn scratch(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "drydock-library-signed-{}-{}-{name}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A client without keys: a new run on the same folder.
fn unsigned(w: &World, root: &Path) -> CachedClient {
    let clock = Arc::new(ManualClock::new(1_000_000));
    let cache = Cache::open(root, "official", CacheConfig::default(), clock).expect("cache");
    CachedClient::new(w.server.clone(), ROOT, APP, cache)
}

fn signed(w: &World, root: &Path, keys: &[PublicKey]) -> CachedClient {
    unsigned(w, root).with_trusted_keys(keys.to_vec())
}

fn public(seed: [u8; 32]) -> PublicKey {
    PublicKey::new(SigningKey::from_bytes(&seed).verifying_key().to_bytes())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn served(w: &World, path: &str) -> Vec<u8> {
    w.server
        .get(&format!("{ROOT}{path}"), &[], 64 * 1024)
        .expect("served")
}

fn signed_key(number: u32) -> String {
    format!("signed-version:{HINGE}@{number}")
}

fn plain_key(number: u32) -> String {
    format!("version:{HINGE}@{number}")
}

fn stored(c: &CachedClient, number: u32) -> Value {
    let entry = c.cache().get_entry(&signed_key(number)).expect("entry");
    serde_json::from_slice(&entry.body).expect("JSON body")
}

fn asked(w: &World, path: &str) -> bool {
    w.server.urls().contains(&format!("{ROOT}{path}"))
}

#[test]
fn a_signed_version_is_stored_as_sent_and_works_offline() {
    let (w, root) = (world(), scratch("stored"));
    let key = w.server.sign_with(SEED_A);
    let manifest = served(&w, MANIFEST_PATH);
    let c = signed(&w, &root, &[key]);
    w.server.clear_requests();
    let first = c.version(&id(HINGE), 2).expect("signed");
    assert_eq!((first.origin, first.value.version), (Origin::Network, 2));
    assert!(asked(&w, MANIFEST_PATH) && asked(&w, SIGNATURE_PATH));

    let body = stored(&c, 2);
    assert_eq!(body["manifest"].as_str().unwrap().as_bytes(), manifest);
    assert_eq!(body["key_id"], key.key_id());
    let signature = SigningKey::from_bytes(&SEED_A).sign(&manifest).to_bytes();
    assert_eq!(body["signature"], hex(&signature));
    assert!(c.cache().get_entry(&plain_key(2)).is_none());

    w.server.set_offline(true);
    w.server.clear_requests();
    let again = signed(&w, &root, &[key]);
    let got = again.version(&id(HINGE), 2).expect("from the cache");
    assert_eq!((got.origin, got.offline), (Origin::Cache, false));
    assert_eq!(got.value, first.value);
    again.set_offline(true);
    let got = again.version(&id(HINGE), 2).expect("offline mode");
    assert_eq!((got.origin, got.offline), (Origin::Cache, true));
    assert!(w.server.urls().is_empty(), "{:?}", w.server.urls());
}

#[test]
fn the_stored_bytes_are_not_reserialized() {
    let (w, root) = (world(), scratch("bytes"));
    let mut manifest = served(&w, MANIFEST_PATH);
    manifest.pop();
    manifest.extend_from_slice(b" ,\n \"future\": \"\xc3\xa9\\n\" }\n");
    let signing = SigningKey::from_bytes(&SEED_A);
    let answer = format!(
        r#"{{"key_id":"{}","signature":"{}"}}"#,
        public(SEED_A).key_id(),
        hex(&signing.sign(&manifest).to_bytes())
    );
    w.server.set_raw(MANIFEST_PATH, &manifest);
    w.server.set_raw(SIGNATURE_PATH, answer.as_bytes());
    let c = signed(&w, &root, &[public(SEED_A)]);
    c.version(&id(HINGE), 2).expect("signed");
    assert_eq!(
        stored(&c, 2)["manifest"].as_str().unwrap().as_bytes(),
        manifest
    );
    w.server.clear_requests();
    assert_eq!(c.version(&id(HINGE), 2).unwrap().origin, Origin::Cache);
    assert!(w.server.urls().is_empty());
}

#[test]
fn unsigned_cached_manifests_are_not_trusted() {
    let (w, root) = (world(), scratch("old"));
    // An older Drydock stored versions 2 and 3, the latter from the item answer.
    let old = unsigned(&w, &root);
    old.version(&id(HINGE), 2).unwrap();
    old.item(&id(HINGE)).unwrap();
    let key = w.server.sign_with(SEED_A);

    let c = signed(&w, &root, &[key]);
    c.set_offline(true);
    assert_eq!(c.version(&id(HINGE), 2).err(), Some(LibraryError::Offline));
    assert_eq!(c.version(&id(HINGE), 3).err(), Some(LibraryError::Offline));
    c.set_offline(false);
    w.server.clear_requests();
    assert_eq!(c.version(&id(HINGE), 2).unwrap().origin, Origin::Network);
    assert!(asked(&w, SIGNATURE_PATH));
}

#[test]
fn an_item_answer_stores_no_version() {
    let (w, root) = (world(), scratch("item"));
    let key = w.server.sign_with(SEED_A);
    let c = signed(&w, &root, &[key]);
    assert_eq!(c.item(&id(HINGE)).unwrap().value.version.version, 3);
    assert!(c.cache().get_entry(&plain_key(3)).is_none());
    assert!(c.cache().get_entry(&signed_key(3)).is_none());
    assert_eq!(c.version(&id(HINGE), 3).unwrap().origin, Origin::Network);
}

#[test]
fn an_unsigned_library_is_refused_only_for_versions() {
    let (w, root) = (world(), scratch("unsigned"));
    let c = signed(&w, &root, &[public(SEED_A)]);
    assert!(c.catalog(&CatalogQuery::default()).is_ok());
    assert!(c.item(&id(HINGE)).is_ok());
    assert_eq!(
        c.version(&id(HINGE), 2).err(),
        Some(LibraryError::NotSigned)
    );
    assert!(c.cache().get_entry(&signed_key(2)).is_none());
    assert!(c.cache().get_entry(&plain_key(2)).is_none());
}

#[test]
fn an_altered_answer_is_refused_and_not_stored() {
    let (w, root) = (world(), scratch("altered"));
    let key = w.server.sign_with(SEED_A);
    let manifest = served(&w, MANIFEST_PATH);
    let mut altered = manifest.clone();
    altered.push(b' ');
    w.server.set_raw(MANIFEST_PATH, &altered);
    let c = signed(&w, &root, &[key]);
    assert_eq!(
        c.version(&id(HINGE), 2).err(),
        Some(LibraryError::BadSignature)
    );
    assert!(c.cache().get_entry(&signed_key(2)).is_none());
    w.server.set_raw(MANIFEST_PATH, &manifest);
    assert_eq!(c.version(&id(HINGE), 2).unwrap().origin, Origin::Network);
}

#[test]
fn a_stored_entry_that_fails_is_fetched_again() {
    let (w, root) = (world(), scratch("tamper"));
    let key = w.server.sign_with(SEED_A);
    let c = signed(&w, &root, &[key]);
    let good = c.version(&id(HINGE), 2).unwrap().value;
    c.version(&id(HINGE), 1).unwrap();

    let mut altered = stored(&c, 2);
    let text = format!("{} ", altered["manifest"].as_str().unwrap());
    altered["manifest"] = Value::String(text);
    let altered = serde_json::to_vec(&altered).unwrap();
    let other_version = c.cache().get_entry(&signed_key(1)).unwrap().body;
    let signature = served(&w, SIGNATURE_PATH);

    for bad in [altered, other_version, b"garbage".to_vec()] {
        c.cache().put_entry(&signed_key(2), &bad).unwrap();
        c.set_offline(true);
        assert_eq!(c.version(&id(HINGE), 2).err(), Some(LibraryError::Offline));
        c.set_offline(false);
        // A failed fetch is reported; the bad entry is no fallback.
        w.server.set_raw(SIGNATURE_PATH, &[b' '; 2000]);
        assert_eq!(c.version(&id(HINGE), 2).err(), Some(LibraryError::TooLarge));
        w.server.set_raw(SIGNATURE_PATH, &signature);
        let got = c.version(&id(HINGE), 2).expect("fetched again");
        assert_eq!(got.origin, Origin::Network);
        assert_eq!(got.value, good);
        assert_eq!(c.version(&id(HINGE), 2).unwrap().origin, Origin::Cache);
    }
}

#[test]
fn a_key_that_is_no_longer_trusted_is_not_used_from_the_cache() {
    let (w, root) = (world(), scratch("rotate"));
    let old = w.server.sign_with(SEED_A);
    signed(&w, &root, &[old]).version(&id(HINGE), 2).unwrap();

    let c = signed(&w, &root, &[public(SEED_B)]);
    assert_eq!(
        c.version(&id(HINGE), 2).err(),
        Some(LibraryError::UnknownKey(old.key_id()))
    );
    let new = w.server.sign_with(SEED_B);
    assert_eq!(c.version(&id(HINGE), 2).unwrap().origin, Origin::Network);
    assert_eq!(stored(&c, 2)["key_id"], new.key_id());
}

#[test]
fn an_empty_key_list_requires_no_signature() {
    let (w, root) = (world(), scratch("nokeys"));
    let c = signed(&w, &root, &[]);
    w.server.clear_requests();
    assert_eq!(c.version(&id(HINGE), 2).unwrap().origin, Origin::Network);
    assert!(!asked(&w, SIGNATURE_PATH));
    assert!(c.cache().get_entry(&plain_key(2)).is_some());
}
