// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Inside an open component the axes are the component's own, as drawn
//! (`docs/specs/m23-open-component-axes.md`).

use drydock::editor::*;
use drydock::input::{EditKey, Modifiers, Tool};
use drydock::overlay::{self, Primitive, Style};
use drydock_kernel::infer::{Relation, Snap};
use drydock_kernel::model::{BodyId, DefinitionInfo, Instance, Model, ModelEdit};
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

const TOOLS: [Tool; 2] = [Tool::Line, Tool::Move];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// The edge the anchor is taken from, clear of the positive red and green directions.
const BASE: (DVec3, DVec3) = (DVec3::ZERO, DVec3::new(-2.0, -3.0, 0.0));
/// An edge whose first end is the From Point.
const POINT: (DVec3, DVec3) = (DVec3::new(4.0, 3.0, 0.0), DVec3::new(5.0, 5.0, 0.0));
/// A reference edge, slanted to the component's axes.
const SLANT: (DVec3, DVec3) = (DVec3::new(1.0, -3.0, 0.0), DVec3::new(3.0, -1.0, 0.0));

fn turned() -> DMat4 {
    DMat4::from_rotation_z(30f64.to_radians())
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
    transform: DMat4,
}

impl World {
    /// Metres; a component holding `edges`, placed by `transform` and opened, with `tool`
    /// active. Every point given to the methods is in the component's own coordinates.
    fn new(tool: Tool, transform: DMat4, edges: &[(DVec3, DVec3)], side: StandardView) -> World {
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
                for &(a, b) in edges {
                    ctx.add_edge(a, b, edit).unwrap();
                }
            })
            .unwrap();
        let inst = model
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
            .unwrap();
        model
            .set_length_format(
                LengthFormat::Decimal {
                    unit: Unit::Meter,
                    decimals: 2,
                },
                &mut ModelEdit::new(),
            )
            .unwrap();
        let mut camera = Camera::default();
        camera.set_standard_view(side);
        camera.projection = Projection::Parallel;
        camera.zoom_extents(
            &Bounds {
                min: DVec3::splat(-8.0),
                max: DVec3::splat(8.0),
            },
            800.0 / 600.0,
        );
        let mut w = World {
            model,
            editor: Editor::new(),
            view: Viewport {
                camera,
                size_px: (800.0, 600.0),
            },
            transform,
        };
        assert!(w.editor.open_instance(&w.model, inst));
        w.editor.set_tool(tool);
        w
    }

    /// Top view of a component turned 30 degrees about blue.
    fn turned(tool: Tool) -> World {
        World::new(tool, turned(), &[BASE, POINT], StandardView::Top)
    }

    fn at(&self, p: DVec3) -> DVec3 {
        self.transform.transform_point3(p)
    }

    /// The unit direction of axis `i` as the viewport draws it in the open component.
    fn drawn(&self, i: usize) -> DVec3 {
        overlay::axes(self.transform, 1.0)
            .into_iter()
            .find_map(|p| match p {
                Primitive::Line {
                    a,
                    b,
                    style:
                        Style::Axis {
                            axis,
                            positive: true,
                        },
                } if axis == i => Some((b - a).normalize()),
                _ => None,
            })
            .expect("axis drawn")
    }

    fn px(&self, p: DVec3) -> DVec2 {
        self.view.project(self.at(p)).expect("visible")
    }

    fn move_with(&mut self, p: DVec3, mods: Modifiers) {
        let c = self.px(p);
        self.editor
            .pointer_move(&mut self.model, &self.view, c, mods);
    }

    fn hover(&mut self, p: DVec3) {
        self.move_with(p, NONE);
    }

    fn click(&mut self, p: DVec3) {
        self.hover(p);
        let c = self.px(p);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1);
    }

    fn key(&mut self, key: EditKey) {
        self.editor.key(key, &mut self.model);
    }

    #[track_caller]
    fn assert_point(&self, p: DVec3) {
        let got = self.editor.hint().expect("hint").point;
        let want = self.at(p);
        assert!(got.distance(want) < 1e-6, "{got:?} is not {want:?}");
    }

    #[track_caller]
    fn assert_axis(&self, i: usize) {
        let hint = self.editor.hint().expect("hint");
        assert_eq!(hint.axis, Some(i), "{hint:?}");
    }

    /// The locked direction lies along drawn axis `i`, either way round.
    #[track_caller]
    fn assert_lock(&self, i: usize) {
        let lock = self.editor.lock().expect("locked");
        assert_along(lock, self.drawn(i));
    }
}

