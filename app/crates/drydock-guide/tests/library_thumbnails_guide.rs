// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Library guide page says what the thumbnails are (`docs/specs/m14-library-thumbnails.md`).

use std::path::PathBuf;

#[test]
fn the_library_page_explains_thumbnails() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs/guide/library.md");
    let text = std::fs::read_to_string(&path).expect("docs/guide/library.md");
    let lower = text.to_lowercase();
    assert!(lower.contains("thumbnail"), "the page never says thumbnail");
    // The explanation sits under Searching, before the next heading.
    let searching = text
        .split("## Searching")
        .nth(1)
        .expect("a Searching heading");
    let section = searching.split("\n## ").next().unwrap().to_lowercase();
    assert!(
        section.contains("thumbnail"),
        "not in the Searching section"
    );
    assert!(
        section.contains("grey") || section.contains("gray"),
        "no word on the placeholder"
    );
}
