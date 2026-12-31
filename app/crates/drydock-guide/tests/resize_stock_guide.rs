// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The guide and README say how the Scale tool resizes a board or panel
//! (`docs/specs/m21-stock-scale-tool.md`,
//! `docs/specs/m21-stock-scale-many.md`, `docs/specs/m21-stock-scale-box.md`).

use std::path::PathBuf;

fn text(path: &str) -> String {
    let full = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The text from the heading `heading` to the next one, on one line in lower case.
fn section(path: &str, heading: &str) -> String {
    let text = text(path);
    let start = text
        .find(&format!("{heading}\n"))
        .unwrap_or_else(|| panic!("{path} has no {heading:?}"));
    let body = &text[start + heading.len()..];
    let end = body.find("\n## ").unwrap_or(body.len());
    body[..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn must_say(what: &str, text: &str, words: &[&str]) {
    for word in words {
        assert!(text.contains(word), "{what} never says {word:?}");
    }
}

#[test]
fn the_scale_section_explains_boards_and_panels() {
    must_say(
        "modify.md, Scale",
        &section("docs/guide/modify.md", "## Scale"),
        &[
            "board", "panel", "length", "width", "shorter", "`1.5`", "`enter`", "`ctrl`",
            "stock.md",
        ],
    );
}

#[test]
fn the_stock_page_explains_resizing_with_scale() {
    must_say(
        "stock.md, Resizing with the Scale tool",
        &section("docs/guide/stock.md", "## Resizing with the Scale tool"),
        &[
            "handle",
            "length",
            "width",
            "entity info",
            "cut list",
            "snaps",
            "longer",
            "shorter",
            "`1.5`",
            "`enter`",
            "`ctrl`",
            "total",
            "sheet",
        ],
    );
}

#[test]
fn the_readme_mentions_it() {
    let readme = text("README.md")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    must_say(
        "README.md",
        &readme,
        &["resized by dragging their ends with the scale tool"],
    );
}

#[test]
fn both_pages_explain_several_parts() {
    must_say(
        "modify.md, Scale",
        &section("docs/guide/modify.md", "## Scale"),
        &["several", "line up"],
    );
    must_say(
        "stock.md, Resizing with the Scale tool",
        &section("docs/guide/stock.md", "## Resizing with the Scale tool"),
        &["several", "line up", "same amount", "box"],
    );
}

#[test]
fn the_readme_mentions_several_parts() {
    let readme = text("README.md")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    must_say("README.md", &readme, &["ends that line up"]);
}

#[test]
fn the_stock_page_explains_the_box() {
    must_say(
        "stock.md, Resizing with the Scale tool",
        &section("docs/guide/stock.md", "## Resizing with the Scale tool"),
        &[
            "box",
            "angle",
            "thickness",
            "stretch",
            "group",
            "lines you drew",
        ],
    );
}
