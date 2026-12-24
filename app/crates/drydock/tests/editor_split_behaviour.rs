// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Behaviour of the Push/Pull, Offset, Rotate, Move, Scale and Flip code that no other test
//! pins down, written before that code moved out of `editor.rs`
//! (`docs/specs/m17-split-editor-transform.md`).

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::model::{BodyId, Model, UndoStack};
use drydock_kernel::select::Entity;
use drydock_kernel::tools::scale::Handle;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::topology::{Context, FaceId};
use drydock_kernel::units::{LengthFormat, Unit, format_length};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::DVec3;

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

const SQUARE: [DVec3; 4] = [
    DVec3::new(1.0, 0.0, 0.0),
    DVec3::new(2.0, 0.0, 0.0),
    DVec3::new(2.0, 1.0, 0.0),
    DVec3::new(1.0, 1.0, 0.0),
];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    /// Parallel camera framing -5..5 on every axis, 800x600 px.
    fn new(standard: StandardView, tool: Tool) -> World {
        let mut camera = Camera::default();
        camera.set_standard_view(standard);
        camera.projection = Projection::Parallel;
        camera.zoom_extents(
            &Bounds {
                min: DVec3::splat(-5.0),
                max: DVec3::splat(5.0),
            },
            800.0 / 600.0,
        );
        let mut model = Model::new();
        model
            .set_length_format(
                LengthFormat::Decimal {
                    unit: Unit::Meter,
                    decimals: 2,
                },
                &mut drydock_kernel::model::ModelEdit::new(),
            )
            .unwrap();
        let mut editor = Editor::new();
        editor.set_tool(tool);
        World {
            model,
            editor,
            view: Viewport {
                camera,
                size_px: (800.0, 600.0),
            },
        }
    }

    fn segments(&mut self, segs: &[(DVec3, DVec3)]) {
        let mut undo = UndoStack::new();
        let mut t = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut t, segs, "Shape").expect("shape");
    }

    /// Draws the closed polygon `pts` straight into the model (not through the editor).
    fn draw(&mut self, pts: &[DVec3]) {
        let n = pts.len();
        let segs: Vec<_> = (0..n).map(|i| (pts[i], pts[(i + 1) % n])).collect();
        self.segments(&segs);
    }

    fn ctx(&self) -> &Context {
        self.model.root().geometry()
    }

    fn face(&self) -> FaceId {
        self.ctx().faces().next().expect("face").0
    }

    fn move_to(&mut self, p: DVec3) {
        let c = self.view.project(p).expect("visible");
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
    }

    fn click_n(&mut self, p: DVec3, count: u32) -> bool {
        self.move_to(p);
        let c = self.view.project(p).expect("visible");
        self.editor
            .click(&mut self.model, &self.view, c, NONE, count)
    }

    fn click(&mut self, p: DVec3) -> bool {
        self.click_n(p, 1)
    }

    fn key(&mut self, key: EditKey) -> bool {
        self.editor.key(key, &mut self.model)
    }

    fn enter(&mut self, s: &str) -> bool {
        assert!(self.editor.text(s), "text {s:?} refused");
        self.key(EditKey::Enter)
    }

    fn undo_count(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }

    fn has_vertex(&self, p: DVec3) -> bool {
        self.ctx()
            .vertices()
            .any(|(_, vx)| vx.position.distance(p) < 1e-6)
    }

    fn top(&self) -> f64 {
        self.ctx()
            .vertices()
            .map(|(_, vx)| vx.position.z)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    fn measured(&self) -> String {
        self.editor.measurement(&self.model).expect("measurement").1
    }

    fn message_starts(&self, start: &str) {
        let message = self.editor.message().unwrap_or("");
        assert!(message.starts_with(start), "{message:?} / {start:?}");
    }

    /// Select something that is not in the model; the kernel refuses to work on it.
    fn select_missing(&mut self) {
        self.editor.select(vec![Entity::Face(FaceId(9999))]);
    }
}

