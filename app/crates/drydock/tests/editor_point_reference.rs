// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Line and Move: a hovered point gives the axes from it
//! (`docs/specs/m22-snap-hover-point.md`).

use drydock::editor::*;
use drydock::hints::{axis_color, hint_label};
use drydock::input::{EditKey, Modifiers, Tool};
use drydock::look::Theme;
use drydock_kernel::infer::{Relation, Snap};
use drydock_kernel::model::{
    BodyId, DefinitionInfo, Instance, InstanceId, Model, ModelEdit, UndoStack,
};
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::topology::Context;
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
};

const fn v(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.0)
}

fn view() -> Viewport {
    let mut camera = Camera::default();
    camera.set_standard_view(StandardView::Top);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::splat(-8.0),
            max: DVec3::splat(8.0),
        },
        800.0 / 600.0,
    );
    Viewport {
        camera,
        size_px: (800.0, 600.0),
    }
}

/// A slanted edge. Its ends and its middle are the points to hover.
const R: [DVec3; 2] = [v(-5.0, -4.0), v(-2.0, -3.0)];
/// The end of `R` the tests hover.
const P: DVec3 = R[1];
/// Where lines start, on no axis through a point of `R`.
const A: DVec3 = v(-6.0, 2.0);
/// On the green line through `P`, away from every axis of `A`.
const ABOVE: DVec3 = v(-2.0, 4.5);
/// Where the green line through `P` meets the red axis from `A`.
const LEVEL: DVec3 = v(-2.0, 2.0);
/// An edge along green, for a third line to end on.
const T: [DVec3; 2] = [v(3.0, -2.0), v(3.0, 6.0)];
const ON_T: DVec3 = v(3.0, 0.5);
/// Empty ground, off every line.
const EMPTY: DVec3 = v(1.0, 5.0);

fn assert_close(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a:?} is not {b:?}");
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    /// Top view, metres, the edges `R` and `T` drawn, and `tool` active.
    fn new(tool: Tool) -> World {
        let mut w = World {
            model: Model::new(),
            editor: Editor::new(),
            view: view(),
        };
        w.model
            .set_length_format(
                LengthFormat::Decimal {
                    unit: Unit::Meter,
                    decimals: 2,
                },
                &mut ModelEdit::new(),
            )
            .unwrap();
        w.draw(&[(R[0], R[1]), (T[0], T[1])]);
        w.editor.set_tool(tool);
        w
    }

    fn draw(&mut self, segments: &[(DVec3, DVec3)]) {
        let mut undo = UndoStack::new();
        let mut t = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut t, segments, "Draw").expect("draw");
    }

    fn ctx(&self) -> &Context {
        self.model.root().geometry()
    }

    fn px(&self, p: DVec3) -> DVec2 {
        self.view.project(p).expect("visible")
    }

    fn move_with(&mut self, p: DVec3, mods: Modifiers) {
        let c = self.px(p);
        self.editor
            .pointer_move(&mut self.model, &self.view, c, mods);
    }

    fn hover(&mut self, p: DVec3) {
        self.move_with(p, NONE);
    }

    fn click_with(&mut self, p: DVec3, mods: Modifiers) -> bool {
        self.move_with(p, mods);
        let c = self.px(p);
        self.editor.click(&mut self.model, &self.view, c, mods, 1)
    }

    fn click(&mut self, p: DVec3) -> bool {
        self.click_with(p, NONE)
    }

    fn key(&mut self, key: EditKey) -> bool {
        self.editor.key(key, &mut self.model)
    }

    fn point(&self) -> DVec3 {
        self.editor.hint().expect("hint").point
    }

    fn snap(&self) -> Snap {
        self.editor.hint().expect("hint").snap
    }

    fn label(&self) -> String {
        hint_label(&self.editor.hint().expect("hint"), Theme::Light).text
    }

    /// Hover near `p`: whether the answer is on the axis `i` through some reference point.
    #[track_caller]
    fn expect(&mut self, p: DVec3, from: Option<usize>) {
        self.hover(p);
        let hint = self.editor.hint().expect("hint");
        assert_eq!(hint.from_point, from, "at {p:?}: {hint:?}");
        assert_eq!(
            self.editor.from_point_guide().is_some(),
            from.is_some(),
            "guide at {p:?}"
        );
    }

    #[track_caller]
    fn assert_edge(&self, a: DVec3, b: DVec3) {
        let at = |id| self.ctx().vertex(id).unwrap().position;
        assert!(
            self.ctx().edges().any(|(_, e)| {
                let [p, q] = [at(e.ends[0]), at(e.ends[1])];
                (p.distance(a) < 1e-6 && q.distance(b) < 1e-6)
                    || (p.distance(b) < 1e-6 && q.distance(a) < 1e-6)
            }),
            "no edge from {a:?} to {b:?}"
        );
    }

    /// The Line tool with its start at `A` and the point `P` hovered.
    fn line_from_a_with_p() -> World {
        let mut w = World::new(Tool::Line);
        w.click(A);
        w.hover(P);
        assert!(matches!(w.snap(), Snap::Endpoint(_)));
        w
    }
}

