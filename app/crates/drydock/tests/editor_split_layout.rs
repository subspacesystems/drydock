// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The transform tools live in their own modules under `editor/`
//! (`docs/specs/m17-split-editor-transform.md`).

use std::path::Path;

const HEADER: &str = "// SPDX-License-Identifier: GPL-3.0-or-later\n\
                      // Copyright (C) 2026 Subspace Systems\n";

/// Each module and the methods it now holds.
const MODULES: [(&str, &[&str]); 6] = [
    (
        "pushpull_tool",
        &[
            "pushpull_face",
            "pushpull_distance",
            "move_push",
            "click_push",
            "enter_push",
            "commit_push",
        ],
    ),
    (
        "offset_tool",
        &[
            "offset_face",
            "offset_distance",
            "idle_offset",
            "move_offset",
            "click_offset",
            "commit_offset",
            "enter_offset",
        ],
    ),
    (
        "rotate_tool",
        &[
            "rotate_tool",
            "move_rotate",
            "click_rotate",
            "enter_rotate",
            "idle_rotate",
            "pick_rotate_plane",
            "rotate_input_point",
            "infer_rotate_at",
        ],
    ),
    (
        "move_tool",
        &[
            "move_tool",
            "move_copy",
            "set_move_copy",
            "move_move",
            "click_move",
            "enter_move",
            "idle_move",
        ],
    ),
    (
        "scale_tool",
        &[
            "scale_tool",
            "scale_hover",
            "flip",
            "move_scale",
            "click_scale",
            "enter_scale",
            "idle_scale",
            "hovered_handle",
            "infer_scale_at",
        ],
    ),
    (
        "tape_tool",
        &[
            "tape_tool",
            "set_point_guides",
            "move_tape",
            "click_tape",
            "enter_tape",
            "idle_tape",
            "refresh_hover_edge",
            "infer_tape_at",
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
fn each_tool_has_its_module_and_editor_rs_no_longer_holds_it() {
    let editor = read("src/editor.rs");
    for (module, methods) in MODULES {
        let source = read(&format!("src/editor/{module}.rs"));
        assert!(source.starts_with(HEADER), "{module}: header");
        assert!(editor.contains(&format!("mod {module};")), "{module}");
        for name in methods {
            assert!(defines(&source, name), "{module} lacks {name}");
            assert!(!defines(&editor, name), "editor.rs still has {name}");
        }
    }
}
