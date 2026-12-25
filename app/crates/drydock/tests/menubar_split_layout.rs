// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The menu bar and the menu pop-up state live in their own modules, not in `chrome.rs`
//! (`docs/specs/m17-split-menubar.md`).

use std::path::Path;

const HEADER: &str = "// SPDX-License-Identifier: GPL-3.0-or-later\n\
                      // Copyright (C) 2026 Subspace Systems\n";

/// Each module and the functions it now holds.
const MODULES: [(&str, &[&str]); 2] = [
    (
        "menubar",
        &[
            "recent_labels",
            "menu_item_layout",
            "menu_item",
            "menu_check_item",
            "toolbars_submenu",
            "menu_bar",
            "menu_bar_with_toolbars",
            "menu_bar_inner",
        ],
    ),
    (
        "menu_popup",
        &[
            "menu_scroll",
            "popup_rows",
            "popup_max_height",
            "clear_submenu",
            "open_menu",
            "set_open_menu",
            "request_menu",
            "submenu_popup_position",
            "open_submenu",
            "root_close",
            "close_menus_from_root",
            "menu_switch_step",
            "top_menu",
            "submenu_button",
        ],
    ),
];

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn defines(source: &str, name: &str) -> bool {
    source.contains(&format!("fn {name}(")) || source.contains(&format!("fn {name}<"))
}

#[test]
fn each_group_has_its_module_and_chrome_rs_no_longer_holds_it() {
    let chrome = read("src/chrome.rs");
    let lib = read("src/lib.rs");
    for (module, functions) in MODULES {
        let source = read(&format!("src/{module}.rs"));
        assert!(source.starts_with(HEADER), "{module}: header");
        assert!(lib.contains(&format!("mod {module};")), "{module}");
        for name in functions {
            assert!(defines(&source, name), "{module} lacks {name}");
            assert!(!defines(&chrome, name), "chrome.rs still has {name}");
        }
    }
}

#[test]
fn chrome_rs_and_the_new_modules_are_small() {
    for (path, limit) in [
        ("src/chrome.rs", 900),
        ("src/menubar.rs", 1200),
        ("src/menu_popup.rs", 1200),
    ] {
        let lines = read(path).lines().count();
        assert!(lines < limit, "{path} has {lines} lines");
    }
}
