// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! File handling lives in the library's `files` module, and `app.rs` uses it
//! (`docs/specs/m17-split-app-files.md`).

use std::path::Path;

/// What `app.rs` no longer contains: each now happens in `files.rs`.
const MOVED: [&str; 17] = [
    "struct Loading",
    "struct UnitsPrompt",
    "enum UnitsPurpose",
    "fn file_name(",
    "Document::open",
    "Document::save",
    "document.save_as(",
    "mesh_export::export(",
    "import_component_from",
    "import_meshes_from",
    "std::fs::write(",
    "recent.add(",
    "recent.remove(",
    "native_path(",
    "default_export_name(",
    "PickRequest::save(",
    "current_dir(",
];

#[test]
fn app_rs_leaves_file_handling_to_the_library() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs");
    let app = std::fs::read_to_string(path).unwrap();
    let left: Vec<&str> = MOVED
        .into_iter()
        .filter(|text| app.contains(text))
        .collect();
    assert!(left.is_empty(), "app.rs still has {left:?}");
    assert!(app.contains("drydock::files"), "app.rs does not use files");
}
