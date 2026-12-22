// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m16-pkg-docs: the docs describe the Linux packages, installing them and how Linux updates work.
//! See docs/specs/m16-pkg-docs.md.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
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
fn releasing_explains_how_the_packages_are_built_and_published() {
    assert_has(
        "docs/releasing.md",
        &[
            "## Linux packages",
            "build-deb.sh",
            "build-rpm.sh",
            "stage.sh",
            ".deb",
            ".rpm",
            "SHA256SUMS",
            "24.04",
            "Fedora",
        ],
    );
}

#[test]
fn releasing_keeps_its_earlier_sections() {
    assert_has(
        "docs/releasing.md",
        &[
            "## Making a release",
            "## Update signing key",
            "## Code signing",
        ],
    );
}

#[test]
fn install_notes_cover_each_distribution_family() {
    assert_has(
        "app/packaging/INSTALL.md",
        &[
            "## Linux",
            "apt install ./drydock_",
            "dnf install ./drydock-",
            "zypper install",
            "apt remove drydock",
            "dnf remove drydock",
            "zypper remove drydock",
            "/usr/bin/drydock",
            "/usr/share/doc/drydock",
            "SHA256SUMS",
            "sha256sum",
        ],
    );
}

#[test]
fn install_notes_keep_the_windows_instructions() {
    assert_has(
        "app/packaging/INSTALL.md",
        &["## Install", "## Check the download", "Smart App Control"],
    );
}

#[test]
fn guide_linux_page_describes_package_install_and_updates() {
    assert_has(
        "docs/guide/linux.md",
        &[
            "## Installing",
            "## Updating",
            "## Removing",
            "apt install ./drydock_",
            "dnf install ./drydock-",
            "zypper install",
            "/usr/share/doc/drydock",
            "package manager",
            "Windows",
            "Flatpak",
            "Snap",
            "AppImage",
        ],
    );
}

#[test]
fn guide_linux_page_keeps_what_the_page_test_pins() {
    // text_more.rs pins these headings and words for linux.md.
    assert_has(
        "docs/guide/linux.md",
        &[
            "# Drydock on Linux",
            "## Where the files go",
            "## Removing them",
            ".desktop",
            "XDG_DATA_HOME",
            "hicolor",
        ],
    );
}

#[test]
fn guide_no_longer_says_there_is_no_installer() {
    assert_lacks("docs/guide/linux.md", &["There is no installer"]);
    assert_lacks(
        "docs/guide/updates.md",
        &["The Linux build does not update itself"],
    );
}

#[test]
fn updates_page_says_linux_updates_come_from_the_package_manager() {
    assert_has("docs/guide/updates.md", &["package manager", "Linux"]);
}

#[test]
fn guide_index_still_lists_the_linux_page() {
    assert_has("docs/guide/SUMMARY.md", &["(linux.md)"]);
    assert_has("docs/guide/welcome.md", &["(linux.md)"]);
}
