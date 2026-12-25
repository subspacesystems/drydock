// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Clipboard, import, library, stock and Board/Panel code lives in its own modules under
//! `editor/` (`docs/specs/m17-split-editor-import.md`).

use std::path::Path;

const HEADER: &str = "// SPDX-License-Identifier: GPL-3.0-or-later\n\
                      // Copyright (C) 2026 Subspace Systems\n";

/// Each module and the functions it now holds.
const MODULES: [(&str, &[&str]); 5] = [
    (
        "clipboard_ops",
        &[
            "clipboard",
            "copy",
            "cut",
            "paste",
            "pasting",
            "paste_anchor",
            "paste_offset",
            "paste_preview",
            "click_paste",
        ],
    ),
    (
        "import_ops",
        &[
            "import_component",
            "import_component_sourced",
            "import_groups",
        ],
    ),
    (
        "library_ops",
        &[
            "existing_library_material",
            "add_library_material",
            "apply_library_material",
            "add_library_stock_with_material",
            "add_library_stock",
        ],
    ),
    (
        "stock_ops",
        &[
            "add_stock_item",
            "set_stock_item",
            "remove_stock_item",
            "set_made_from",
            "set_board_params",
        ],
    ),
    (
        "board_draw",
        &[
            "board_stock",
            "set_board_stock",
            "board_orientation",
            "set_board_orientation",
            "board_start",
            "board_hint",
            "panel_stock",
            "set_panel_stock",
            "panel_start",
            "panel_hint",
            "add_board_between",
            "click_panel",
            "add_panel_between",
            "click_board",
            "enter_board",
            "enter_panel",
        ],
    ),
];

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn defines(source: &str, name: &str) -> bool {
    source.contains(&format!("fn {name}("))
}

#[test]
fn each_group_has_its_module_and_editor_rs_no_longer_holds_it() {
    let editor = read("src/editor.rs");
    for (module, functions) in MODULES {
        let source = read(&format!("src/editor/{module}.rs"));
        assert!(source.starts_with(HEADER), "{module}: header");
        assert!(editor.contains(&format!("mod {module};")), "{module}");
        for name in functions {
            assert!(defines(&source, name), "{module} lacks {name}");
            assert!(!defines(&editor, name), "editor.rs still has {name}");
        }
    }
}

#[test]
fn editor_rs_is_under_the_line_limit() {
    let lines = read("src/editor.rs").lines().count();
    assert!(lines < 2500, "src/editor.rs has {lines} lines");
}