#[track_caller]
fn assert_along(a: DVec3, b: DVec3) {
    let off = a.normalize().cross(b.normalize()).length();
    assert!(off < 1e-6, "{a:?} is not along {b:?}");
}

#[test]
fn a_turned_components_hints_name_the_drawn_axes() {
    for tool in TOOLS {
        let mut w = World::turned(tool);
        w.click(BASE.0);
        for (i, p) in [v(3.0, 0.0, 0.0), v(0.0, 3.0, 0.0)].into_iter().enumerate() {
            w.hover(p);
            w.assert_axis(i);
            w.assert_point(p);
            let from = w.at(BASE.0);
            assert_along(w.editor.hint().unwrap().point - from, w.drawn(i));
        }
    }
}

#[test]
fn a_turned_components_world_axis_is_no_axis() {
    for tool in TOOLS {
        let mut w = World::turned(tool);
        w.click(BASE.0);
        // Along the world's red from the anchor: 30 degrees off the component's.
        let c = w.view.project(v(3.0, 0.0, 0.0)).unwrap();
        w.editor.pointer_move(&mut w.model, &w.view, c, NONE);
        let hint = w.editor.hint().expect("hint");
        assert_eq!(hint.axis, None, "{tool:?}: {hint:?}");
    }
}

#[test]
fn an_arrow_locks_the_drawn_axis() {
    for tool in TOOLS {
        let mut w = World::turned(tool);
        for i in 0..3 {
            w.key(EditKey::Lock(i));
            w.assert_lock(i);
            w.key(EditKey::Lock(i));
        }
        w.click(BASE.0);
        for (i, on_line) in [v(3.0, 0.0, 0.0), v(0.0, 2.0, 0.0)].into_iter().enumerate() {
            w.key(EditKey::Lock(i));
            w.hover(v(3.0, 2.0, 0.0));
            w.assert_lock(i);
            w.assert_point(on_line);
            w.key(EditKey::Lock(i));
        }
    }
}

#[test]
fn shift_holds_the_drawn_axis() {
    for tool in TOOLS {
        let mut w = World::turned(tool);
        w.click(BASE.0);
        w.hover(v(3.0, 0.0, 0.0));
        w.assert_axis(0);
        w.move_with(v(2.0, 1.5, 0.0), SHIFT);
        w.assert_lock(0);
        w.assert_point(v(2.0, 0.0, 0.0));
    }
}

#[test]
fn from_point_lines_follow_the_drawn_axes() {
    for tool in TOOLS {
        let mut w = World::turned(tool);
        w.click(BASE.0);
        w.hover(POINT.0);
        // Below the point, along the component's green.
        let on_line = v(4.0, 1.5, 0.0);
        w.hover(on_line);
        let hint = w.editor.hint().expect("hint");
        assert_eq!(hint.from_point, Some(1), "{tool:?}: {hint:?}");
        w.assert_point(on_line);
        let [from, to] = w.editor.from_point_guide().expect("guide");
        assert!(from.distance(w.at(POINT.0)) < 1e-6, "{from:?}");
        assert_along(to - from, w.drawn(1));
        // Shift holds that line.
        w.move_with(v(5.0, 0.5, 0.0), SHIFT);
        w.assert_point(v(4.0, 0.5, 0.0));
    }
}

