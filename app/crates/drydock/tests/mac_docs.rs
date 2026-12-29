// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What the docs must say about the Mac release (`docs/specs/m18-mac-docs.md`).

use std::path::Path;

/// A file of the repository with every run of white space turned into one space, so that a
/// statement may wrap over lines.
fn read(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{rel}: {e}"));
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn assert_has(rel: &str, needles: &[&str]) {
    let text = read(rel);
    for n in needles {
        assert!(text.contains(n), "{rel} should contain {n:?}");
    }
}

fn assert_lacks(rel: &str, needles: &[&str]) {
    let text = read(rel);
    for n in needles {
        assert!(!text.contains(n), "{rel} should not contain {n:?}");
    }
}

#[test]
fn guide_mac_page_covers_installing_and_removing() {
    assert_has(
        "docs/guide/mac.md",
        &[
            ".dmg",
            "universal",
            "Applications",
            "macOS 11",
            "~/Library/Application Support/Drydock",
            "~/Library/Caches/Drydock",
            "Trash",
        ],
    );
}

#[test]
fn guide_mac_page_covers_opening_files() {
    assert_has(
        "docs/guide/mac.md",
        &[
            ".drydock",
            "double-click",
            "Open With",
            "Dock",
            "only the first",
            "unsaved changes",
        ],
    );
}

#[test]
fn guide_mac_page_covers_updates() {
    assert_has(
        "docs/guide/mac.md",
        &[
            "Check for Updates",
            "Drag it to the Applications folder and open it from there",
            "You don't have permission to change",
            "(updates.md)",
        ],
    );
}

#[test]
fn guide_updates_page_is_no_longer_windows_only() {
    assert_has(
        "docs/guide/updates.md",
        &[
            "On Windows and macOS",
            "(mac.md)",
            "Drag it to the Applications folder and open it from there",
            "You don't have permission to change",
        ],
    );
    assert_lacks("docs/guide/updates.md", &["Windows-only"]);
    assert_lacks("docs/guide/linux.md", &["Windows-only"]);
}

#[test]
fn install_notes_cover_the_mac() {
    assert_has(
        "app/packaging/INSTALL.md",
        &[
            "## macOS",
            "macos-universal.dmg",
            "Applications",
            "shasum -a 256",
            "~/Library/Application Support/Drydock",
            "Check for Updates",
        ],
    );
    assert_lacks(
        "app/packaging/INSTALL.md",
        &[
            "Windows-only",
            "The other sections in this file describe the Windows installer",
        ],
    );
}

#[test]
fn readme_covers_the_mac() {
    assert_has(
        "README.md",
        &[
            "Windows, macOS and Linux",
            "on Windows and macOS",
            "macOS 11",
            "shasum -a 256",
            "double-click",
        ],
    );
}

#[test]
fn releasing_describes_the_mac_update() {
    assert_has(
        "docs/releasing.md",
        &[
            "releases/latest/download/manifest-mac",
            "manifest-mac.sig",
            "DRYDOCK_UPDATE_URL",
            "The Windows and mac jobs wait for approval",
        ],
    );
}
