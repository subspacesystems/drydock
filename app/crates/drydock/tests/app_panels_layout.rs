// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The toolbar, panel and status bar code is out of `app.rs`
//! (`docs/specs/m17-split-app-panels.md`).

use std::path::Path;

/// What `app.rs` no longer contains.
const MOVED: [&str; 12] = [
    "fn status_bar",
    "fn draw_toolbars",
    "fn edge_toolbar_rects",
    "fn save_toolbars",
    "fn save_panels",
    "fn reveal_panel",
    "fn draw_panels",
    "fn panel_body",
    "fn apply_info_action",
    "fn apply_shadow_event",
    "enum PanelAction",
    "const ERROR_COLOR",
];

fn source(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{file}: {error}"))
}

#[test]
fn app_rs_leaves_panels_and_status_bar_to_their_modules() {
    let app = source("src/app.rs");
    let left: Vec<&str> = MOVED
        .into_iter()
        .filter(|text| app.contains(text))
        .collect();
    assert!(left.is_empty(), "app.rs still has {left:?}");
    assert!(app.contains("mod panels;"), "app.rs has no panels module");
    assert!(
        app.contains("mod status_bar;"),
        "app.rs has no status_bar module"
    );
}

#[test]
fn the_modules_call_the_library_and_the_files_are_smaller() {
    let header = "// SPDX-License-Identifier: GPL-3.0-or-later\n\
                  // Copyright (C) 2026 Subspace Systems\n";
    let panels = source("src/app/panels.rs").replace('\r', "");
    let status = source("src/app/status_bar.rs").replace('\r', "");
    for (file, text, needed) in [
        (
            "panels.rs",
            &panels,
            &[
                "fn draw_panels",
                "fn draw_toolbars",
                "sync_stack_rows(",
                "float_changed(",
                "drop_tint_rect(",
                "drop_middles(",
                "edge_rects(",
            ][..],
        ),
        (
            "status_bar.rs",
            &status,
            &[
                "fn status_bar",
                "measurement_label(",
                "texture_warnings_label(",
            ][..],
        ),
    ] {
        assert!(text.starts_with(header), "{file}: header");
        for part in needed {
            assert!(text.contains(part), "{file} lacks {part}");
        }
    }
    for (file, limit) in [
        ("src/app.rs", 2550),
        ("src/app/panels.rs", 2500),
        ("src/app/status_bar.rs", 2500),
    ] {
        let lines = source(file).lines().count();
        assert!(lines <= limit, "{file}: {lines} lines, limit {limit}");
    }
}
