// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The window and dialog code is out of `app.rs` (`docs/specs/m17-split-app-windows.md`).

use std::path::Path;

/// What `app.rs` no longer contains: it is in `app/windows.rs` or `tool_windows.rs`.
const MOVED: [&str; 34] = [
    "fn print_setup_window",
    "fn save_print_settings",
    "fn current_print_report",
    "fn run_print_fit",
    "fn cut_list_scope",
    "fn cut_list_table",
    "fn cut_list_window",
    "fn open_csv_save_dialog",
    "fn write_cut_list_csv",
    "fn stock_window",
    "fn library_window",
    "fn open_library",
    "fn library_sources",
    "fn library_transport",
    "fn make_library_source",
    "fn board_options_window",
    "fn panel_options_window",
    "fn update_ui_for_new",
    "fn update_transport",
    "fn backend_label",
    "fn device_type_label",
    "chrome::about_window",
    "toolbars::customize_window",
    "dialog::confirm_dialog",
    "freeform::freeform_dialog",
    "chrome::model_info_window_with",
    "chrome::name_prompt(",
    "prompts::units_prompt",
    "prompts::text_prompt",
    "prompts::export_prompt",
    "prompts::unsaved_prompt",
    "dialog.show(&ctx)",
    "updates.show(",
    "print_report:",
];

fn source(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{file}: {error}"))
}

#[test]
fn app_rs_leaves_the_windows_to_their_modules() {
    let app = source("src/app.rs");
    let left: Vec<&str> = MOVED
        .into_iter()
        .filter(|text| app.contains(text))
        .collect();
    assert!(left.is_empty(), "app.rs still has {left:?}");
    assert!(app.contains("mod windows;"), "app.rs has no windows module");
}

#[test]
fn the_new_modules_are_used_and_the_files_are_smaller() {
    let windows = source("src/app/windows.rs");
    assert!(windows.starts_with("// SPDX-License-Identifier: GPL-3.0-or-later"));
    assert!(windows.contains("tool_windows"));
    for (file, limit) in [
        ("src/app.rs", 3450),
        ("src/app/windows.rs", 2500),
        ("src/tool_windows.rs", 2500),
    ] {
        let lines = source(file).lines().count();
        assert!(lines <= limit, "{file}: {lines} lines, limit {limit}");
    }
}
