// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-test-server: which library the app uses, from `DRYDOCK_LIBRARY_URL`.

use drydock::library_source::{
    LibraryChoice, OFFICIAL_LIBRARY_ID, OFFICIAL_LIBRARY_URL, TEST_LIBRARY_ID, choose_library,
};

fn official() -> LibraryChoice {
    LibraryChoice {
        id: OFFICIAL_LIBRARY_ID.to_owned(),
        url: OFFICIAL_LIBRARY_URL.to_owned(),
        loopback_http: false,
    }
}

fn local(url: &str) -> LibraryChoice {
    LibraryChoice {
        id: TEST_LIBRARY_ID.to_owned(),
        url: url.to_owned(),
        loopback_http: true,
    }
}

#[test]
fn unset_means_the_official_library() {
    assert_eq!(choose_library(None), official());
}

#[test]
fn empty_or_blank_means_the_official_library() {
    for value in ["", " ", "   \t", "/", " // "] {
        assert_eq!(choose_library(Some(value)), official(), "{value:?}");
    }
}

#[test]
fn a_url_selects_the_test_library() {
    assert_eq!(
        choose_library(Some("http://127.0.0.1:4000")),
        local("http://127.0.0.1:4000")
    );
    assert_eq!(
        choose_library(Some("https://lib.example.test")),
        local("https://lib.example.test")
    );
}

#[test]
fn spaces_and_trailing_slashes_are_dropped() {
    assert_eq!(
        choose_library(Some("  http://127.0.0.1:4000/ ")),
        local("http://127.0.0.1:4000")
    );
    assert_eq!(
        choose_library(Some("http://127.0.0.1:4000//")),
        local("http://127.0.0.1:4000")
    );
}

#[test]
fn a_path_inside_the_url_is_kept() {
    assert_eq!(
        choose_library(Some("http://127.0.0.1:4000/lib/")),
        local("http://127.0.0.1:4000/lib")
    );
}

#[test]
fn the_test_library_never_shares_the_official_cache_id() {
    assert_ne!(TEST_LIBRARY_ID, OFFICIAL_LIBRARY_ID);
    assert_ne!(
        choose_library(Some("http://127.0.0.1:1")).id,
        choose_library(None).id
    );
    // A safe folder name for `Cache::open`.
    assert!(
        TEST_LIBRARY_ID
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
}

#[test]
fn the_official_choice_never_allows_plain_http() {
    assert!(!choose_library(None).loopback_http);
    assert!(OFFICIAL_LIBRARY_URL.starts_with("https://"));
}
