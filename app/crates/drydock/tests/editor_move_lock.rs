// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Direction locks in Move (`docs/specs/m22-snap-move-lock.md`).

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::model::{
    BodyId, DefinitionInfo, Instance, InstanceId, Model, ModelEdit, UndoStack,
};
use drydock_kernel::tools::translate::MoveStage;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::topology::Context;
use drydock_kernel::units::Unit;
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

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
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

/// The unit square at x 1..2, y 0..1 on the ground.
const SQUARE: [DVec3; 4] = [
    DVec3::new(1.0, 0.0, 0.0),
    DVec3::new(2.0, 0.0, 0.0),
    DVec3::new(2.0, 1.0, 0.0),
    DVec3::new(1.0, 1.0, 0.0),
];

fn set_unit(model: &mut Model, unit: Unit) {
    model
        .set_length_format(
            drydock_kernel::units::LengthFormat::Decimal { unit, decimals: 2 },
            &mut ModelEdit::new(),
        )
        .unwrap();
}

fn assert_close(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a:?} is not {b:?}");
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
}

impl World {
    /// Top view, metres, the square drawn into the model, the Move tool with nothing
    /// selected (the first click picks what is under it).
    fn new() -> World {
        let mut w = World {
            model: Model::new(),
            editor: Editor::new(),
            view: view(),
        };
        set_unit(&mut w.model, Unit::Meter);
        let n = SQUARE.len();
        let segs: Vec<_> = (0..n).map(|i| (SQUARE[i], SQUARE[(i + 1) % n])).collect();
        let mut undo = UndoStack::new();
        let mut t = Target {
            model: &mut w.model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut t, &segs, "Draw").expect("draw");
        w.editor.set_tool(Tool::Move);
        w
    }

    /// A component holding one edge, turned 90 degrees about blue and opened: its own red
    /// axis points along green. In the world the edge runs from (1, 0, 0) to (3, 0, 0).
    fn rotated(tool: Tool) -> (World, InstanceId) {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        let def = model.add_definition(
            DefinitionInfo {
                name: "part".into(),
                group: false,
            },
            &mut log,
        );
        model
            .edit_geometry(BodyId::Definition(def), &mut log, |ctx, edit| {
                ctx.add_edge(v(0.0, -1.0, 0.0), v(0.0, -3.0, 0.0), edit)
                    .unwrap();
            })
            .unwrap();
        let inst = model
            .add_instance(
                BodyId::Root,
                Instance {
                    definition: def,
                    transform: DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2),
                    name: String::new(),
                    material: None,
                },
                &mut log,
            )
            .unwrap();
        set_unit(&mut model, Unit::Meter);
        let mut w = World {
            model,
            editor: Editor::new(),
            view: view(),
        };
        assert!(w.editor.open_instance(&w.model, inst));
        w.editor.set_tool(tool);
        (w, inst)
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

    fn move_to(&mut self, p: DVec3) {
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

    fn enter(&mut self, s: &str) -> bool {
        assert!(self.editor.text(s), "text {s:?} refused");
        self.key(EditKey::Enter)
    }

    fn stage(&self) -> MoveStage {
        self.editor.move_tool().expect("move tool").stage()
    }

    fn hint(&self) -> DVec3 {
        self.editor.hint().expect("hint").point
    }

    /// The From point, on the square's face.
    fn start(&mut self) {
        assert!(!self.click(v(1.5, 0.5, 0.0)));
        assert_eq!(self.stage(), MoveStage::To);
    }

    /// The root has exactly the square's corners moved by each of `by`.
    fn assert_squares(&self, by: &[DVec3]) {
        let got: Vec<DVec3> = self.ctx().vertices().map(|(_, p)| p.position).collect();
        assert_eq!(got.len(), 4 * by.len(), "{got:?}");
        for offset in by {
            for corner in SQUARE {
                let e = corner + *offset;
                assert!(
                    got.iter().any(|g| g.distance(e) < 1e-6),
                    "{e:?} missing from {got:?}"
                );
            }
        }
    }
}

#[test]
fn arrow_keys_lock_and_release_in_move() {
    let mut w = World::new();
    w.start();
    for (i, axis) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
        assert!(!w.key(EditKey::Lock(i)));
        assert_eq!(w.editor.lock(), Some(axis));
        w.key(EditKey::Lock(i));
        assert_eq!(w.editor.lock(), None);
    }
}

