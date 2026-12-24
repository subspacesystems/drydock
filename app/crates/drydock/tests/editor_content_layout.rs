// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Component, paint, texture and tag code lives in its own modules under `editor/`
//! (`docs/specs/m17-split-editor-content.md`).

use std::path::Path;

const HEADER: &str = "// SPDX-License-Identifier: GPL-3.0-or-later\n\
                      // Copyright (C) 2026 Subspace Systems\n";

/// Each module and the functions it now holds.
const MODULES: [(&str, &[&str]); 4] = [
    (
        "component_ops",
        &[
            "place_definition",
            "add_component_sourced",
            "placing",
            "place_preview",
            "click_place",
            "path",
            "open_instance",
            "close_path",
            "hide_rest",
            "set_hide_rest",
            "make_component",
            "rename_definition",
            "rename_instance",
            "explode_selection",
            "offset_instances",
            "repair_instance",
        ],
    ),
    (
        "paint_tool",
        &[
            "create_material",
            "edit_material",
            "purge_materials",
            "material",
            "set_material",
            "arm_eyedropper",
            "disarm_eyedropper",
            "eyedropper_armed",
            "seen_side",
            "material_at",
            "click_eyedropper",
            "click_paint",
        ],
    ),
    (
        "texture_tool",
        &[
            "face_basis",
            "texture_linear",
            "rigid_turn_affine",
            "position_texture",
            "textured_size",
            "texture_tile",
            "texture_loops",
            "texture_grip_at",
            "held_texture_op",
            "preview_texture_op",
            "click_texture_handles",
            "start_texture_handles",
            "end_texture_handles",
            "texture_handles",
        ],
    ),
    (
        "tag_ops",
        &[
            "add_tag",
            "assign_selection_tag",
            "rename_tag",
            "set_tag_visible",
            "remove_tag",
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
