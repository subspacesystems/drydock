// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The renderer lives in modules (`docs/specs/m17-split-render.md`).

use std::path::Path;

const HEADER: &str = "// SPDX-License-Identifier: GPL-3.0-or-later\n\
                      // Copyright (C) 2026 Subspace Systems\n";

/// Each module and the functions it now holds.
const MODULES: [(&str, &[&str]); 5] = [
    (
        "setup",
        &["new", "viewport", "texture_layout_entry", "blend_state"],
    ),
    (
        "upload",
        &[
            "texture_loads",
            "upload",
            "build_vertices",
            "batch_center",
            "sphere_from_bounds",
            "load_texture",
        ],
    ),
    (
        "drawing",
        &[
            "render",
            "render_with_lines",
            "material_bind_group",
            "draw",
            "screen_fraction_to_param",
            "extra_line_geometry",
        ],
    ),
    (
        "shadows",
        &[
            "shadow_texture",
            "shadow_bind_group",
            "shadow_region",
            "shadow_cascades",
            "light_axes",
        ],
    ),
    (
        "headless",
        &["render_headless", "render_headless_with_lines", "readback"],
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
fn each_part_has_its_module_and_lib_rs_no_longer_holds_it() {
    let lib = read("src/lib.rs");
    for (module, functions) in MODULES {
        let source = read(&format!("src/{module}.rs"));
        assert!(source.starts_with(HEADER), "{module}: header");
        assert!(lib.contains(&format!("mod {module};")), "{module}");
        for name in functions {
            assert!(defines(&source, name), "{module} lacks {name}");
            assert!(!defines(&lib, name), "lib.rs still has {name}");
        }
    }
}
