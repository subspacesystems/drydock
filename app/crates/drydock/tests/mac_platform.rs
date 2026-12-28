// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m15-mac-compile: the macOS branches of the platform code, checked on Linux. The code itself
//! is compiled for macOS by `cargo clippy --target aarch64-apple-darwin` (the spec's
//! acceptance) and by the macOS job; these tests pin the behavior that does not need a Mac.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;

use drydock::look::Os;
use drydock::picker::{Backend, choose_backend, system_picker_available_on};

#[test]
fn mac_uses_the_native_picker_without_probing() {
    let probed = Cell::new(false);
    let available = system_picker_available_on(Os::Mac, || {
        probed.set(true);
        false
    });
    assert!(available, "rfd opens the native panels on macOS");
    assert!(!probed.get(), "no gdbus probe on a Mac");
}

#[test]
fn windows_uses_the_native_picker_without_probing() {
    let probed = Cell::new(false);
    assert!(system_picker_available_on(Os::Windows, || {
        probed.set(true);
        false
    }));
    assert!(!probed.get());
}

#[test]
fn linux_follows_the_probe_once() {
    let calls = Cell::new(0);
    assert!(system_picker_available_on(Os::Linux, || {
        calls.set(calls.get() + 1);
        true
    }));
    assert_eq!(calls.get(), 1);
    assert!(!system_picker_available_on(Os::Linux, || false));
}

#[test]
fn the_mac_backend_is_the_system_picker_unless_overridden() {
    let available = system_picker_available_on(Os::Mac, || false);
    assert!(matches!(choose_backend(None, available), Backend::System));
    assert!(matches!(
        choose_backend(Some("builtin"), available),
        Backend::Builtin
    ));
}

fn read(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The lines of the section that starts with `header`, up to the next `[` header.
fn section(text: &str, header: &str) -> Vec<String> {
    let mut lines = text.lines().map(str::trim);
    assert!(
        lines.any(|line| line == header),
        "Cargo.toml has no {header} section"
    );
    lines
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn cargo_toml_has_a_macos_winit_entry_without_default_features() {
    let toml = read("Cargo.toml");
    let lines = section(&toml, "[target.'cfg(target_os = \"macos\")'.dependencies]");
    let winit = lines
        .iter()
        .find(|line| line.starts_with("winit"))
        .expect("the macOS section names winit");
    assert!(winit.contains("version = \"0.30\""), "{winit}");
    assert!(winit.contains("default-features = false"), "{winit}");
    assert!(
        !winit.contains("wayland") && !winit.contains("x11"),
        "no Linux features on macOS: {winit}"
    );
}

#[test]
fn the_other_winit_entries_are_unchanged() {
    let toml = read("Cargo.toml");
    let linux = section(&toml, "[target.'cfg(target_os = \"linux\")'.dependencies]");
    assert!(linux.iter().any(|l| l.contains("wayland-csd-adwaita")));
    let windows = section(&toml, "[target.'cfg(windows)'.dependencies]");
    assert!(windows.iter().any(|l| l.starts_with("winit")));
}

#[test]
fn patches_md_says_what_the_transient_parent_does_on_macos() {
    let patches = read("../../vendor/winit/PATCHES.md");
    let lower = patches.to_lowercase();
    let at = lower
        .find("macos")
        .expect("PATCHES.md has a macOS note for the transient parent");
    assert!(
        lower.contains("with_transient_parent"),
        "PATCHES.md names with_transient_parent"
    );
    let note = &lower[at.saturating_sub(300)..(at + 300).min(lower.len())];
    assert!(
        note.contains("ignored") || note.contains("ignores"),
        "the macOS note says the parent is ignored there: {note}"
    );
}

#[test]
fn updating_is_offered_on_windows_and_the_mac_only() {
    let source = read("src/update_ui.rs");
    let start = source.find("pub fn supported()").expect("supported()");
    let body = &source[start..start + source[start..].find("\n}").unwrap()];
    assert!(body.contains("cfg!(windows)"));
    assert!(body.contains("cfg!(target_os = \"macos\")"));
    assert!(body.contains("FORCED_SUPPORTED"));
    assert!(!body.contains("linux"));
}