#[test]
fn a_moved_component_keeps_the_worlds_axes() {
    for tool in TOOLS {
        let moved = DMat4::from_translation(v(1.0, -1.0, 0.0));
        let mut w = World::new(tool, moved, &[BASE], StandardView::Top);
        w.click(BASE.0);
        w.hover(v(3.0, 0.0, 0.0));
        w.assert_axis(0);
        w.key(EditKey::Lock(1));
        w.hover(v(3.0, 2.0, 0.0));
        w.assert_point(v(0.0, 2.0, 0.0));
        assert_along(w.editor.lock().expect("locked"), DVec3::Y);
    }
}

/// A stretched parent over a turned child gives a sheared frame: its axes are drawn at
/// an angle that isn't a right one, and they are still the ones followed.
#[test]
fn a_skewed_components_axes_are_those_drawn() {
    let skewed = DMat4::from_scale(v(2.0, 1.0, 1.0)) * turned();
    for tool in TOOLS {
        let mut w = World::new(tool, skewed, &[BASE], StandardView::Top);
        w.click(BASE.0);
        for (i, p) in [v(2.0, 0.0, 0.0), v(0.0, 3.0, 0.0)].into_iter().enumerate() {
            w.hover(p);
            w.assert_axis(i);
            w.assert_point(p);
            w.key(EditKey::Lock(i));
            w.assert_lock(i);
            w.key(EditKey::Lock(i));
        }
    }
}

/// A typed distance along a lock is still measured in the component's own units.
#[test]
fn a_typed_distance_in_a_scaled_component_is_in_its_own_units() {
    let scaled = turned() * DMat4::from_scale(DVec3::splat(2.0));
    let mut w = World::new(Tool::Line, scaled, &[BASE], StandardView::Top);
    w.click(BASE.0);
    w.key(EditKey::Lock(0));
    w.hover(v(2.0, 1.0, 0.0));
    assert!(w.editor.text("1.5"));
    w.key(EditKey::Enter);
    let want = v(1.5, 0.0, 0.0);
    let (def, _) = w.model.definitions().next().expect("definition");
    let body = w.model.body(BodyId::Definition(def)).expect("body");
    assert!(
        body.geometry()
            .vertices()
            .any(|(_, p)| p.position.distance(want) < 1e-6),
        "no vertex at {want:?}"
    );
}

/// A component tilted about red: its own ground, not the world's, is where a point in
/// empty space lands.
#[test]
fn a_tilted_components_empty_space_is_on_its_own_ground() {
    let tilted = DMat4::from_rotation_x(30f64.to_radians());
    let mut w = World::new(Tool::Line, tilted, &[BASE], StandardView::Iso);
    let p = v(2.0, 2.0, 0.0);
    w.hover(p);
    assert_eq!(w.editor.hint().expect("hint").snap, Snap::Ground);
    w.assert_point(p);
}

#[test]
fn a_tilted_components_blue_is_the_one_drawn() {
    let tilted = DMat4::from_rotation_x(30f64.to_radians());
    for tool in TOOLS {
        let mut w = World::new(tool, tilted, &[BASE], StandardView::Iso);
        w.click(BASE.0);
        w.key(EditKey::Lock(2));
        w.hover(v(0.0, 0.0, 2.0));
        w.assert_lock(2);
        w.assert_axis(2);
        w.assert_point(v(0.0, 0.0, 2.0));
    }
}

/// With no face to lie in, "perpendicular" is level with the component's own red and
/// green, and still a right angle in the world.
#[test]
fn perpendicular_in_a_tilted_component_is_level_with_its_own_ground() {
    let tilted = DMat4::from_rotation_x(30f64.to_radians());
    let mut w = World::new(Tool::Line, tilted, &[BASE, SLANT], StandardView::Iso);
    w.click(BASE.0);
    w.hover(SLANT.0.lerp(SLANT.1, 0.3));
    let p = v(-2.0, 2.0, 0.0);
    w.hover(p);
    let hint = w.editor.hint().expect("hint");
    assert_eq!(hint.relation, Some(Relation::Perpendicular), "{hint:?}");
    w.assert_point(p);
    let edge = w.at(SLANT.1) - w.at(SLANT.0);
    let line = hint.point - w.at(BASE.0);
    assert!(edge.normalize().dot(line.normalize()).abs() < 1e-9);
}
