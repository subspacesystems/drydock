// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Extrude stops level with what its hint names (`docs/specs/m23-extrude-snap.md`).

use drydock::editor::*;
use drydock::hints::{hint_label, shows_label};
use drydock::input::{Modifiers, Tool};
use drydock::look::Theme;
use drydock_kernel::editpath::EditPath;
use drydock_kernel::infer::{Snap, face_normal_in};
use drydock_kernel::model::{
    BodyId, DefinitionInfo, Instance, InstanceId, Model, ModelEdit, UndoStack,
};
use drydock_kernel::pushpull::push_pull;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};
const THICK: f64 = 0.15;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn view(side: StandardView) -> Viewport {
    let mut camera = Camera::default();
    camera.set_standard_view(side);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::splat(-3.0),
            max: DVec3::splat(3.0),
        },
        1600.0 / 1200.0,
    );
    Viewport {
        camera,
        size_px: (1600.0, 1200.0),
    }
}

/// A rectangle with corners `a`, `b`, `c`, `d` in `body`.
fn outline(model: &mut Model, body: BodyId, p: [DVec3; 4]) {
    let segs: Vec<_> = (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect();
    let mut undo = UndoStack::new();
    let mut t = Target {
        model,
        body,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut t, &segs, "Rectangle").expect("rectangle");
}

/// A rectangle in the upright plane at `y`.
fn upright(y: f64, x: [f64; 2], z: [f64; 2]) -> [DVec3; 4] {
    [
        v(x[0], y, z[0]),
        v(x[1], y, z[0]),
        v(x[1], y, z[1]),
        v(x[0], y, z[1]),
    ]
}

/// A wall 0.15 m thick (x -2..2, y 0..0.15, z 0..2) with a window outline (x -0.5..0.5,
/// z 0.5..1.5) on its front face, y = 0.
fn wall(model: &mut Model, body: BodyId) {
    outline(model, body, upright(0.0, [-2.0, 2.0], [0.0, 2.0]));
    let ctx = model.body(body).unwrap().geometry();
    let (face, _) = ctx.faces().next().expect("face");
    let along = ctx.face_plane(face).unwrap().normal.y.signum();
    let mut undo = UndoStack::new();
    push_pull(model, body, face, THICK * along, &mut undo, "Wall").expect("wall");
    outline(model, body, upright(0.0, [-0.5, 0.5], [0.5, 1.5]));
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
    /// Where the open body is in the world; points are given in its coordinates.
    transform: DMat4,
}

impl World {
    fn empty() -> World {
        let mut model = Model::new();
        model
            .set_length_format(
                LengthFormat::Decimal {
                    unit: Unit::Meter,
                    decimals: 2,
                },
                &mut ModelEdit::new(),
            )
            .unwrap();
        let mut editor = Editor::new();
        editor.set_tool(Tool::PushPull);
        World {
            model,
            editor,
            view: view(StandardView::Iso),
            transform: DMat4::IDENTITY,
        }
    }

    fn with_wall() -> World {
        let mut w = World::empty();
        wall(&mut w.model, BodyId::Root);
        w
    }

    fn px(&self, p: DVec3) -> DVec2 {
        self.view
            .project(self.transform.transform_point3(p))
            .expect("visible")
    }

    fn move_to(&mut self, p: DVec3) {
        let c = self.px(p);
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
    }

    fn click(&mut self, p: DVec3) -> bool {
        self.move_to(p);
        let c = self.px(p);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1)
    }

    /// Starts pushing the window face.
    fn start(&mut self) {
        self.click(v(0.2, 0.0, 0.8));
        assert_eq!(self.editor.pushpull_distance(), Some(0.0));
    }

    fn distance(&self) -> f64 {
        self.editor.pushpull_distance().expect("pushing")
    }

    fn snap(&self) -> Snap {
        self.editor.hint().expect("a marker").snap
    }

    /// The marker is on the moved face and the guide runs from it to `to`.
    fn assert_guide(&self, to: DVec3) {
        let hint = self.editor.hint().expect("a marker");
        let [from, end] = self.editor.pushpull_guide().expect("a guide");
        assert!(from.distance(hint.point) < 1e-6, "{from} {}", hint.point);
        let to = self.transform.transform_point3(to);
        assert!(end.distance(to) < 1e-6, "{end} != {to}");
    }

    fn assert_free(&self) {
        let hint = self.editor.hint().expect("a marker");
        assert_eq!(hint.snap, Snap::Along, "{hint:?}");
        assert_eq!(hint.axis, None, "{hint:?}");
        assert!(!shows_label(&hint, true), "{hint:?}");
        assert_eq!(self.editor.pushpull_guide(), None);
    }
}

