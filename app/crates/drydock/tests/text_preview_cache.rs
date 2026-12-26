// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m17-textpreview-cache: the 3D text preview is made again only when its inputs change
//! (`docs/specs/m17-textpreview-cache.md`).

use drydock::editor::{Editor, Viewport};
use drydock::input::Modifiers;
use drydock::look::ROBOTO;
use drydock::text_tool::*;
use drydock_dae::text_outline;
use drydock_kernel::model::*;
use drydock_kernel::solid::check_geometry;
use drydock_kernel::text3d::TextMode;
use drydock_kernel::topology::*;
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::{DMat4, DVec2, DVec3};
use std::collections::BTreeMap;

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

const SIDE: f64 = 0.2;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [2, 3, 7, 6],
    [1, 2, 6, 5],
    [3, 0, 4, 7],
];

/// A box of side `s` with a corner at the origin in `body`.
fn make_box(model: &mut Model, body: BodyId, s: f64) {
    let points = [
        v(0.0, 0.0, 0.0),
        v(s, 0.0, 0.0),
        v(s, s, 0.0),
        v(0.0, s, 0.0),
        v(0.0, 0.0, s),
        v(s, 0.0, s),
        v(s, s, s),
        v(0.0, s, s),
    ];
    model
        .edit_geometry(body, &mut ModelEdit::new(), |ctx, edit| {
            let vs: Vec<VertexId> = points.iter().map(|&p| ctx.insert_vertex(p, edit)).collect();
            let mut edges = BTreeMap::new();
            for quad in FACES {
                let mut uses = Vec::new();
                for i in 0..4 {
                    let (a, b) = (quad[i], quad[(i + 1) % 4]);
                    let key = (a.min(b), a.max(b));
                    let e = *edges
                        .entry(key)
                        .or_insert_with(|| ctx.insert_edge(vs[key.0], vs[key.1], edit).unwrap());
                    uses.push(if a < b {
                        EdgeUse::forward(e)
                    } else {
                        EdgeUse::backward(e)
                    });
                }
                ctx.insert_face(
                    Face {
                        outer: Loop { uses },
                        inner: vec![],
                    },
                    edit,
                )
                .unwrap();
            }
        })
        .unwrap();
}

/// The box's top face.
fn top_face(ctx: &Context) -> FaceId {
    ctx.faces()
        .map(|(id, _)| id)
        .find(|&id| ctx.face_plane(id).unwrap().normal.z > 0.5)
        .expect("top face")
}

fn iso_view() -> Viewport {
    let mut camera = Camera::default();
    camera.set_standard_view(StandardView::Iso);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::splat(-0.1),
            max: DVec3::splat(0.3),
        },
        800.0 / 600.0,
    );
    Viewport {
        camera,
        size_px: (800.0, 600.0),
    }
}

fn options(text: &str, size_m: f64) -> TextOptions {
    TextOptions {
        text: text.to_string(),
        size_m,
        height_m: 0.002,
        mode: TextMode::Emboss,
    }
}

fn top() -> DVec3 {
    v(SIDE / 2.0, SIDE / 2.0, SIDE)
}

/// Another point of the same face.
fn top_off_center() -> DVec3 {
    v(SIDE / 4.0, SIDE / 2.0, SIDE)
}

fn front() -> DVec3 {
    v(SIDE / 2.0, 0.0, SIDE / 2.0)
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    /// A box at the origin with the text "I" waiting, the cursor not yet over the view.
    fn new() -> World {
        let mut model = Model::new();
        make_box(&mut model, BodyId::Root, SIDE);
        let mut w = World {
            model,
            editor: Editor::new(),
            view: iso_view(),
        };
        w.begin(options("I", 0.02));
        w
    }

    fn begin(&mut self, o: TextOptions) {
        assert!(self.editor.begin_text(&self.model, o));
    }

    fn hover(&mut self, p: DVec3) {
        let c = self.view.project(p).expect("visible");
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
    }

    fn preview(&self) -> Vec<(DVec3, DVec3)> {
        self.editor.text_preview(&self.model)
    }

    /// (outlines built, previews built).
    fn built(&self) -> (u64, u64) {
        (
            self.editor.text_outlines_built(),
            self.editor.text_previews_built(),
        )
    }

    /// What a new editor with nothing kept shows for `o` with the cursor on `p`, inside the
    /// group `open` if given.
    fn fresh(&mut self, o: TextOptions, open: Option<InstanceId>, p: DVec3) -> Vec<(DVec3, DVec3)> {
        let mut editor = Editor::new();
        if let Some(inst) = open {
            assert!(editor.open_instance(&self.model, inst));
        }
        assert!(editor.begin_text(&self.model, o));
        let c = self.view.project(p).expect("visible");
        editor.pointer_move(&mut self.model, &self.view, c, NONE);
        editor.text_preview(&self.model)
    }
}