#[test]
fn an_arrow_lock_keeps_the_move_on_the_axis_and_the_click_releases_it() {
    let mut w = World::new();
    w.start();
    w.key(EditKey::Lock(0));
    w.move_to(v(4.5, 2.5, 0.0));
    assert_close(w.hint(), v(4.5, 0.5, 0.0));
    assert!(w.click(v(4.5, 2.5, 0.0)));
    w.assert_squares(&[v(3.0, 0.0, 0.0)]);
    assert_eq!(w.editor.lock(), None, "released by the click");
    assert_eq!(w.stage(), MoveStage::From);
}

#[test]
fn the_first_click_releases_a_lock_taken_before_it() {
    let mut w = World::new();
    w.key(EditKey::Lock(1));
    assert_eq!(w.editor.lock(), Some(DVec3::Y));
    w.start();
    assert_eq!(w.editor.lock(), None);
}

#[test]
fn shift_holds_the_axis_of_the_last_hint() {
    let mut w = World::new();
    w.start();
    w.move_to(v(4.5, 0.5, 0.0));
    assert_eq!(w.editor.hint().expect("hint").axis, Some(0));
    w.move_with(v(4.5, 2.5, 0.0), SHIFT);
    assert_eq!(w.editor.lock(), Some(DVec3::X));
    assert_close(w.hint(), v(4.5, 0.5, 0.0));
    w.move_with(v(5.5, 3.5, 0.0), SHIFT);
    assert_close(w.hint(), v(5.5, 0.5, 0.0));
    w.move_to(v(5.5, 3.5, 0.0));
    assert_eq!(w.editor.lock(), None, "released with the key");
    assert_close(w.hint(), v(5.5, 3.5, 0.0));
}

#[test]
fn shift_holds_an_off_axis_direction_through_the_click() {
    let mut w = World::new();
    w.start();
    w.move_to(v(3.5, 1.5, 0.0));
    assert_eq!(w.editor.hint().expect("hint").axis, None);
    w.move_with(v(6.5, 0.5, 0.0), SHIFT);
    let direction = v(2.0, 1.0, 0.0).normalize();
    let lock = w.editor.lock().expect("locked");
    assert!(lock.distance(direction) < 1e-6, "{lock:?}");
    assert!(w.click_with(v(6.5, 0.5, 0.0), SHIFT));
    assert_eq!(w.editor.lock(), None);
    // The cursor, (5, 0) from the start point, projected on the held line.
    w.assert_squares(&[direction * direction.dot(v(5.0, 0.0, 0.0))]);
}

#[test]
fn shift_without_a_start_point_does_not_lock() {
    let mut w = World::new();
    w.move_to(v(3.5, 0.0, 0.0));
    w.move_with(v(3.5, 2.0, 0.0), SHIFT);
    assert_eq!(w.editor.lock(), None);
}

#[test]
fn an_arrow_wins_over_shift() {
    let mut w = World::new();
    w.start();
    w.move_to(v(4.5, 0.5, 0.0));
    w.move_with(v(4.5, 2.5, 0.0), SHIFT);
    assert_eq!(w.editor.lock(), Some(DVec3::X));
    w.key(EditKey::Lock(1));
    assert_eq!(w.editor.lock(), Some(DVec3::Y));
    w.move_with(v(4.5, 2.5, 0.0), SHIFT);
    assert_close(w.hint(), v(1.5, 2.5, 0.0));
    w.key(EditKey::Lock(1));
    assert_eq!(w.editor.lock(), Some(DVec3::X), "Shift is still held");
}