fn assert_near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn the_far_top_edge_gives_exactly_the_thickness() {
    let mut w = World::with_wall();
    w.start();
    let on_edge = v(1.3, THICK, 2.0);
    w.move_to(on_edge);
    assert!(matches!(w.snap(), Snap::OnEdge(_)), "{:?}", w.snap());
    assert_near(w.distance(), -THICK);
    let hint = w.editor.hint().unwrap();
    assert!(shows_label(&hint, true));
    assert_eq!(hint_label(&hint, Theme::Light).text, "On Edge");
    let [_, end] = w.editor.pushpull_guide().expect("a guide");
    assert!(end.distance(on_edge) < 0.05, "{end}");
    w.assert_guide(end);
}

#[test]
fn a_far_corner_gives_exactly_the_thickness() {
    let mut w = World::with_wall();
    w.start();
    w.move_to(v(2.0, THICK, 2.0));
    assert!(matches!(w.snap(), Snap::Endpoint(_)), "{:?}", w.snap());
    assert_near(w.distance(), -THICK);
    w.assert_guide(v(2.0, THICK, 2.0));
}

#[test]
fn the_parallel_far_face_gives_exactly_the_thickness() {
    let mut w = World::with_wall();
    w.start();
    w.view = view(StandardView::Back);
    let on_face = v(1.2, THICK, 1.3);
    w.move_to(on_face);
    assert!(matches!(w.snap(), Snap::OnFace(_)), "{:?}", w.snap());
    assert_near(w.distance(), -THICK);
    w.assert_guide(on_face);
}

#[test]
fn the_cursor_on_the_same_wall_drags_freely() {
    let mut w = World::with_wall();
    w.start();
    // The wall around the window, the window itself and an edge of each.
    for p in [
        v(-1.3, 0.0, 1.2),
        v(0.1, 0.0, 1.1),
        v(0.5, 0.0, 1.35),
        v(1.3, 0.0, 2.0),
    ] {
        w.move_to(p);
        w.assert_free();
    }
}

#[test]
fn another_face_and_the_ground_drag_freely() {
    let mut w = World::with_wall();
    w.start();
    // The top of the wall, across the push; then empty space over the ground.
    for p in [v(-1.3, 0.07, 2.0), v(2.6, -1.0, 0.4)] {
        w.move_to(p);
        w.assert_free();
    }
}

#[test]
fn pulling_a_top_up_against_the_ground_keeps_dragging() {
    let mut w = World::empty();
    let p = [
        v(0.0, 0.0, 0.0),
        v(1.0, 0.0, 0.0),
        v(1.0, 1.0, 0.0),
        v(0.0, 1.0, 0.0),
    ];
    outline(&mut w.model, BodyId::Root, p);
    let (face, _) = w.model.root().geometry().faces().next().unwrap();
    let up = w.model.root().geometry().face_plane(face).unwrap().normal.z;
    let mut undo = UndoStack::new();
    push_pull(
        &mut w.model,
        BodyId::Root,
        face,
        up.signum(),
        &mut undo,
        "Box",
    )
    .unwrap();
    w.click(v(0.4, 0.4, 1.0));
    w.move_to(v(0.4, 0.4, 2.0));
    assert!(w.distance() > 0.5, "{}", w.distance());
    w.assert_free();
}

