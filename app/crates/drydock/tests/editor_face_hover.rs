// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The tools that need the face under the cursor find the open body's own face, and find it
//! fast on a large model (`docs/specs/m17-hover-face.md`).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use drydock::editor::{Editor, Viewport};
use drydock::input::{Modifiers, Tool};
use drydock::text_tool::TextOptions;
use drydock_kernel::model::*;
use drydock_kernel::text3d::TextMode;
use drydock_kernel::topology::*;
use drydock_view::{Camera, Projection};
use glam::{DMat4, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

/// A flat quad; `rise` lifts its far side (greater y).
fn quad(ctx: &mut Context, log: &mut Edit, low: DVec3, side: f64, rise: f64) -> FaceId {
    let corners = [
        (0.0, 0.0, 0.0),
        (side, 0.0, 0.0),
        (side, side, rise),
        (0.0, side, rise),
    ]
    .map(|(x, y, z)| ctx.insert_vertex(low + DVec3::new(x, y, z), log));
    let uses = (0..4)
        .map(|i| {
            let edge = ctx.insert_edge(corners[i], corners[(i + 1) % 4], log);
            EdgeUse::forward(edge.unwrap())
        })
        .collect();
    let face = Face {
        outer: Loop { uses },
        inner: Vec::new(),
    };
    ctx.insert_face(face, log).unwrap()
}

fn part(model: &mut Model, fill: impl FnOnce(&mut Context, &mut Edit)) -> InstanceId {
    let mut log = ModelEdit::new();
    let info = DefinitionInfo {
        name: "part".to_string(),
        group: false,
    };
    let definition = model.add_definition(info, &mut log);
    model
        .edit_geometry(BodyId::Definition(definition), &mut log, fill)
        .unwrap();
    let instance = Instance {
        definition,
        transform: DMat4::IDENTITY,
        name: String::new(),
        material: None,
    };
    model
        .add_instance(BodyId::Root, instance, &mut log)
        .unwrap()
}

/// Straight down on (x, y), 10 m across.
fn above(x: f64, y: f64) -> Viewport {
    let camera = Camera {
        target: DVec3::new(x, y, 0.0),
        distance: 50.0,
        yaw: -std::f64::consts::FRAC_PI_2,
        pitch: std::f64::consts::FRAC_PI_2,
        fov_y: 0.2,
        projection: Projection::Parallel,
    };
    Viewport {
        camera,
        size_px: (800.0, 600.0),
    }
}

fn hover(editor: &mut Editor, model: &mut Model, x: f64, y: f64, z: f64) {
    let view = above(x, y);
    let cursor = view.project(DVec3::new(x, y, z)).expect("in view");
    editor.pointer_move(model, &view, cursor, NONE);
}

/// A sloping quad in an open component, under a level one of the root.
fn covered() -> (Model, Editor, FaceId) {
    let mut model = Model::new();
    let mut own = None;
    let open = part(&mut model, |ctx, log| {
        let gone = quad(ctx, log, DVec3::ZERO, 1.0, 0.0);
        ctx.delete_face(gone, log).unwrap();
        own = Some(quad(ctx, log, DVec3::ZERO, 4.0, 4.0));
    });
    model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), |ctx, log| {
            quad(ctx, log, DVec3::new(-5.0, -5.0, 8.0), 20.0, 0.0);
        })
        .unwrap();
    let mut editor = Editor::new();
    assert!(editor.open_instance(&model, open));
    (model, editor, own.unwrap())
}

#[test]
fn push_pull_and_offset_find_the_open_bodys_face_under_the_rest() {
    for hide_rest in [false, true] {
        let (mut model, mut editor, own) = covered();
        editor.set_hide_rest(hide_rest);
        for tool in [Tool::PushPull, Tool::Offset] {
            editor.set_tool(tool);
            let face = |editor: &Editor| match tool {
                Tool::PushPull => editor.pushpull_face(),
                _ => editor.offset_face(),
            };
            hover(&mut editor, &mut model, 1.3, 1.2, 1.2);
            assert_eq!(face(&editor), Some(own), "{tool:?} {hide_rest}");
            hover(&mut editor, &mut model, 6.0, 6.0, 0.0);
            assert_eq!(face(&editor), None, "{tool:?} beside it, {hide_rest}");
        }
    }
}

