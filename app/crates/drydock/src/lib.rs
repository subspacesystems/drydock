// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! modeler (codename).
//!
//! Milestone 0 (`docs/specs/m0-app.md`): a window that opens a DAE file and lets you
//! orbit, pan and zoom it. The window code lives in `app`; `input` and `document`
//! hold the logic that tests exercise without a display.

pub mod app_menu;
#[cfg(target_os = "macos")]
pub mod app_menu_mac;
pub mod background_ui;
pub mod board_info;
pub mod board_tool;
pub mod chrome;
pub mod clearance_offset;
pub mod color_ui;
pub mod components_panel;
pub mod context_menu;
pub mod cursor_set;
pub mod cursors;
pub mod cutlist_ui;
pub mod cutplan_html;
pub mod cutplan_ui;
pub mod desktop_entry;
pub mod dialog;
pub mod dock;
pub mod document;
pub mod editor;
pub mod entity_info;
pub mod file_dialogs;
pub mod files;
pub mod fit_check;
pub mod floating;
pub mod follow_tool;
pub mod freeform;
pub mod geo_panel;
pub mod globe;
pub mod gpu_setup;
pub mod guide_help;
pub mod helpers;
/// Inference feedback text and colors for the viewport (`docs/specs/m2-hints.md`).
pub mod hints {
    include!("hints_with_point.rs");
}
pub mod icons;
pub mod input;
pub mod library_hint;
pub mod library_panel;
pub mod library_source;
pub mod library_thumbs;
pub mod look;
pub mod materials_panel;
pub mod menu_model;
pub mod menu_popup;
pub mod menubar;
pub mod mesh_export;
pub mod mesh_import;
pub mod model_source;
pub mod native_menu;
pub mod open_buttons;
pub mod open_files;
pub mod overlay;
pub mod panel_tool;
pub mod picker;
pub mod popup;
pub mod portal;
pub mod print_setup;
pub mod prompts;
pub mod recent;
pub mod screenshots;
pub mod shading;
pub mod shadows_panel;
pub mod shortcuts;
pub mod solid_ui;
pub mod start;
pub mod stock_ui;
pub mod sun_windows;
pub mod swatches;
pub mod tags_panel;
pub mod text_tool;
pub mod texture_fetch;
pub mod texture_handles;
pub mod texture_panel;
pub mod tool_windows;
pub mod toolbars;
pub mod units_ui;
#[cfg(unix)]
pub mod update_mac;
pub mod update_ui;
pub mod viewstate;
pub mod window_icon;
pub mod winmeta;
pub mod winpaths;

/// One-line product banner.
pub fn banner() -> String {
    format!("Drydock {}", crate::chrome::VERSION)
}

#[cfg(test)]
mod tests {
    #[test]
    fn banner_names_the_product() {
        assert!(super::banner().starts_with("Drydock "));
    }
}