/// A 2 x 2 x 1 box pulled up from the ground, with the Push/Pull tool.
fn slab() -> World {
    let mut w = World::new(StandardView::Iso, Tool::PushPull);
    w.draw(&[
        v(0.0, 0.0, 0.0),
        v(2.0, 0.0, 0.0),
        v(2.0, 2.0, 0.0),
        v(0.0, 2.0, 0.0),
    ]);
    w.click(v(1.0, 0.7, 0.0));
    w.move_to(v(1.0, 0.7, 0.5));
    assert!(w.enter("1"));
    let mut editor = Editor::new();
    editor.set_tool(Tool::PushPull);
    w.editor = editor;
    assert!((w.top().abs() - 1.0).abs() < 1e-6, "{}", w.top());
    w
}

// -- push/pull -------------------------------------------------------------------------

#[test]
fn push_refuses_a_bare_sign() {
    let mut w = slab();
    w.click(v(1.0, 0.7, 1.0));
    assert!(!w.enter("-"));
    assert_eq!(w.editor.message(), Some("Not a length"));
    assert!(w.editor.pushpull_distance().is_some());
}

#[test]
fn push_too_far_says_it_cannot_extrude() {
    let mut w = slab();
    w.click(v(1.0, 0.7, 1.0));
    w.move_to(v(1.0, 0.7, 0.7));
    assert!(!w.enter("1.5"));
    assert_eq!(w.editor.message(), Some("Can't extrude that"));
}

