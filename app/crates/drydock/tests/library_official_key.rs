// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The built-in key of the official library and what the Library window says when a version is
//! refused (`docs/specs/m21-library-official-key.md`).

mod library_common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::library_panel::{Fetched, LibraryPanel, LibraryTab, library_ui};
use drydock::library_source::{
    LibraryChoice, LibrarySource, OFFICIAL_LIBRARY_KEYS, choose_library, library_client,
};
use drydock::look;
use drydock_library::cache::{Cache, CacheConfig, CachedClient};
use drydock_library::fake::FakeServer;
use drydock_library::{
    Handshake, Kind, LibraryError, PublicKey, VersionSignature, check_signed_version,
};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use library_common::*;
use serde_json::json;

const SEED: [u8; 32] = [7; 32];
const OTHER_SEED: [u8; 32] = [9; 32];

/// A version of the official library and its signature, as the server sent them (2026-12-31).
const STOOL: &str = "component/furniture/home/stool";
const STOOL_MANIFEST: &str = concat!(
    r#"{"id":"component/furniture/home/stool","version":1,"kind":"component","schema":1,"#,
    r#""files":{"model.drydock":{"sha256":"#,
    r#""9829aa7f918a6376577deb60c4c8453241dd204b7404dc93df57558e131d39b5","size":21781},"#,
    r#""thumb.png":{"sha256":"#,
    r#""63ab9cce1a7e495f27f29cac6e80c365eaeb63be5d737c6e4efebfbe6ff9c085","size":16354}},"#,
    r#""attributes":{}}"#,
);
const STOOL_SIGNATURE: &str = concat!(
    r#"{"key_id":"3dfe4d1a80cbfb61","signature":""#,
    "2eb465d0d319215f4e22a845463e8289cab8b63e4663a1380cbd7016ad53e703",
    "245f0b03372839984a88a008d36217ef40a85172b35a249fcfc9150846b92304",
    r#""}"#,
);

// -- the built-in key -----------------------------------------------------------------------

#[test]
fn the_built_in_key_is_the_official_one() {
    assert_eq!(OFFICIAL_LIBRARY_KEYS.len(), 1);
    assert_eq!(OFFICIAL_LIBRARY_KEYS[0].key_id(), "3dfe4d1a80cbfb61");
}

#[test]
fn a_version_the_official_library_signed_checks_out() {
    let signature = VersionSignature::from_json(STOOL_SIGNATURE.as_bytes()).unwrap();
    let version = check_signed_version(
        &id(STOOL),
        1,
        STOOL_MANIFEST.as_bytes(),
        &signature,
        OFFICIAL_LIBRARY_KEYS,
    )
    .expect("the official signature");
    assert_eq!(version.kind, Kind::Component);
}

#[test]
fn only_the_official_library_has_keys() {
    let official = choose_library(None);
    assert_eq!(official.trusted_keys(), OFFICIAL_LIBRARY_KEYS);
    assert!(
        choose_library(Some("http://localhost:8080"))
            .trusted_keys()
            .is_empty()
    );
    // The variable always means the test library, even with the official address.
    assert!(
        choose_library(Some(&official.url))
            .trusted_keys()
            .is_empty()
    );
}

/// The client the app makes for `choice`, over a fake server at its address.
fn client_for(choice: &LibraryChoice, seed: Option<[u8; 32]>) -> CachedClient {
    let server = Arc::new(FakeServer::new(
        &choice.url,
        Handshake {
            api: 1,
            library: choice.id.clone(),
            title: "Fake".into(),
            base: None,
            min_client: "0.1.0".into(),
            notice: None,
        },
    ));
    server.add_item(
        item(RED, Kind::Material, "Red paint", &[], "Wood", 1),
        vec![version(RED, 1, Kind::Material, &[], json!({}), None)],
    );
    if let Some(seed) = seed {
        server.sign_with(seed);
    }
    let cache = Cache::open(
        &temp_dir("key").join("cache"),
        &choice.id,
        CacheConfig::default(),
        world().clock,
    )
    .expect("open cache");
    library_client(choice, server, APP, cache)
}

#[test]
fn the_official_library_must_be_signed_by_its_key() {
    let official = choose_library(None);
    let unsigned = client_for(&official, None).version(&id(RED), 1);
    assert_eq!(unsigned.unwrap_err(), LibraryError::NotSigned);
    let other = client_for(&official, Some(SEED)).version(&id(RED), 1);
    assert!(matches!(other, Err(LibraryError::UnknownKey(_))));
}

#[test]
fn the_test_library_may_be_unsigned() {
    let test = choose_library(Some("http://localhost:8080"));
    assert!(client_for(&test, None).version(&id(RED), 1).is_ok());
}

// -- what the Library window says -----------------------------------------------------------

/// A source over `w`'s server that requires a signature by one of `keys`.
fn source_with_keys(w: &World, keys: Vec<PublicKey>) -> LibrarySource {
    let root = temp_dir("signed");
    let cache = Cache::open(
        &root.join("cache"),
        LIB,
        CacheConfig::default(),
        w.clock.clone(),
    )
    .expect("open cache");
    let client = CachedClient::new(w.server.clone(), ROOT, APP, cache).with_trusted_keys(keys);
    LibrarySource::new(Arc::new(client), LIB, APP, root.join("files"))
}