#[test]
fn a_click_ends_the_push_at_the_snapped_distance() {
    let mut w = World::empty();
    // A 2 m box 1 m high beside a 0.3 m high one: pull the low top level with the high one.
    for (x, h) in [(0.0, 0.3), (2.0, 1.0)] {
        let p = [
            v(x, 0.0, 0.0),
            v(x + 1.0, 0.0, 0.0),
            v(x + 1.0, 1.0, 0.0),
            v(x, 1.0, 0.0),
        ];
        outline(&mut w.model, BodyId::Root, p);
        let ctx = w.model.root().geometry();
        let (face, up) = ctx
            .faces()
            .find(|(_, f)| {
                ctx.loop_points(&f.outer)
                    .iter()
                    .all(|q| q.z.abs() < 1e-9 && q.x >= x - 1e-9)
            })
            .map(|(id, _)| (id, ctx.face_plane(id).unwrap().normal.z.signum()))
            .unwrap();
        let mut undo = UndoStack::new();
        push_pull(&mut w.model, BodyId::Root, face, h * up, &mut undo, "Box").unwrap();
    }
    w.click(v(0.5, 0.5, 0.3));
    let target = v(2.6, 0.6, 1.0);
    w.move_to(target);
    assert!(matches!(w.snap(), Snap::OnFace(_)), "{:?}", w.snap());
    assert_near(w.distance(), 0.7);
    assert!(w.click(target));
    assert_eq!(w.editor.pushpull_distance(), None);
    assert_eq!(w.editor.pushpull_guide(), None);
    let top = w
        .model
        .root()
        .geometry()
        .vertices()
        .filter(|(_, q)| q.position.x < 1.5)
        .map(|(_, q)| q.position.z)
        .fold(0.0, f64::max);
    assert_near(top, 1.0);
}

/// A component turned 30 degrees about blue, holding `fill`'s geometry.
fn component(w: &mut World, fill: fn(&mut Model, BodyId)) -> InstanceId {
    let mut log = ModelEdit::new();
    let def = w.model.add_definition(
        DefinitionInfo {
            name: "part".into(),
            group: false,
        },
        &mut log,
    );
    fill(&mut w.model, BodyId::Definition(def));
    w.model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: def,
                transform: DMat4::from_rotation_z(30f64.to_radians()),
                name: String::new(),
                material: None,
            },
            &mut log,
        )
        .unwrap()
}

#[test]
fn inside_a_turned_component() {
    let mut w = World::empty();
    let inst = component(&mut w, wall);
    w.transform = DMat4::from_rotation_z(30f64.to_radians());
    assert!(w.editor.open_instance(&w.model, inst));
    w.editor.set_tool(Tool::PushPull);
    w.start();
    w.move_to(v(1.3, THICK, 2.0));
    assert!(matches!(w.snap(), Snap::OnEdge(_)), "{:?}", w.snap());
    assert_near(w.distance(), -THICK);
    w.move_to(v(-1.3, 0.0, 1.2));
    w.assert_free();
}

#[test]
fn a_parallel_face_inside_a_component_sets_the_distance() {
    // The window is in the open body; the face it snaps to is inside a component, whose
    // own face ids mean nothing in the open body.
    fn panel(model: &mut Model, body: BodyId) {
        outline(model, body, upright(0.6, [0.8, 1.8], [2.2, 2.8]));
    }
    let mut w = World::with_wall();
    component(&mut w, panel);
    let turn = DMat4::from_rotation_z(30f64.to_radians());
    w.start();
    // Turned, the panel is not parallel to the wall: free.
    w.view = view(StandardView::Front);
    w.move_to(turn.transform_point3(v(1.3, 0.6, 2.5)));
    w.assert_free();

    let mut w = World::with_wall();
    let mut log = ModelEdit::new();
    let def = w.model.add_definition(
        DefinitionInfo {
            name: "panel".into(),
            group: false,
        },
        &mut log,
    );
    panel(&mut w.model, BodyId::Definition(def));
    w.model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: def,
                transform: DMat4::from_translation(v(0.0, -0.2, 0.0)),
                name: String::new(),
                material: None,
            },
            &mut log,
        )
        .unwrap();
    w.start();
    w.view = view(StandardView::Front);
    w.move_to(v(1.3, 0.4, 2.5));
    assert!(matches!(w.snap(), Snap::OnFace(_)), "{:?}", w.snap());
    assert_near(w.distance(), -0.4);
}

#[test]
fn face_normal_in_reads_faces_inside_components() {
    let mut w = World::empty();
    component(&mut w, |model, body| {
        outline(model, body, upright(0.0, [-1.0, 1.0], [0.0, 2.0]));
    });
    let turn = DMat4::from_rotation_z(30f64.to_radians());
    let out = turn.transform_vector3(v(0.0, -1.0, 0.0));
    let on = turn.transform_point3(v(0.3, 0.0, 1.0));
    let n =
        face_normal_in(&w.model, &EditPath::default(), true, on + out * 3.0, -out).expect("a face");
    assert_near(n.length(), 1.0);
    assert_near(n.dot(out).abs(), 1.0);
    let miss = face_normal_in(&w.model, &EditPath::default(), true, on + out * 3.0, out);
    assert_eq!(miss, None);
}
