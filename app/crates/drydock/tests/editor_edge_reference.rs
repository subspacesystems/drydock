// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Line and Move: a hovered edge gives parallel and perpendicular
//! (`docs/specs/m22-snap-hover-tools.md`).

use drydock::editor::*;
use drydock::hints::{hint_label, shows_guide};
use drydock::input::{EditKey, Modifiers, Tool};
use drydock::look::Theme;
use drydock_kernel::infer::{Inference, Relation, Snap};
use drydock_kernel::model::{BodyId, DefinitionInfo, Instance, Model, ModelEdit, UndoStack};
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

/// The reference edge, along (3, 1).
const R: [DVec3; 2] = [v(-5.0, -4.0), v(-2.0, -3.0)];
/// A point on `R` away from its ends and its middle.
const ON_R: DVec3 = v(-2.75, -3.25);
/// A second slanted edge, along (3, 4).
const S: [DVec3; 2] = [v(2.0, -6.0), v(3.5, -4.0)];
const ON_S: DVec3 = v(3.125, -4.5);
/// An edge along green, where a third line can end.
const T: [DVec3; 2] = [v(3.0, -2.0), v(3.0, 5.0)];
const ON_T: DVec3 = v(3.0, -1.0);
/// Where lines start.
const A: DVec3 = v(-4.0, 1.0);
/// On the parallel to `R` through `A`.
const PAR: DVec3 = v(0.5, 2.5);
/// On the perpendicular to `R` through `A`.
const PERP: DVec3 = v(-3.0, -2.0);
/// Where the parallel to `R` through `A` meets `T`.
const MEET: DVec3 = v(3.0, 10.0 / 3.0);

fn assert_close(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a:?} is not {b:?}");
}

