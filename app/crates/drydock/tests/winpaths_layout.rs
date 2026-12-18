// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Layout check for `m15-winpaths-tidy`: the paths code lives in `winpaths.rs` itself.

use std::path::PathBuf;

fn src(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(name)
}

#[test]
fn impl_file_is_gone() {
    assert!(
        !src("winpaths_impl.rs").exists(),
        "winpaths_impl.rs must be deleted"
    );
}

#[test]
fn lib_has_no_path_attribute_for_winpaths() {
    let lib = std::fs::read_to_string(src("lib.rs")).unwrap();
    assert!(
        !lib.contains("winpaths_impl"),
        "lib.rs still names winpaths_impl.rs"
    );
    assert!(
        !lib.contains("#[path"),
        "lib.rs still has a #[path] attribute"
    );
    assert!(lib.contains("pub mod winpaths;"));
}

#[test]
fn winpaths_holds_the_code_and_both_specs() {
    let text = std::fs::read_to_string(src("winpaths.rs")).unwrap();
    assert!(text.contains("pub fn config_dir_on"));
    assert!(text.contains("docs/specs/m8-win-exe.md"));
    assert!(text.contains("docs/specs/m15-mac-paths.md"));
}