/// A component holding one edge, placed at `at`.
fn component(w: &mut World, edge: (DVec3, DVec3), at: DVec3) -> InstanceId {
    let mut log = ModelEdit::new();
    let def = w.model.add_definition(
        DefinitionInfo {
            name: "part".into(),
            group: false,
        },
        &mut log,
    );
    w.model
        .edit_geometry(BodyId::Definition(def), &mut log, |ctx, edit| {
            ctx.add_edge(edge.0, edge.1, edit).unwrap();
        })
        .unwrap();
    w.model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: def,
                transform: DMat4::from_translation(at),
                name: String::new(),
                material: None,
            },
            &mut log,
        )
        .unwrap()
}

#[test]
fn a_hovered_endpoint_gives_the_axes_from_it() {
    let mut w = World::line_from_a_with_p();
    let near = ABOVE + DVec3::new(0.05, 0.0, 0.0);
    w.expect(near, Some(1));
    assert_eq!(w.snap(), Snap::Along);
    assert_close(w.point(), ABOVE);
    assert_eq!(w.label(), "From Point");
    let hint = w.editor.hint().unwrap();
    assert_eq!(
        hint_label(&hint, Theme::Light).color,
        axis_color(Theme::Light, 1)
    );
    let [from, to] = w.editor.from_point_guide().expect("a guide line");
    assert_close(from, P);
    assert_close(to, ABOVE);
    assert!(w.click(near));
    w.assert_edge(A, ABOVE);
}

#[test]
fn a_midpoint_is_a_reference_point_too() {
    let mut w = World::new(Tool::Line);
    let middle = (R[0] + R[1]) * 0.5;
    w.click(A);
    w.hover(middle);
    assert!(matches!(w.snap(), Snap::Midpoint(_)));
    w.expect(DVec3::new(middle.x, 4.5, 0.0), Some(1));
    // It is the reference edge as well.
    w.hover(A + (R[1] - R[0]));
    assert_eq!(w.editor.hint().unwrap().relation, Some(Relation::Parallel));
}

#[test]
fn an_intersection_is_a_reference_point() {
    let mut w = World::new(Tool::Line);
    // Two edges that cross at (1, -3), away from their ends and middles. The second is in a
    // component, so drawing it does not split the first.
    w.draw(&[(v(0.0, -4.0), v(4.0, 0.0))]);
    component(&mut w, (v(0.0, -2.0), v(3.0, -5.0)), DVec3::ZERO);
    w.click(A);
    w.hover(v(1.0, -3.0));
    assert!(matches!(w.snap(), Snap::Intersection(..)), "{:?}", w.snap());
    w.expect(v(1.0, 4.5), Some(1));
}

