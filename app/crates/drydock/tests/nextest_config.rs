// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `app/.config/nextest.toml` (`docs/specs/m17-test-nextest.md`). cargo-nextest runs each test in
//! its own process, many at once, so the tests that open a real window on the one X display have to
//! be kept apart by the configuration. These tests run under plain `cargo test` and fail when a
//! window test file is missing from the serial group.
//!
//! `docs/specs/m17-test-corpus-split.md`: slow tests are reported, never killed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The variable every real-window test checks before it runs.
const GATE: &str = "DRYDOCK_GUI_TESTS";

/// Test files that name the variable without opening a window.
const NOT_WINDOW_TESTS: [&str; 2] = ["drydock::coverage_script", "drydock::nextest_config"];

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config_text() -> String {
    let path = app().join(".config/nextest.toml");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn config() -> toml::Table {
    config_text()
        .parse()
        .unwrap_or_else(|e| panic!("nextest.toml is not TOML: {e}"))
}

/// The `[[profile.default.overrides]]` entry that puts tests in the `window` group.
fn window_override() -> toml::Table {
    let config = config();
    let found: Vec<&toml::Table> = config["profile"]["default"]["overrides"]
        .as_array()
        .expect("[[profile.default.overrides]]")
        .iter()
        .filter_map(toml::Value::as_table)
        .filter(|o| o.get("test-group").and_then(toml::Value::as_str) == Some("window"))
        .collect();
    assert_eq!(found.len(), 1, "one override for the window group");
    found[0].clone()
}

/// The binary ids in the window override's filter, which is `binary_id(a) | binary_id(b) | ...`
/// and nothing else, so that this test can tell what it matches.
fn grouped() -> BTreeSet<String> {
    let entry = window_override();
    let filter = entry["filter"].as_str().expect("filter is a string");
    filter
        .split('|')
        .map(|term| {
            let term = term.trim();
            term.strip_prefix("binary_id(")
                .and_then(|t| t.strip_suffix(')'))
                .unwrap_or_else(|| panic!("not a binary_id(package::file) term: {term:?}"))
                .to_owned()
        })
        .collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `package::file` for every test binary whose source names the gate variable. A helper module
/// under `tests/` that names it fails here: it would hide which binaries open windows.
fn window_test_binaries() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for entry in fs::read_dir(app().join("crates")).expect("app/crates") {
        let krate = entry.expect("directory entry").path();
        let tests = krate.join("tests");
        let package = krate.file_name().unwrap().to_string_lossy().into_owned();
        let mut files = Vec::new();
        rust_files(&tests, &mut files);
        for file in files {
            if !fs::read_to_string(&file)
                .expect("test source")
                .contains(GATE)
            {
                continue;
            }
            assert_eq!(
                file.parent(),
                Some(tests.as_path()),
                "{}: check {GATE} in the test file itself, not in a shared module",
                file.display()
            );
            let stem = file.file_stem().unwrap().to_string_lossy();
            found.insert(format!("{package}::{stem}"));
        }
    }
    for other in NOT_WINDOW_TESTS {
        found.remove(other);
    }
    found
}

#[test]
fn the_scan_finds_the_window_tests() {
    let found = window_test_binaries();
    for known in [
        "drydock::dialog_window",
        "drydock::menu_popups",
        "drydock::modal_window_x11",
        "drydock::unsaved_save_x11",
    ] {
        assert!(found.contains(known), "{known} not found in {found:?}");
    }
}

#[test]
fn the_window_group_runs_one_test_at_a_time() {
    assert_eq!(
        config()["test-groups"]["window"]["max-threads"].as_integer(),
        Some(1)
    );
}

#[test]
fn window_tests_run_with_nothing_beside_them() {
    // They wait fixed times for the window system, which a loaded machine misses.
    assert_eq!(
        window_override()
            .get("threads-required")
            .and_then(toml::Value::as_str),
        Some("num-test-threads")
    );
}

#[test]
fn every_window_test_file_is_in_the_window_group() {
    let grouped = grouped();
    let missing: Vec<String> = window_test_binaries()
        .difference(&grouped)
        .cloned()
        .collect();
    assert!(
        missing.is_empty(),
        "add to the window group's filter in app/.config/nextest.toml: {missing:?}"
    );
}

#[test]
fn the_window_group_lists_only_window_tests() {
    let found = window_test_binaries();
    let stale: Vec<String> = grouped().difference(&found).cloned().collect();
    assert!(stale.is_empty(), "not window test files: {stale:?}");
}

#[test]
fn the_config_says_how_to_run_doctests() {
    assert!(
        config_text()
            .lines()
            .any(|l| l.starts_with('#') && l.contains("cargo test --doc")),
        "nextest skips doctests: say so in a comment"
    );
}

fn default_profile() -> toml::Table {
    config()["profile"]["default"]
        .as_table()
        .expect("[profile.default]")
        .clone()
}

/// Whether any table in `value` has the key.
fn has_key(value: &toml::Value, key: &str) -> bool {
    match value {
        toml::Value::Table(t) => t.iter().any(|(k, v)| k == key || has_key(v, key)),
        toml::Value::Array(a) => a.iter().any(|v| has_key(v, key)),
        _ => false,
    }
}

#[test]
fn a_test_running_past_30_seconds_is_reported_as_slow() {
    let profile = default_profile();
    let period = profile
        .get("slow-timeout")
        .and_then(|t| t.get("period"))
        .and_then(toml::Value::as_str);
    assert_eq!(
        period,
        Some("30s"),
        "[profile.default] slow-timeout = {{ period = \"30s\" }}"
    );
}

#[test]
fn slow_tests_are_listed_at_the_end_of_the_run() {
    assert_eq!(
        default_profile()
            .get("final-status-level")
            .and_then(toml::Value::as_str),
        Some("slow")
    );
}

#[test]
fn no_test_is_killed_for_being_slow() {
    assert!(!has_key(&toml::Value::Table(config()), "terminate-after"));
}
