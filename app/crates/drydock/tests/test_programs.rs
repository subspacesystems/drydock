// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The app's integration tests are one program (`tests/it.rs`), except the real-window tests
//! and the few files that need a program to themselves. This checks which those are; that no
//! file is forgotten is checked by the kernel's `test_targets.rs`, for every crate.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Files that are programs of their own although they open no window.
const OWN_PROGRAM: [&str; 11] = [
    // Includes `examples/speed/cases.rs`, which needs `crate::models`.
    "face_speed_bench",
    // Listed in `packaging/macos/gpu-tests.txt`, so a runner without a GPU can leave it out.
    "mac_screenshots",
    // Listed in `gpu-tests.txt` too.
    "print_setup_render",
    // Includes `examples/speed/cases.rs` too.
    "speed_bench",
    // Asserts a process-wide flag that other tests set.
    "update_ui_hidden",
    // The three below came in with merges after this task's spec commit froze `tests/it.rs`, so
    // they cannot be modules of it; each runs as a program of its own.
    "mac_notarize",
    "mac_script_open",
    "mac_sign",
    // These three below came in with merges after this task's spec commit froze `tests/it.rs`, so
    // they cannot be modules of it; each runs as a program of its own.
    "menu_model",
    "native_menu",
    "native_menu_ampersand",
];

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The real-window tests, from the window group of nextest's config. `nextest_config.rs`
/// checks that this is every file that opens a window.
fn window_tests() -> BTreeSet<String> {
    let found: BTreeSet<String> = read("../../.config/nextest.toml")
        .split("binary_id(drydock::")
        .skip(1)
        .map(|rest| rest.split(')').next().unwrap().to_string())
        .collect();
    assert!(found.len() >= 20, "{found:?}");
    found
}

#[test]
fn the_app_tests_are_one_program_but_for_window_and_own_process_tests() {
    let manifest: toml::Table = read("Cargo.toml").parse().expect("Cargo.toml");
    assert_eq!(
        manifest["package"]
            .get("autotests")
            .and_then(toml::Value::as_bool),
        Some(false),
        "set `autotests = false` in [package]"
    );
    let mut declared = BTreeSet::new();
    for target in manifest["test"].as_array().expect("[[test]] targets") {
        let name = target["name"].as_str().expect("a name").to_string();
        // A window test keeps its id, `drydock::<file>`, only under its file's name.
        if let Some(path) = target.get("path").and_then(toml::Value::as_str) {
            assert_eq!(path, format!("tests/{name}.rs"));
        }
        assert!(declared.insert(name.clone()), "{name} is declared twice");
    }
    let mut expected = window_tests();
    expected.extend(OWN_PROGRAM.map(String::from));
    expected.insert("it".to_string());
    assert_eq!(declared, expected);

    let it = read("tests/it.rs");
    for name in &expected {
        assert!(
            !it.contains(&format!("#[path = \"{name}.rs\"]")),
            "{name} is its own program: take it out of tests/it.rs"
        );
    }
}