#[test]
fn the_newest_point_wins_and_other_answers_keep_it() {
    let mut w = World::line_from_a_with_p();
    w.hover(EMPTY);
    // On the edge T, away from its ends and middle: not a point.
    w.hover(ON_T);
    assert!(matches!(w.snap(), Snap::OnEdge(_)));
    w.expect(ABOVE, Some(1));
    w.hover(R[0]);
    w.expect(ABOVE, None);
    w.expect(v(R[0].x, 4.5), Some(1));
}

#[test]
fn a_line_ends_level_with_the_point_on_the_axis_from_the_start() {
    let mut w = World::line_from_a_with_p();
    w.hover(LEVEL + DVec3::new(0.05, 0.04, 0.0));
    assert_close(w.point(), LEVEL);
    assert_eq!(w.label(), "On Red Axis, From Point");
    assert!(w.click(LEVEL));
    w.assert_edge(A, LEVEL);
}

#[test]
fn a_point_hovered_before_the_first_click_starts_a_line_level_with_it() {
    let mut w = World::new(Tool::Line);
    w.hover(P);
    let start = v(-2.0, 4.0);
    w.expect(start + DVec3::new(0.05, 0.0, 0.0), Some(1));
    assert_close(w.point(), start);
    assert!(!w.click(start));
    // The point stays through the click that sets the anchor.
    w.expect(v(1.0, P.y), Some(0));
    assert!(w.click(EMPTY));
    w.assert_edge(start, EMPTY);
}

#[test]
fn the_anchor_does_not_replace_the_point() {
    let mut w = World::new(Tool::Line);
    w.hover(P);
    w.click(A);
    // The cursor still rests where the line starts, which by now is a snap of its own.
    w.hover(A);
    w.expect(ABOVE, Some(1));
}

#[test]
fn shift_holds_the_from_point_line_while_a_second_snap_sets_the_length() {
    let mut w = World::line_from_a_with_p();
    w.hover(ABOVE);
    w.move_with(ABOVE, SHIFT);
    assert!(w.editor.is_locked());
    // Pointing far to the side leaves the point on the green line through P.
    w.move_with(v(1.5, 3.0), SHIFT);
    assert!((w.point().x - P.x).abs() < 1e-6, "{:?}", w.point());
    // The end of T, which is pointed at, sets the length.
    w.move_with(T[1], SHIFT);
    assert_close(w.point(), v(P.x, T[1].y));
    // It did not become the reference point.
    w.move_with(v(-1.0, 3.0), SHIFT);
    assert!((w.point().x - P.x).abs() < 1e-6, "{:?}", w.point());
    assert!(w.click_with(T[1], SHIFT));
    w.assert_edge(A, v(P.x, T[1].y));
    assert!(!w.editor.is_locked());
}

#[test]
fn releasing_shift_lets_go_of_the_point_line() {
    let mut w = World::line_from_a_with_p();
    w.hover(ABOVE);
    w.move_with(ABOVE, SHIFT);
    w.hover(EMPTY);
    assert!(!w.editor.is_locked());
    assert_close(w.point(), EMPTY);
}

#[test]
fn an_arrow_key_replaces_the_lock_through_the_point() {
    let mut w = World::line_from_a_with_p();
    w.hover(ABOVE);
    w.move_with(ABOVE, SHIFT);
    w.key(EditKey::Lock(0));
    w.move_with(v(1.5, 3.0), SHIFT);
    // The red lock from the anchor.
    assert_close(w.point(), v(1.5, A.y));
}

#[test]
fn shift_on_a_point_level_with_the_reference_locks_the_direction_from_the_anchor() {
    let mut w = World::line_from_a_with_p();
    // The end of T is not level with P, so this is the usual lock.
    w.hover(T[1]);
    w.move_with(T[1], SHIFT);
    w.move_with(EMPTY, SHIFT);
    let direction = (T[1] - A).normalize();
    assert!(
        (w.point() - A).cross(direction).length() < 1e-6,
        "{:?}",
        w.point()
    );
}

