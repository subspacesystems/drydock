// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The viewport and overlay painting is out of `app.rs`
//! (`docs/specs/m17-split-app-overlays.md`).

use std::path::Path;

/// What `app.rs` no longer contains and `app/overlays.rs` does.
const MOVED: [&str; 10] = [
    "fn paint_viewport",
    "fn open_transform",
    "fn paint_overlays",
    "fn overlay_style",
    "fn protractor_radius",
    "fn paint_primitives",
    "fn preview_color",
    "const ACCENT_COLOR",
    "const PREVIEW_COLOR",
    "const PROTRACTOR_PX",
];

fn source(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{file}: {error}"))
}

#[test]
fn app_rs_leaves_painting_to_its_module() {
    let app = source("src/app.rs");
    let left: Vec<&str> = MOVED
        .into_iter()
        .filter(|text| app.contains(text))
        .collect();
    assert!(left.is_empty(), "app.rs still has {left:?}");
    assert!(
        app.contains("mod overlays;"),
        "app.rs has no overlays module"
    );
}

#[test]
fn the_overlays_module_has_the_painting_and_the_files_are_smaller() {
    let header = "// SPDX-License-Identifier: GPL-3.0-or-later\n\
                  // Copyright (C) 2026 Subspace Systems\n";
    let overlays = source("src/app/overlays.rs").replace('\r', "");
    assert!(overlays.starts_with(header), "overlays.rs: header");
    let missing: Vec<&str> = MOVED
        .into_iter()
        .filter(|text| !overlays.contains(text))
        .collect();
    assert!(missing.is_empty(), "overlays.rs lacks {missing:?}");
    for (file, limit) in [("src/app.rs", 2200), ("src/app/overlays.rs", 2500)] {
        let lines = source(file).lines().count();
        assert!(lines <= limit, "{file}: {lines} lines, limit {limit}");
    }
}
