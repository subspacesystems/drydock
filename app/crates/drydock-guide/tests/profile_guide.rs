// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The guide and README say that trim stock draws with its cross-section
//! (`docs/specs/m19-profile-library.md`).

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
fn the_stock_page_explains_profiles() {
    must_contain(
        "docs/guide/stock.md",
        &["trim", "profile", "cross-section", "miter", "library"],
    );
}

#[test]
fn the_library_page_mentions_trim_profiles() {
    must_contain("docs/guide/library.md", &["trim", "profile"]);
}

#[test]
fn the_readme_mentions_trim() {
    must_contain("README.md", &["trim", "cross-section"]);
}