/// A new definition changes the model (and its revision) and nothing that is in view.
fn edit_elsewhere(model: &mut Model) {
    let mut log = ModelEdit::new();
    model.add_definition(
        DefinitionInfo {
            name: "Unused".into(),
            group: false,
        },
        &mut log,
    );
}

#[test]
fn unchanged_inputs_reuse_the_preview() {
    let mut w = World::new();
    assert_eq!(w.built(), (0, 0));
    assert!(w.preview().is_empty(), "no face under the cursor yet");
    assert_eq!(w.built(), (0, 0));

    w.hover(top());
    let first = w.preview();
    assert!(first.len() >= 4);
    assert_eq!(w.built(), (1, 1));
    for _ in 0..5 {
        assert_eq!(w.preview(), first);
    }
    // The same cursor position again is the same point.
    w.hover(top());
    assert_eq!(w.preview(), first);
    assert_eq!(w.built(), (1, 1));
}

#[test]
fn the_segments_are_those_of_outline_frame_and_placement() {
    let mut w = World::new();
    w.begin(options("Ab 8\nxo", 0.02));
    w.hover(top());
    let got = w.preview();
    let again = w.preview();
    assert_eq!(got, again);

    let ctx = w.model.root().geometry();
    let face = top_face(ctx);
    let frame = text_frame(ctx, face).expect("frame");
    let outline = text_outline(ROBOTO, "Ab 8\nxo", 0.02, 0.02 / 200.0).expect("outline");
    // The hover point comes from a ray, so it is read back from the preview's first point.
    let at_origin = place_loops(&outline, &frame, DVec3::ZERO);
    let center = got[0].0 - at_origin[0][0];
    assert!((center - top()).length() < 1e-9, "{center}");
    let mut want = Vec::new();
    for l in &at_origin {
        for i in 0..l.len() {
            want.push((l[i] + center, l[(i + 1) % l.len()] + center));
        }
    }
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(&want) {
        assert!((g.0 - w.0).length() < 1e-9 && (g.1 - w.1).length() < 1e-9);
    }
}

#[test]
fn moving_the_cursor_places_the_same_outline_again() {
    let mut w = World::new();
    w.hover(top());
    let first = w.preview();
    w.hover(top_off_center());
    let moved = w.preview();
    assert_ne!(moved, first);
    assert_eq!(w.built(), (1, 2));
    assert_eq!(moved, w.fresh(options("I", 0.02), None, top_off_center()));

    w.hover(front());
    let other_face = w.preview();
    assert_eq!(w.built(), (1, 3));
    assert_eq!(other_face, w.fresh(options("I", 0.02), None, front()));
}

#[test]
fn a_new_text_or_size_makes_a_new_outline() {
    let mut w = World::new();
    w.hover(top());
    let first = w.preview();
    assert_eq!(w.built(), (1, 1));

    for (n, o) in [options("L", 0.02), options("L", 0.04)]
        .into_iter()
        .enumerate()
    {
        w.begin(o.clone());
        w.hover(top());
        let got = w.preview();
        assert_ne!(got, first);
        assert_eq!(w.built(), (2 + n as u64, 2 + n as u64));
        assert_eq!(got, w.fresh(o, None, top()));
    }
}

#[test]
fn the_height_and_mode_do_not_change_the_preview() {
    let mut w = World::new();
    w.hover(top());
    let first = w.preview();
    let mut o = options("I", 0.02);
    o.height_m = 0.004;
    o.mode = TextMode::Engrave;
    w.begin(o);
    w.hover(top());
    assert_eq!(w.preview(), first);
    assert_eq!(w.built(), (1, 1));
}

#[test]
fn a_model_edit_builds_the_preview_again() {
    let mut w = World::new();
    w.hover(top());
    let first = w.preview();
    edit_elsewhere(&mut w.model);
    assert_eq!(w.preview(), first);
    assert_eq!(w.built(), (1, 2));
    assert_eq!(w.preview(), first);
    assert_eq!(w.built(), (1, 2));
}

#[test]
fn another_model_builds_the_preview_again() {
    let mut w = World::new();
    w.hover(top());
    let first = w.preview();
    // A copy has the same content and revision but is another model.
    let other = w.model.clone();
    assert_eq!(w.editor.text_preview(&other), first);
    assert_eq!(w.built(), (1, 2));
}

#[test]
fn a_face_that_is_gone_leaves_no_old_preview() {
    let mut w = World::new();
    w.hover(top());
    assert!(!w.preview().is_empty());
    let face = top_face(w.model.root().geometry());
    w.model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), |ctx, log| {
            ctx.delete_face(face, log).unwrap();
        })
        .unwrap();
    assert!(check_geometry(w.model.root().geometry()).volume.is_none());
    assert!(w.preview().is_empty());
    assert!(w.preview().is_empty());
}