fn assert_on_line(p: DVec3, through: DVec3, dir: DVec3) {
    let off = (p - through).cross(dir.normalize()).length();
    assert!(off < 1e-6, "{p:?} is {off} off the line");
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    /// Top view, metres, the edges `R`, `S` and `T` drawn, and `tool` active.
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
        w.draw(&[(R[0], R[1]), (S[0], S[1]), (T[0], T[1])]);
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

    fn hint(&self) -> Inference {
        self.editor.hint().expect("hint")
    }

    fn label(&self) -> String {
        hint_label(&self.hint(), Theme::Light).text
    }

    /// Hover `p` and require the given relation there.
    #[track_caller]
    fn expect(&mut self, p: DVec3, relation: Option<Relation>) {
        self.hover(p);
        assert_eq!(
            self.hint().relation,
            relation,
            "at {p:?}: {:?}",
            self.hint()
        );
    }

    #[track_caller]
    fn assert_vertex(&self, p: DVec3) {
        assert!(
            self.ctx()
                .vertices()
                .any(|(_, x)| x.position.distance(p) < 1e-6),
            "no vertex at {p:?}"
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

    /// The Line tool with its start at `A` and `R` hovered.
    fn line_from_a_with_r() -> World {
        let mut w = World::new(Tool::Line);
        w.click(A);
        w.hover(ON_R);
        w
    }
}

#[test]
fn a_hovered_edge_gives_parallel() {
    let mut w = World::line_from_a_with_r();
    w.hover(PAR + DVec3::new(-0.02, 0.06, 0.0));
    assert_eq!(w.hint().relation, Some(Relation::Parallel));
    assert_eq!(w.label(), "Parallel to Edge");
    assert!(shows_guide(&w.hint()));
    assert_on_line(w.hint().point, A, R[1] - R[0]);
    let end = w.hint().point;
    assert!(w.click(PAR + DVec3::new(-0.02, 0.06, 0.0)));
    w.assert_edge(A, end);
}

#[test]
fn a_hovered_edge_gives_perpendicular() {
    let mut w = World::line_from_a_with_r();
    w.expect(PERP, Some(Relation::Perpendicular));
    assert_eq!(w.label(), "Perpendicular to Edge");
    assert!(shows_guide(&w.hint()));
    assert_close(w.hint().point, PERP);
}

#[test]
fn the_middle_of_an_edge_picks_it_too() {
    let mut w = World::new(Tool::Line);
    w.click(A);
    w.hover((R[0] + R[1]) * 0.5);
    assert!(matches!(w.hint().snap, Snap::Midpoint(_)));
    w.expect(PAR, Some(Relation::Parallel));
}

#[test]
fn an_edge_hovered_before_the_first_click_is_not_kept() {
    let mut w = World::new(Tool::Line);
    w.hover(ON_R);
    w.click(A);
    w.expect(PAR, None);
}

#[test]
fn the_end_of_an_edge_does_not_pick_it() {
    let mut w = World::line_from_a_with_r();
    w.hover(S[1]);
    assert!(matches!(w.hint().snap, Snap::Endpoint(_)));
    w.expect(PAR, Some(Relation::Parallel));
}

#[test]
fn a_newly_hovered_edge_replaces_the_reference() {
    let mut w = World::line_from_a_with_r();
    w.hover(ON_S);
    w.expect(PAR, None);
    w.expect(A + DVec3::new(0.75, 1.0, 0.0), Some(Relation::Parallel));
    // One along an axis gives no lines of its own, and still replaces.
    w.hover(ON_T);
    w.expect(A + DVec3::new(0.75, 1.0, 0.0), None);
}

#[test]
fn a_line_that_crosses_an_edge_keeps_the_reference() {
    let mut w = World::line_from_a_with_r();
    w.hover(MEET);
    assert_eq!(w.hint().relation, Some(Relation::Parallel));
    assert!(matches!(w.hint().snap, Snap::OnEdge(_)));
    assert_eq!(w.label(), "On Edge, Parallel to Edge");
    assert_close(w.hint().point, MEET);
    w.expect(PAR, Some(Relation::Parallel));
}

#[test]
fn an_axis_that_crosses_an_edge_keeps_the_reference() {
    let mut w = World::line_from_a_with_r();
    w.hover(v(3.0, 1.0));
    assert_eq!(w.hint().axis, Some(0));
    assert!(matches!(w.hint().snap, Snap::OnEdge(_)));
    w.expect(PAR, Some(Relation::Parallel));
}

#[test]
fn shift_holds_parallel_while_a_third_line_sets_the_length() {
    let mut w = World::line_from_a_with_r();
    w.hover(PAR);
    w.move_with(PAR, SHIFT);
    w.move_with(ON_T, SHIFT);
    assert_close(w.hint().point, MEET);
    assert_eq!(w.hint().relation, Some(Relation::Parallel));
    assert_eq!(w.label(), "On Edge, Parallel to Edge");
    // Under a lock the edge pointed at does not become the reference.
    w.move_with(PAR, SHIFT);
    assert_eq!(w.hint().relation, Some(Relation::Parallel));
    assert!(w.click_with(ON_T, SHIFT));
    w.assert_edge(A, MEET);
}

#[test]
fn an_edge_that_a_locked_line_meets_does_not_replace_the_reference() {
    let mut w = World::line_from_a_with_r();
    // A free direction that reaches S.
    let free = A.lerp(v(2.3, -5.6), 0.5);
    w.expect(free, None);
    w.move_with(free, SHIFT);
    w.move_with(ON_S, SHIFT);
    assert!(matches!(w.hint().snap, Snap::OnEdge(_)), "{:?}", w.hint());
    assert_eq!(w.hint().relation, None);
    w.expect(PAR, Some(Relation::Parallel));
}

#[test]
fn releasing_shift_keeps_the_reference() {
    let mut w = World::line_from_a_with_r();
    w.hover(PAR);
    w.move_with(PAR, SHIFT);
    w.move_with(v(0.0, 5.0), SHIFT);
    assert_on_line(w.hint().point, A, R[1] - R[0]);
    w.expect(PERP, Some(Relation::Perpendicular));
}

#[test]
fn a_typed_length_runs_along_the_parallel() {
    let mut w = World::line_from_a_with_r();
    w.hover(PAR);
    assert!(w.editor.text("5"));
    assert!(w.key(EditKey::Enter));
    w.assert_edge(A, A + (R[1] - R[0]).normalize() * 5.0);
}

#[test]
fn placing_a_segment_drops_the_reference() {
    let mut w = World::line_from_a_with_r();
    assert!(w.click(PAR));
    // Square to R from the new start.
    w.expect(PAR + DVec3::new(1.0, -3.0, 0.0), None);
}

#[test]
fn escape_undo_and_a_tool_change_drop_the_reference() {
    let mut w = World::line_from_a_with_r();
    w.key(EditKey::Cancel);
    w.click(A);
    w.expect(PAR, None);

    let mut w = World::line_from_a_with_r();
    w.editor.set_tool(Tool::Select);
    w.editor.set_tool(Tool::Line);
    w.click(A);
    w.expect(PAR, None);

    let mut w = World::new(Tool::Line);
    w.click(v(-6.0, 4.0));
    assert!(w.click(v(-4.0, 5.0)));
    w.hover(ON_R);
    assert!(w.key(EditKey::Undo));
    w.click(A);
    w.expect(PAR, None);
}

#[test]
fn an_edge_inside_a_component_can_be_the_reference() {
    let mut w = World::new(Tool::Line);
    let mut log = ModelEdit::new();
    let def = w.model.add_definition(
        DefinitionInfo {
            name: "part".into(),
            group: false,
        },
        &mut log,
    );
    // Along (1, 2) in the world, from (4, -2).
    w.model
        .edit_geometry(BodyId::Definition(def), &mut log, |ctx, edit| {
            ctx.add_edge(v(0.0, 0.0), v(1.0, 2.0), edit).unwrap();
        })
        .unwrap();
    w.model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: def,
                transform: DMat4::from_translation(v(4.0, -2.0)),
                name: String::new(),
                material: None,
            },
            &mut log,
        )
        .unwrap();
    w.click(A);
    w.hover(v(4.75, -0.5));
    w.expect(A + DVec3::new(2.0, 4.0, 0.0), Some(Relation::Parallel));
}

