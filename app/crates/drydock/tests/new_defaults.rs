// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `docs/specs/m22-new-defaults.md`: the panels of a first start and
//! shadows on in new models.

use drydock::dock::{DEFAULT_WIDTH, DockLayout, PANELS, PanelId, Side};
use drydock::document::Document;
use drydock::print_setup::PrintSettings;
use drydock::shading::sun_light;
use drydock::start::Fresh;
use drydock_kernel::sun::ShadowSettings;
use std::path::PathBuf;

use PanelId::{Components, EntityInfo, Materials, Shadows, Tags, TexturePosition};

/// The layout file that a start with the old default would have saved.
const SAVED_BEFORE: &str = "modeler panels 1
width left 240
width right 240
panel entity-info 1 0 right 0
panel materials 1 0 right 1
panel components 0 0 right 2
panel tags 0 0 right 3
panel shadows 0 0 right 4
panel texture-position 0 0 right 5
";

fn shadows_of(doc: &Document) -> ShadowSettings {
    doc.kernel
        .as_ref()
        .expect("a kernel model")
        .shadow_settings()
}

fn assert_first_start(layout: &DockLayout) {
    assert_eq!(
        layout.docked(Side::Right),
        vec![EntityInfo, Materials, Components, Tags]
    );
    assert!(layout.docked(Side::Left).is_empty());
    assert!(layout.floating().is_empty());
    for id in PANELS {
        let open = !matches!(id, Shadows | TexturePosition);
        assert_eq!(layout.is_open(id), open, "{id:?}");
        assert_eq!(layout.panel(id).collapsed, id == EntityInfo, "{id:?}");
    }
    assert_eq!(layout.width(Side::Left), DEFAULT_WIDTH);
    assert_eq!(layout.width(Side::Right), DEFAULT_WIDTH);
}

#[test]
fn a_first_start_shows_four_panels_with_entity_info_collapsed() {
    assert_first_start(&DockLayout::default());
    let missing = std::env::temp_dir().join("drydock-new-defaults-no-such-dir/panels");
    assert_first_start(&DockLayout::load(&missing));
}

#[test]
fn reset_panels_gives_the_new_default() {
    let mut layout = DockLayout::parse(SAVED_BEFORE);
    layout.reset();
    assert_first_start(&layout);
}

#[test]
fn a_saved_layout_wins() {
    let layout = DockLayout::parse(SAVED_BEFORE);
    assert_eq!(layout.docked(Side::Right), vec![EntityInfo, Materials]);
    assert!(!layout.panel(EntityInfo).collapsed);
    assert!(!layout.is_open(Components));
    assert!(!layout.is_open(Tags));
    assert_eq!(layout.to_text(), SAVED_BEFORE);
}

#[test]
fn a_new_model_has_shadows_on_and_nothing_else_changed() {
    let expected = ShadowSettings {
        shadows: true,
        ..ShadowSettings::default()
    };
    assert!(expected.on_ground);
    let doc = Document::new_empty();
    assert_eq!(shadows_of(&doc), expected);
    assert!(sun_light(doc.kernel.as_ref().unwrap()).is_some());

    // Startup and File > New.
    let fresh = Fresh::new(&PrintSettings::default());
    assert_eq!(shadows_of(&fresh.document), expected);
    assert!(!fresh.document.modified);
    assert_eq!(fresh.editor.undo_stack().undo_count(), 0);
}

#[test]
fn the_kernel_default_stays_off() {
    // Files leave out settings equal to this, so it must not change.
    assert!(!ShadowSettings::default().shadows);
    assert!(
        !drydock_kernel::model::Model::new()
            .shadow_settings()
            .shadows
    );
}

#[test]
fn a_new_model_saved_and_reopened_keeps_shadows_on() {
    let dir = std::env::temp_dir().join(format!("drydock-new-defaults-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = Document::new_empty()
        .save_as(&dir.join("new.drydock"))
        .expect("save");
    let reopened = Document::open(&path).expect("reopen");
    assert!(shadows_of(&reopened).shadows);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opened_and_imported_files_keep_their_own_setting() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for name in ["slab.drydock", "slab.dae"] {
        let doc = Document::open(&fixtures.join(name)).expect(name);
        assert!(!shadows_of(&doc).shadows, "{name}");
    }
}

/// The text of a file at the repository root, on one line.
fn repo_text(path: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let text = std::fs::read_to_string(root.join(path)).expect(path);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_guide_and_readme_say_what_a_first_start_shows() {
    let guide = repo_text("docs/guide/window.md");
    assert!(
        guide.contains("Entity Info (collapsed), Materials, Components and Tags"),
        "the guide lists the first-start panels"
    );
    assert!(
        guide.contains("shadows on"),
        "the guide says new models have shadows on"
    );
    assert!(repo_text("README.md").contains("shadows on"));
}