#[test]
fn typed_distance_with_no_push_yet_does_nothing() {
    let mut w = slab();
    assert!(!w.enter("0.5"));
    assert_eq!(w.editor.message(), None);
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn a_later_edit_stops_the_last_push_being_retyped() {
    let mut w = slab();
    w.click(v(1.0, 0.7, 1.0));
    w.move_to(v(1.0, 0.7, 1.3));
    assert!(w.enter("0.5"));
    w.editor.set_tool(Tool::Line);
    w.click(v(3.0, 0.0, 0.0));
    w.click(v(3.0, 2.0, 0.0));
    w.editor.set_tool(Tool::PushPull);
    let top = w.top();
    assert!(!w.enter("0.25"));
    assert_eq!(w.top(), top);
}

#[test]
fn double_click_on_nothing_repeats_nothing() {
    let mut w = slab();
    w.click(v(1.0, 0.7, 1.0));
    w.move_to(v(1.0, 0.7, 1.3));
    assert!(w.enter("0.5"));
    assert!(!w.click_n(v(-4.0, -4.0, 0.0), 2));
    assert_eq!(w.undo_count(), 1);
}

#[test]
fn push_distance_stays_shown_after_switching_tools() {
    let mut w = slab();
    w.click(v(1.0, 0.7, 1.0));
    w.move_to(v(1.0, 0.7, 1.3));
    assert!(w.enter("0.5"));
    w.editor.set_tool(Tool::Select);
    w.editor.set_tool(Tool::PushPull);
    assert_eq!(w.measured(), format_length(0.5, Unit::Meter, 2));
}

// -- offset ----------------------------------------------------------------------------

/// A 4 m square with a square hole (1,1)-(3,3), with the Offset tool.
fn ring() -> World {
    let mut w = World::new(StandardView::Iso, Tool::Offset);
    for (lo, hi) in [(0.0, 4.0), (1.0, 3.0)] {
        w.draw(&[
            v(lo, lo, 0.0),
            v(hi, lo, 0.0),
            v(hi, hi, 0.0),
            v(lo, hi, 0.0),
        ]);
    }
    w
}

fn offset_square() -> World {
    let mut w = World::new(StandardView::Iso, Tool::Offset);
    w.draw(&[
        v(0.0, 0.0, 0.0),
        v(2.0, 0.0, 0.0),
        v(2.0, 2.0, 0.0),
        v(0.0, 2.0, 0.0),
    ]);
    w
}

#[test]
fn offset_that_would_cross_says_so() {
    let mut w = ring();
    w.click(v(2.0, 0.5, 0.0));
    assert!(w.editor.offset_distance().is_some());
    assert!(!w.enter("-0.6"));
    assert_eq!(w.editor.message(), Some("The offset edges would cross"));
}

#[test]
fn offset_of_a_deleted_face_says_it_cannot() {
    let mut w = offset_square();
    w.click(v(0.7, 0.4, 0.0));
    w.model = Model::new();
    assert!(!w.enter("0.25"));
    assert_eq!(w.editor.message(), Some("Can't offset that"));
}

#[test]
fn offset_distance_follows_a_snap_off_the_face() {
    let mut w = offset_square();
    w.segments(&[(v(0.7, -1.0, 0.0), v(0.7, -1.0, 3.0))]);
    w.click(v(0.7, 0.4, 0.0));
    w.move_to(v(0.7, -1.0, 3.0));
    let distance = w.editor.offset_distance().expect("offsetting");
    assert!((distance.abs() - 1.0).abs() < 1e-6, "{distance}");
}

#[test]
fn negative_typed_offset_from_inside_goes_outward() {
    let mut w = offset_square();
    w.click(v(0.7, 0.4, 0.0));
    w.move_to(v(0.7, 0.5, 0.0));
    assert!(w.enter("-0.25"));
    assert!(w.has_vertex(v(-0.25, -0.25, 0.0)));
}

#[test]
fn cancel_after_an_offset_clears_the_measurement() {
    let mut w = offset_square();
    w.click(v(0.7, 0.4, 0.0));
    w.move_to(v(0.7, 0.5, 0.0));
    assert!(w.enter("0.5"));
    w.key(EditKey::Cancel);
    assert_eq!(w.measured(), "");
}

// -- rotate ----------------------------------------------------------------------------

fn top_square(tool: Tool) -> World {
    let mut w = World::new(StandardView::Top, tool);
    w.draw(&SQUARE);
    w
}

fn rotate_quarter(w: &mut World) -> bool {
    w.click(DVec3::ZERO);
    w.click(v(3.0, 0.0, 0.0));
    w.click(v(0.0, 3.0, 0.0))
}

#[test]
fn rotating_something_missing_says_so() {
    let mut w = top_square(Tool::Rotate);
    w.select_missing();
    assert!(!rotate_quarter(&mut w));
    w.message_starts("Can't rotate that (MissingEntity(");
}

#[test]
fn a_typed_angle_changes_a_finished_rotation_only_with_a_selection() {
    let mut w = top_square(Tool::Rotate);
    w.editor.select(vec![Entity::Face(w.face())]);
    assert!(rotate_quarter(&mut w));
    assert!(w.enter("30"));
    assert!(!w.enter("30"));
    w.editor.select(vec![]);
    assert!(!w.enter("45"));
    assert_eq!(w.editor.message(), Some("Select something to rotate"));
}

// -- move ------------------------------------------------------------------------------

fn move_square() -> World {
    let mut w = top_square(Tool::Move);
    w.editor.select(vec![Entity::Face(w.face())]);
    w
}

/// First move click on the square, cursor 3 m along +x.
fn start_move(w: &mut World) {
    w.click(v(1.5, 0.5, 0.0));
    w.move_to(v(4.5, 0.5, 0.0));
}

#[test]
fn moving_or_copying_something_missing_says_so() {
    for (copy, message) in [(false, "Can't move that"), (true, "Can't copy that")] {
        let mut w = top_square(Tool::Move);
        w.editor.set_move_copy(copy);
        w.select_missing();
        w.click(v(1.5, 0.5, 0.0));
        assert!(!w.click(v(4.5, 0.5, 0.0)));
        w.message_starts(message);
    }
}

#[test]
fn typed_copy_refusals() {
    let mut w = move_square();
    w.editor.set_move_copy(true);
    start_move(&mut w);
    assert!(!w.enter("1x"));
    assert_eq!(w.editor.message(), Some("Not a length"));
    w.key(EditKey::Cancel);
    w.editor.set_move_copy(true);
    w.click(v(1.5, 0.5, 0.0));
    assert!(!w.enter("1"));
    assert_eq!(
        w.editor.message(),
        Some("Move the cursor to show the direction")
    );
    w.move_to(v(4.5, 0.5, 0.0));
    assert!(!w.enter("0"));
    assert_eq!(w.ctx().face_count(), 1);
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn negative_typed_copy_goes_backwards() {
    let mut w = move_square();
    w.editor.set_move_copy(true);
    start_move(&mut w);
    assert!(w.enter("-2"));
    assert_eq!(w.ctx().face_count(), 2);
    assert!(w.has_vertex(v(-1.0, 0.0, 0.0)));
    assert!(w.has_vertex(v(1.0, 0.0, 0.0)));
}

#[test]
fn typed_copy_of_something_missing_says_so() {
    let mut w = top_square(Tool::Move);
    w.editor.set_move_copy(true);
    w.select_missing();
    start_move(&mut w);
    assert!(!w.enter("2"));
    w.message_starts("Can't copy that");
}

#[test]
fn a_typed_distance_changes_a_finished_move_only_with_a_selection() {
    let mut w = move_square();
    start_move(&mut w);
    assert!(w.click(v(4.5, 0.5, 0.0)));
    assert!(w.enter("1"));
    assert!(!w.enter("1"));
    w.editor.select(vec![]);
    assert!(!w.enter("2"));
    assert_eq!(w.editor.message(), Some("Select something to move"));
}

// -- scale and flip --------------------------------------------------------------------

fn scale_square() -> World {
    let mut w = top_square(Tool::Scale);
    w.editor.select(vec![Entity::Face(w.face())]);
    w
}

#[test]
fn scaling_to_nothing_is_refused() {
    let mut w = scale_square();
    w.click(v(2.0, 1.0, 0.0));
    assert!(!w.click(v(1.0, 0.0, 0.0)));
    assert_eq!(w.editor.message(), Some("Can't scale to nothing"));
    assert_eq!(w.undo_count(), 0);
}

#[test]
fn scaling_or_flipping_something_missing_says_so() {
    let mut w = scale_square();
    w.editor
        .select(vec![Entity::Face(w.face()), Entity::Face(FaceId(9999))]);
    assert!(!w.editor.flip(0, &mut w.model));
    w.message_starts("Can't flip that");
    w.click(v(2.0, 1.0, 0.0));
    assert!(!w.enter("2"));
    w.message_starts("Can't scale that");
}

#[test]
fn flipping_only_missing_things_asks_for_a_selection() {
    let mut w = top_square(Tool::Scale);
    w.select_missing();
    assert!(!w.editor.flip(0, &mut w.model));
    assert_eq!(w.editor.message(), Some("Select something to flip"));
}

#[test]
fn flip_about_blue_mirrors_in_z_in_one_step() {
    let mut w = slab();
    // A post on one corner makes the shape lopsided in z.
    w.segments(&[(v(0.0, 0.0, 1.0), v(0.0, 0.0, 2.0))]);
    let mut all: Vec<_> = w.ctx().faces().map(|(id, _)| Entity::Face(id)).collect();
    all.extend(w.ctx().edges().map(|(id, _)| Entity::Edge(id)));
    w.editor.select(all);
    assert!(w.editor.flip(2, &mut w.model));
    assert_eq!(w.undo_count(), 1);
    assert!(w.has_vertex(v(2.0, 0.0, 2.0)));
    assert!(!w.has_vertex(v(2.0, 0.0, 0.0)));
}

// -- inside an open component ----------------------------------------------------------

#[test]
fn scale_handles_follow_an_open_instance() {
    let mut w = scale_square();
    assert!(w.editor.make_component(&mut w.model, "Part", false));
    let instance = w.model.root().instances().next().expect("instance").0;
    w.editor.set_tool(Tool::Move);
    w.editor.select(vec![Entity::Instance(instance)]);
    w.click(v(1.5, 0.5, 0.0));
    w.move_to(v(3.5, 0.5, 0.0));
    assert!(w.enter("3"));
    assert!(w.editor.open_instance(&w.model, instance));
    let definition = w.model.definitions().next().expect("definition").0;
    let inside = w
        .model
        .body(BodyId::Definition(definition))
        .expect("body")
        .geometry()
        .faces()
        .next()
        .expect("face")
        .0;
    w.editor.select(vec![Entity::Face(inside)]);
    w.editor.set_tool(Tool::Scale);
    w.move_to(v(5.0, 1.0, 0.0));
    assert_eq!(w.editor.scale_hover(), Some(Handle::new(1, 1, 0)));
}