/// A square to move, clear of the three edges, and the point on it that Move takes hold of.
const BOX: [DVec3; 4] = [v(-6.0, 0.0), v(-5.0, 0.0), v(-5.0, 1.0), v(-6.0, 1.0)];
const GRIP: DVec3 = v(-5.5, 0.5);

fn moving_with_r() -> World {
    let mut w = World::new(Tool::Move);
    let sides: Vec<_> = (0..4).map(|i| (BOX[i], BOX[(i + 1) % 4])).collect();
    w.draw(&sides);
    assert!(!w.click(GRIP));
    w.hover(ON_R);
    w
}

#[test]
fn move_offers_parallel_to_a_hovered_edge() {
    let mut w = moving_with_r();
    let to = GRIP + (R[1] - R[0]) * 1.5;
    w.expect(to, Some(Relation::Parallel));
    assert!(w.click(to));
    for corner in BOX {
        w.assert_vertex(corner + (to - GRIP));
    }
}

#[test]
fn move_offers_perpendicular_to_a_hovered_edge() {
    let mut w = moving_with_r();
    w.expect(
        GRIP + DVec3::new(1.0, -3.0, 0.0),
        Some(Relation::Perpendicular),
    );
}

#[test]
fn move_with_shift_holds_parallel_up_to_another_edge() {
    let mut w = moving_with_r();
    let par = GRIP + (R[1] - R[0]);
    w.hover(par);
    w.move_with(par, SHIFT);
    // Where the parallel through the grip meets T: x = 3.
    let meet = GRIP + (R[1] - R[0]) * (8.5 / 3.0);
    w.move_with(ON_T, SHIFT);
    assert_close(w.hint().point, meet);
    assert!(w.click_with(ON_T, SHIFT));
    for corner in BOX {
        w.assert_vertex(corner + (meet - GRIP));
    }
}

#[test]
fn a_finished_move_drops_the_reference() {
    let mut w = moving_with_r();
    assert!(w.click(v(-1.0, 4.5)));
    assert!(!w.click(A));
    w.expect(PAR, None);
}

#[test]
fn other_tools_are_not_given_a_reference() {
    let mut w = World::line_from_a_with_r();
    w.editor.set_tool(Tool::Rectangle);
    w.click(A);
    w.hover(ON_R);
    w.expect(PAR, None);
}

fn inference(snap: Snap, axis: Option<usize>, relation: Option<Relation>) -> Inference {
    // Built from a real answer, so that it compiles whatever fields `Inference` has.
    let mut w = World::new(Tool::Line);
    w.hover(v(-7.0, 6.0));
    let mut inference = w.hint();
    inference.snap = snap;
    inference.axis = axis;
    inference.relation = relation;
    inference
}

#[test]
fn labels_and_guide_lines() {
    for theme in [Theme::Light, Theme::Dark] {
        let parallel = hint_label(
            &inference(Snap::Along, None, Some(Relation::Parallel)),
            theme,
        );
        let square = hint_label(
            &inference(Snap::Along, None, Some(Relation::Perpendicular)),
            theme,
        );
        assert_eq!(parallel.text, "Parallel to Edge");
        assert_eq!(square.text, "Perpendicular to Edge");
        assert_eq!(parallel.color, [140, 90, 230]);
        assert_eq!(square.color, [140, 90, 230]);
    }
    assert!(shows_guide(&inference(Snap::Along, Some(0), None)));
    assert!(!shows_guide(&inference(Snap::Along, None, None)));
    assert!(!shows_guide(&inference(Snap::Ground, None, None)));
}