/// Two instances of one box group, the second `shift` along x and scaled by `scale`.
fn two_groups(shift: DVec3, scale: f64) -> (World, InstanceId, InstanceId) {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    let def = model.add_definition(
        DefinitionInfo {
            name: "Part".into(),
            group: true,
        },
        &mut log,
    );
    make_box(&mut model, BodyId::Definition(def), SIDE / 2.0);
    let mut add = |transform| {
        model
            .add_instance(
                BodyId::Root,
                Instance {
                    definition: def,
                    transform,
                    name: String::new(),
                    material: None,
                },
                &mut log,
            )
            .unwrap()
    };
    let a = add(DMat4::IDENTITY);
    let b = add(DMat4::from_translation(shift) * DMat4::from_scale(DVec3::splat(scale)));
    let w = World {
        model,
        editor: Editor::new(),
        view: iso_view(),
    };
    (w, a, b)
}

#[test]
fn another_open_context_builds_the_preview_again() {
    let shift = v(0.15, 0.0, 0.0);
    let (mut w, a, b) = two_groups(shift, 1.0);
    let p = v(SIDE / 4.0, SIDE / 4.0, SIDE / 2.0);
    let o = options("I", 0.02);

    assert!(w.editor.open_instance(&w.model, a));
    w.begin(o.clone());
    w.hover(p);
    let in_a = w.preview();
    assert_eq!(w.built(), (1, 1));

    w.editor.close_path();
    assert!(w.editor.open_instance(&w.model, b));
    w.begin(o.clone());
    w.hover(p + shift);
    let in_b = w.preview();
    // The same body and, in its own coordinates, the same face and point.
    assert_eq!(w.built(), (1, 2));
    assert_ne!(in_a, in_b);
    assert_eq!(in_b, w.fresh(o, Some(b), p + shift));
}

#[test]
fn a_scaled_context_needs_its_own_outline() {
    let shift = v(0.15, 0.0, 0.0);
    let (mut w, a, b) = two_groups(shift, 2.0);
    let o = options("I", 0.02);

    assert!(w.editor.open_instance(&w.model, a));
    w.begin(o.clone());
    w.hover(v(SIDE / 4.0, SIDE / 4.0, SIDE / 2.0));
    w.preview();
    assert_eq!(w.built(), (1, 1));

    w.editor.close_path();
    assert!(w.editor.open_instance(&w.model, b));
    w.begin(o.clone());
    let p = v(SIDE / 2.0, SIDE / 2.0, SIDE) + shift;
    w.hover(p);
    let in_b = w.preview();
    // The group is twice as big, so the text is half as big in its coordinates.
    assert_eq!(w.built(), (2, 2));
    assert_eq!(in_b, w.fresh(o, Some(b), p));
}

#[test]
fn the_click_uses_the_preview_s_outline() {
    let mut w = World::new();
    w.hover(top());
    w.preview();
    assert_eq!(w.built(), (1, 1));
    let c = w.view.project(top()).expect("visible");
    assert!(w.editor.click(&mut w.model, &w.view, c, NONE, 1));
    assert!(w.editor.text_pending().is_none());
    assert_eq!(w.built().0, 1);
    assert!(w.preview().is_empty());
}

#[test]
fn a_click_without_a_preview_makes_the_outline_once() {
    let mut w = World::new();
    w.hover(top());
    let c = w.view.project(top()).expect("visible");
    assert!(w.editor.click(&mut w.model, &w.view, c, NONE, 1));
    assert_eq!(w.built().0, 1);
}

/// Prints what a painted frame costs while nothing changes (docs/performance.md):
/// `cargo test --release -p drydock --test it -- --ignored --nocapture t_text_preview_cache::`.
#[test]
#[ignore = "a timing, not a check"]
fn time_a_repainted_preview() {
    const FRAMES: u32 = 500;
    let mut w = World::new();
    w.begin(options("Drydock 3D text preview 0123456789", 0.01));
    w.hover(top());
    let segments = w.preview().len();
    let start = std::time::Instant::now();
    for _ in 0..FRAMES {
        std::hint::black_box(w.preview());
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES);
    let c = w.view.project(top()).expect("visible");
    let start = std::time::Instant::now();
    for i in 0..FRAMES {
        let cursor = c + DVec2::new(f64::from(i % 20), 0.0);
        w.editor.pointer_move(&mut w.model, &w.view, cursor, NONE);
        std::hint::black_box(w.preview());
    }
    let moving = start.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES);
    println!("{segments} segments: still {ms:.4} ms a frame, moving {moving:.4} ms a frame");
}