#[test]
fn placing_a_segment_drops_the_point() {
    let mut w = World::line_from_a_with_p();
    assert!(w.click(EMPTY));
    w.expect(v(P.x, 7.0), None);
}

#[test]
fn escape_undo_and_a_tool_change_drop_the_point() {
    let mut w = World::line_from_a_with_p();
    w.key(EditKey::Cancel);
    w.click(A);
    w.expect(ABOVE, None);

    // The same before the first click.
    let mut w = World::new(Tool::Line);
    w.hover(P);
    w.key(EditKey::Cancel);
    w.expect(ABOVE, None);

    let mut w = World::new(Tool::Line);
    w.hover(P);
    w.editor.set_tool(Tool::Select);
    w.editor.set_tool(Tool::Line);
    w.expect(ABOVE, None);

    let mut w = World::new(Tool::Line);
    w.click(v(5.0, -6.0));
    assert!(w.click(v(6.0, -5.0)));
    w.hover(P);
    assert!(w.key(EditKey::Undo));
    w.expect(ABOVE, None);
    w.hover(P);
    assert!(w.key(EditKey::Redo));
    w.expect(ABOVE, None);
}

#[test]
fn opening_and_closing_a_component_drop_the_point() {
    let mut w = World::new(Tool::Line);
    let instance = component(&mut w, (v(0.0, 0.0), v(1.0, 2.0)), v(5.0, -6.0));
    // A point inside the closed component counts.
    w.hover(v(5.0, -6.0));
    w.expect(v(5.0, 4.5), Some(1));

    assert!(w.editor.open_instance(&w.model, instance));
    w.expect(v(5.0, 4.5), None);
    w.hover(v(5.0, -6.0));
    w.editor.close_path();
    w.expect(v(5.0, 4.5), None);
}

/// A square to move, and the point on its face that Move takes hold of.
const BOX: [DVec3; 4] = [v(-7.0, 3.0), v(-6.0, 3.0), v(-6.0, 4.0), v(-7.0, 4.0)];
const GRIP: DVec3 = v(-6.5, 3.5);

fn moving_with_p() -> World {
    let mut w = World::new(Tool::Move);
    let sides: Vec<_> = (0..4).map(|i| (BOX[i], BOX[(i + 1) % 4])).collect();
    w.draw(&sides);
    assert!(!w.click(GRIP));
    w.hover(P);
    w
}

#[test]
fn move_ends_level_with_a_hovered_point() {
    let mut w = moving_with_p();
    let to = v(P.x, 5.5);
    w.expect(to + DVec3::new(0.05, 0.0, 0.0), Some(1));
    assert!(w.click(to));
    for corner in BOX {
        let moved = corner + (to - GRIP);
        assert!(
            w.ctx()
                .vertices()
                .any(|(_, x)| x.position.distance(moved) < 1e-6),
            "no vertex at {moved:?}"
        );
    }
}

#[test]
fn move_with_shift_holds_the_from_point_line() {
    let mut w = moving_with_p();
    let on = v(P.x, 5.5);
    w.hover(on);
    w.move_with(on, SHIFT);
    w.move_with(T[1], SHIFT);
    assert_close(w.point(), v(P.x, T[1].y));
    assert!(w.click_with(T[1], SHIFT));
    assert!(!w.editor.is_locked());
}

#[test]
fn a_finished_move_drops_the_point() {
    let mut w = moving_with_p();
    assert!(w.click(EMPTY));
    w.expect(v(P.x, 7.0), None);
}

#[test]
fn a_point_hovered_before_picking_up_lines_the_grip_up_with_it() {
    let mut w = World::new(Tool::Move);
    w.hover(P);
    w.expect(v(P.x, 4.5), Some(1));
}

#[test]
fn other_tools_get_no_reference_point() {
    for tool in [Tool::Rectangle, Tool::Tape, Tool::Board] {
        let mut w = World::new(tool);
        w.hover(P);
        w.expect(ABOVE, None);
    }
}
