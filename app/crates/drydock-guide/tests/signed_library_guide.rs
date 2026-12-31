// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The guide and README say that the official library's items are signed
//! (`docs/specs/m21-library-official-key.md`).

use std::path::PathBuf;

fn page(path: &str) -> String {
    let full = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(path);
    let text = std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn must_contain(path: &str, words: &[&str]) {
    let text = page(path);
    for word in words {
        assert!(text.contains(word), "{path} never says {word:?}");
    }
}

#[test]
fn the_library_page_explains_signatures() {
    must_contain(
        "docs/guide/library.md",
        &[
            "## signed items",
            "sign",
            "refused",
            "earlier version of drydock",
            "once while online",
        ],
    );
}

#[test]
fn the_readme_says_library_items_are_signed() {
    must_contain("README.md", &["signature"]);
}