fn settle(panel: &mut LibraryPanel) -> Vec<Fetched> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    loop {
        out.extend(panel.poll());
        if !panel.busy() {
            return out;
        }
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn listed(source: LibrarySource, tab: LibraryTab, title: &str) -> (LibraryPanel, usize) {
    let ctx = egui::Context::default();
    let mut panel = LibraryPanel::new(Some(Arc::new(source)));
    panel.set_tab(&ctx, tab);
    settle(&mut panel);
    panel.search(&ctx);
    settle(&mut panel);
    let index = panel
        .listing()
        .expect("a listing")
        .entries
        .iter()
        .position(|e| e.title == title)
        .unwrap_or_else(|| panic!("{title} not listed"));
    (panel, index)
}

/// What the window says after trying to get `title`; nothing may be fetched.
fn refusal(source: LibrarySource, tab: LibraryTab, title: &str) -> String {
    let (mut panel, index) = listed(source, tab, title);
    panel.fetch(&egui::Context::default(), index, false);
    assert!(settle(&mut panel).is_empty(), "{title} was fetched");
    panel.error().expect("an error").to_string()
}

const ITEMS: [(LibraryTab, &str); 3] = [
    (LibraryTab::Components, "Euro hinge 35 mm"),
    (LibraryTab::Materials, "Red paint"),
    (LibraryTab::Stock, "MDF"),
];

#[test]
fn an_unsigned_version_is_refused_with_the_reason() {
    let w = world();
    let key = w.server.sign_with(SEED);
    // A server that signs nothing.
    let unsigned = world();
    for (tab, title) in ITEMS {
        let title = entry_title(&unsigned, tab, title);
        assert_eq!(
            refusal(source_with_keys(&unsigned, vec![key]), tab, &title),
            format!("{title}: refused because the library has not signed it")
        );
    }
}

#[test]
fn an_unknown_key_is_refused_with_the_key_id_and_advice() {
    let w = world();
    let other = w.server.sign_with(OTHER_SEED);
    let trusted = world().server.sign_with(SEED);
    assert_eq!(
        refusal(
            source_with_keys(&w, vec![trusted]),
            LibraryTab::Materials,
            "Red paint"
        ),
        format!(
            "Red paint: refused because it is signed with a key this Drydock does not know ({}); \
             update Drydock and try again",
            other.key_id()
        )
    );
}

/// The signature of `RED` version 1 replaced by one that does not match.
fn spoil_red(w: &World, key: PublicKey) {
    w.server.set_raw(
        &format!("/v1/items/{RED}/versions/1/signature"),
        format!(
            r#"{{"key_id":"{}","signature":"{}"}}"#,
            key.key_id(),
            "0".repeat(128)
        )
        .as_bytes(),
    );
}

const BAD_RED: &str =
    "Red paint: refused because its signature does not match; it may have been changed";

#[test]
fn a_signature_that_does_not_match_is_refused() {
    let w = world();
    let key = w.server.sign_with(SEED);
    spoil_red(&w, key);
    let source = source_with_keys(&w, vec![key]);
    assert_eq!(refusal(source, LibraryTab::Materials, "Red paint"), BAD_RED);
}

#[test]
fn signed_items_are_fetched() {
    let w = world();
    let key = w.server.sign_with(SEED);
    for (tab, title) in ITEMS {
        let title = entry_title(&w, tab, title);
        let (mut panel, index) = listed(source_with_keys(&w, vec![key]), tab, &title);
        panel.fetch(&egui::Context::default(), index, false);
        assert_eq!(settle(&mut panel).len(), 1, "{title}: {:?}", panel.error());
    }
}

/// The listed title of the item `ITEMS` names (stock is looked up by id).
fn entry_title(w: &World, tab: LibraryTab, title: &str) -> String {
    match tab {
        LibraryTab::Stock => w.entry(Kind::Stock, MDF).title,
        _ => title.to_owned(),
    }
}

fn select(panel: &mut LibraryPanel, index: usize) {
    let ctx = egui::Context::default();
    panel.select(&ctx, Some(index));
    let deadline = Instant::now() + Duration::from_secs(10);
    while panel.details().is_none() {
        panel.poll();
        assert!(Instant::now() < deadline, "no details");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn details_of_a_refused_version_keep_the_description_and_say_why() {
    let w = world();
    let (mut panel, index) = listed(
        source_with_keys(&w, vec![world().server.sign_with(SEED)]),
        LibraryTab::Materials,
        "Red paint",
    );
    select(&mut panel, index);
    let details = panel.details().unwrap();
    assert_eq!(
        details.refused.as_deref(),
        Some("Red paint: refused because the library has not signed it")
    );
    assert!(details.rows.is_empty());
    let signed = world();
    let key = signed.server.sign_with(SEED);
    let (mut good, index) = listed(
        source_with_keys(&signed, vec![key]),
        LibraryTab::Materials,
        "Red paint",
    );
    select(&mut good, index);
    let good = good.details().unwrap();
    assert_eq!(good.refused, None);
    assert!(!good.rows.is_empty());
    assert_eq!(details.description, good.description);
}

#[test]
fn the_window_shows_why_the_selected_item_is_refused() {
    let w = world();
    let key = w.server.sign_with(SEED);
    spoil_red(&w, key);
    let (mut panel, index) = listed(
        source_with_keys(&w, vec![key]),
        LibraryTab::Materials,
        "Red paint",
    );
    select(&mut panel, index);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 700.0))
        .build_ui_state(
            |ui, panel: &mut LibraryPanel| {
                panel.poll();
                library_ui(ui, panel);
            },
            panel,
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run_ok();
    h.get_by_label(BAD_RED);
}