#[test]
fn shapes_and_rotate_take_the_plane_of_the_open_bodys_face_under_the_rest() {
    let slope = DVec3::new(0.0, -1.0, 1.0).normalize();
    for hide_rest in [false, true] {
        let (mut model, mut editor, _) = covered();
        editor.set_hide_rest(hide_rest);
        for tool in [Tool::Rectangle, Tool::Circle, Tool::Rotate] {
            editor.set_tool(tool);
            for (x, y, z, want) in [(1.3, 1.2, 1.2, slope), (6.0, 6.0, 0.0, DVec3::Z)] {
                hover(&mut editor, &mut model, x, y, z);
                let plane = editor.draw_plane().expect("a plane");
                let normal = plane.u.cross(plane.v);
                assert!(
                    normal.distance(want) < 1e-9,
                    "{tool:?} at {x}, {hide_rest}: {normal}"
                );
            }
        }
    }
}

fn letter() -> TextOptions {
    TextOptions {
        text: "I".into(),
        size_m: 0.2,
        height_m: 0.01,
        mode: TextMode::Emboss,
    }
}

#[test]
fn text_lies_on_the_open_bodys_face_under_the_rest() {
    for hide_rest in [false, true] {
        let (mut model, mut editor, _) = covered();
        editor.set_hide_rest(hide_rest);
        assert!(editor.begin_text(&model, letter()));
        hover(&mut editor, &mut model, 2.0, 2.0, 2.0);
        let preview = editor.text_preview(&model);
        assert!(!preview.is_empty());
        for p in preview.iter().flat_map(|(a, b)| [a, b]) {
            assert!((p.z - p.y).abs() < 1e-9, "off the slope: {p}");
        }
    }
}

// -- speed -------------------------------------------------------------------------

/// Runs `f` on a thread and fails when it takes over a minute. The limit is far from both
/// sides: seconds in a debug build, many minutes when every move reads every face.
fn within_a_minute<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(f()));
    receive
        .recv_timeout(Duration::from_secs(60))
        .expect("done within a minute")
}

const N: usize = 150;

/// N × N separate squares, 1.5 apart.
fn many(ctx: &mut Context, log: &mut Edit) {
    for i in 0..N * N {
        let (x, y) = (1.5 * (i % N) as f64, 1.5 * (i / N) as f64);
        quad(ctx, log, DVec3::new(x, y, 0.0), 1.0, 0.0);
    }
}

/// Moves `editor` over the squares; returns how often `found` says yes.
fn sweep(mut editor: Editor, moves: usize, found: fn(&Editor, &Model) -> bool) -> usize {
    let mut model = Model::new();
    model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), many)
        .unwrap();
    let hits = (0..moves).filter(|i| {
        let x = 0.25 + 0.5 * (i % (3 * N)) as f64;
        hover(&mut editor, &mut model, x, 0.5, 0.0);
        found(&editor, &model)
    });
    hits.count()
}

const MOVES: usize = 9_000;

#[test]
fn thousands_of_push_pull_moves_on_a_large_model() {
    let hits = within_a_minute(|| {
        let mut editor = Editor::new();
        editor.set_tool(Tool::PushPull);
        sweep(editor, MOVES, |editor, _| editor.pushpull_face().is_some())
    });
    assert_eq!(hits, MOVES / 3 * 2);
}

#[test]
fn thousands_of_offset_moves_on_a_large_model() {
    let hits = within_a_minute(|| {
        let mut editor = Editor::new();
        editor.set_tool(Tool::Offset);
        sweep(editor, MOVES, |editor, _| editor.offset_face().is_some())
    });
    assert_eq!(hits, MOVES / 3 * 2);
}

#[test]
fn thousands_of_text_moves_on_a_large_model() {
    let hits = within_a_minute(|| {
        let mut editor = Editor::new();
        assert!(editor.begin_text(&Model::new(), letter()));
        // Making the preview is not what this times.
        sweep(editor, MOVES, |editor, _| editor.text_pending().is_some())
    });
    assert_eq!(hits, MOVES);
}

// -- one way to ask ----------------------------------------------------------------

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The plain scan is for the kernel; the app has the cached copy, and asks for it in one place.
#[test]
fn the_app_asks_only_the_cached_copy() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(files.len() > 20);
    let mut asked = 0;
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        assert!(!source.contains("ray_face("), "{}", file.display());
        asked += source.matches("ray_face_in(").count();
    }
    assert_eq!(asked, 1, "one helper on `Editor` calls it");
}