#[test]
fn a_typed_distance_goes_along_the_lock() {
    for (text, moved) in [("2", 2.0), ("-2", -2.0)] {
        let mut w = World::new();
        w.start();
        w.key(EditKey::Lock(0));
        w.move_to(v(4.5, 2.5, 0.0));
        assert!(w.enter(text));
        w.assert_squares(&[v(moved, 0.0, 0.0)]);
        assert_eq!(w.editor.lock(), None, "released by the typed distance");
    }
}

#[test]
fn a_refused_distance_keeps_the_lock() {
    let mut w = World::new();
    w.start();
    w.key(EditKey::Lock(0));
    w.move_to(v(4.5, 2.5, 0.0));
    assert!(!w.enter("1/0"));
    assert_eq!(w.editor.lock(), Some(DVec3::X));
    assert_eq!(w.stage(), MoveStage::To);
}

#[test]
fn a_copy_follows_the_lock_and_releases_it() {
    let mut w = World::new();
    w.editor.set_move_copy(true);
    w.start();
    w.key(EditKey::Lock(0));
    assert!(w.click(v(4.5, 2.5, 0.0)));
    w.assert_squares(&[DVec3::ZERO, v(3.0, 0.0, 0.0)]);
    assert_eq!(w.editor.lock(), None);
}

#[test]
fn a_typed_copy_follows_the_lock_and_releases_it() {
    let mut w = World::new();
    w.editor.set_move_copy(true);
    w.start();
    w.key(EditKey::Lock(0));
    w.move_to(v(4.5, 2.5, 0.0));
    assert!(w.enter("2"));
    w.assert_squares(&[DVec3::ZERO, v(2.0, 0.0, 0.0)]);
    assert_eq!(w.editor.lock(), None);
}

#[test]
fn cancel_releases_the_lock() {
    let mut w = World::new();
    w.start();
    w.key(EditKey::Lock(0));
    w.key(EditKey::Cancel);
    assert_eq!(w.editor.lock(), None);
    assert_eq!(w.stage(), MoveStage::From);
}

// ---------------------------------------------------------------- a rotated component

#[test]
fn in_a_rotated_component_an_arrow_locks_the_axis_shown() {
    for tool in [Tool::Move, Tool::Line] {
        let (mut w, _) = World::rotated(tool);
        // The component's own red runs along the world's green, its green against red.
        for (i, axis) in [DVec3::Y, DVec3::X, DVec3::Z].into_iter().enumerate() {
            w.key(EditKey::Lock(i));
            let lock = w.editor.lock().expect("locked");
            assert!(lock.cross(axis).length() < 1e-6, "{tool:?}: {lock:?}");
            w.key(EditKey::Lock(i));
        }
        // From the edge's end, the component's red stays red.
        w.click(v(1.0, 0.0, 0.0));
        w.key(EditKey::Lock(0));
        w.move_to(v(4.0, 2.0, 0.0));
        assert_close(w.hint(), v(1.0, 2.0, 0.0));
    }
}

#[test]
fn in_a_rotated_component_shift_holds_the_axis_shown() {
    for tool in [Tool::Move, Tool::Line] {
        let (mut w, _) = World::rotated(tool);
        w.click(v(1.0, 0.0, 0.0));
        w.move_to(v(5.0, 0.0, 0.0));
        assert_eq!(w.editor.hint().expect("hint").axis, Some(1), "{tool:?}");
        w.move_with(v(5.0, 2.0, 0.0), SHIFT);
        let lock = w.editor.lock().expect("locked");
        assert!(lock.cross(DVec3::X).length() < 1e-6, "{tool:?}: {lock:?}");
        assert_close(w.hint(), v(5.0, 0.0, 0.0));
    }
}
