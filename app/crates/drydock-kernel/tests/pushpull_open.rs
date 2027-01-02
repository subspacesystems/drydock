// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! An extrude whose side lies in a face that fronts the other way opens that side
//! (`docs/specs/m23-extrude-open-side.md`).

use drydock_kernel::model::*;
use drydock_kernel::pushpull::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::topology::*;
use drydock_kernel::units::Unit;
use glam::DVec3;

mod pushpull_common;
use pushpull_common::{ctx, mesh, normal, v, volume};
mod pushpull_meet_common;
use pushpull_meet_common::*;

const X: DVec3 = DVec3::X;
const Y: DVec3 = DVec3::Y;
const Z: DVec3 = DVec3::Z;

fn paint(model: &mut Model, f: FaceId, front: u64) {
    while model.materials().count() < 4 {
        let n = model.materials().count();
        let material = Material::new(&format!("m{n}"), [1.0; 4]);
        model.add_material(material, &mut ModelEdit::new());
    }
    let m = FaceMaterials {
        front: Some(MaterialId(front)),
        ..FaceMaterials::default()
    };
    model
        .set_face_materials(BodyId::Root, f, m, &mut ModelEdit::new())
        .unwrap();
}

fn front(model: &Model, f: FaceId) -> Option<MaterialId> {
    model.root().face_materials(f).front
}

fn solid(model: &Model) {
    let c = ctx(model);
    check_solid(c).unwrap();
    assert_eq!(seams(c), [], "seams are left");
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

/// No face at `p`, whichever way it fronts along `n`.
fn open_at(model: &Model, p: DVec3, n: DVec3) {
    assert_eq!(faces_at(model, p, n), [], "a face at {p}");
    assert_eq!(faces_at(model, p, -n), [], "a backwards face at {p}");
}

const WALL: f64 = 4.0 * 0.15 * 2.5;

/// A wall 4 long, 0.15 thick and 2.5 high; its outside fronts -y. Bottom, top, outside, inside,
/// left end, right end.
fn wall(model: &mut Model) -> [FaceId; 6] {
    block(model, DVec3::ZERO, v(4.0, 0.15, 2.5), |p| p)
}

/// Draw the rectangle `x`, `z` on the wall's outside and push it in by `d`.
fn cut(
    model: &mut Model,
    x: [f64; 2],
    z: [f64; 2],
    d: f64,
) -> Result<(FaceId, PushPulled), PushPullError> {
    let corner = |i: usize, k: usize| v(x[i], 0.0, z[k]);
    outline(
        model,
        &[corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)],
    );
    let f = face_at(model, (corner(0, 0) + corner(1, 1)) / 2.0, -Y);
    push(model, f, -d).map(|r| (f, r))
}

// -- notches, doorways and corners ------------------------------------------------------------

#[test]
fn a_notch_is_open_at_the_top() {
    let mut model = Model::new();
    let w = wall(&mut model);
    paint(&mut model, w[1], 2);
    let (pushed, r) = cut(&mut model, [1.0, 1.8], [2.1, 2.5], 0.05).unwrap();
    solid(&model);
    near(volume(ctx(&model)), WALL - 0.8 * 0.4 * 0.05);
    open_at(&model, v(1.4, 0.02, 2.5), Z);
    // The rest of the top is the same face with its paint.
    assert_eq!(face_at(&model, v(1.4, 0.1, 2.5), Z), w[1]);
    assert_eq!(front(&model, w[1]), Some(MaterialId(2)));
    assert!(!edge_through(ctx(&model), v(1.4, 0.0, 2.5)));
    // The wall's six, the notch's back and its three other sides.
    assert_eq!(ctx(&model).face_count(), 10);
    assert_eq!(face_at(&model, v(1.4, 0.05, 2.3), -Y), r.cap);
    assert!(ctx(&model).face(pushed).is_none());
    // One entry for each side; the open one is the face it was taken out of.
    assert_eq!(r.sides.len(), 4);
    assert_eq!(r.sides.iter().filter(|s| **s == w[1]).count(), 1);
    assert!(r.base.is_none());
}

#[test]
fn a_notch_all_the_way_through() {
    let mut model = Model::new();
    let w = wall(&mut model);
    paint(&mut model, w[1], 2);
    let (_, r) = cut(&mut model, [1.0, 1.8], [2.1, 2.5], 0.15).unwrap();
    solid(&model);
    near(volume(ctx(&model)), WALL - 0.8 * 0.4 * 0.15);
    open_at(&model, v(1.4, 0.07, 2.5), Z);
    open_at(&model, v(1.4, 0.0, 2.3), Y);
    open_at(&model, v(1.4, 0.15, 2.3), Y);
    // The inside is cut from its edge, not given a hole.
    assert_eq!(r.cap, w[3]);
    assert!(ctx(&model).face(w[3]).unwrap().inner.is_empty());
    // The top is in two parts, both painted.
    let (a, b) = (
        face_at(&model, v(0.5, 0.07, 2.5), Z),
        face_at(&model, v(3.0, 0.07, 2.5), Z),
    );
    assert_ne!(a, b);
    assert!(a == w[1] || b == w[1]);
    for f in [a, b] {
        assert_eq!(front(&model, f), Some(MaterialId(2)));
    }
    assert_eq!(ctx(&model).face_count(), 10);
}

#[test]
fn a_full_height_recess_is_open_at_both_ends() {
    let mut model = Model::new();
    wall(&mut model);
    cut(&mut model, [1.0, 1.8], [0.0, 2.5], 0.05).unwrap();
    solid(&model);
    near(volume(ctx(&model)), WALL - 0.8 * 2.5 * 0.05);
    for z in [0.0, 2.5] {
        open_at(&model, v(1.4, 0.02, z), Z);
    }
    // The outside is in two parts.
    assert_eq!(ctx(&model).face_count(), 10);
}

#[test]
fn a_full_height_doorway_leaves_two_walls() {
    for d in [0.15, 0.15 - 4e-6, 0.15 + 4e-6] {
        let mut model = Model::new();
        wall(&mut model);
        cut(&mut model, [1.0, 1.8], [0.0, 2.5], d).unwrap();
        solid(&model);
        let c = ctx(&model);
        assert!((volume(c) - 3.2 * 0.15 * 2.5).abs() < 1e-4);
        // Two plain boxes that share nothing.
        assert_eq!(c.face_count(), 12);
        assert_eq!(c.edges().count(), 24);
        assert_eq!(c.vertices().count(), 16);
        for (x, n) in [(1.0, X), (1.8, -X)] {
            face_at(&model, v(x, 0.07, 1.0), n);
        }
        for z in [0.0, 2.5] {
            open_at(&model, v(1.4, 0.07, z), Z);
        }
    }
}

/// Four walls 0.15 thick and 2.5 high around a room, 4 by 3 outside. Volume 5.025.
fn room() -> Model {
    let mut model = Model::new();
    outline(
        &mut model,
        &[
            v(0.0, 0.0, 0.0),
            v(4.0, 0.0, 0.0),
            v(4.0, 3.0, 0.0),
            v(0.0, 3.0, 0.0),
        ],
    );
    outline(
        &mut model,
        &[
            v(0.15, 0.15, 0.0),
            v(3.85, 0.15, 0.0),
            v(3.85, 2.85, 0.0),
            v(0.15, 2.85, 0.0),
        ],
    );
    let c = ctx(&model);
    let ring = c.faces().find(|(_, f)| !f.inner.is_empty()).unwrap().0;
    let floor = c.faces().find(|(f, _)| *f != ring).unwrap().0;
    let up = normal(c, ring).z * 2.5;
    model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), |c, log| {
            c.delete_face(floor, log).unwrap();
        })
        .unwrap();
    push(&mut model, ring, up).unwrap();
    solid(&model);
    near(volume(ctx(&model)), 5.025);
    model
}

#[test]
fn a_full_height_doorway_in_a_room() {
    let mut model = room();
    cut(&mut model, [1.0, 1.8], [0.0, 2.5], 0.15).unwrap();
    solid(&model);
    near(volume(ctx(&model)), 5.025 - 0.8 * 0.15 * 2.5);
    // The ring around the room is open now: its top is one face with no hole.
    let top = face_at(&model, v(0.5, 0.07, 2.5), Z);
    assert_eq!(face_at(&model, v(3.0, 0.07, 2.5), Z), top);
    assert!(ctx(&model).face(top).unwrap().inner.is_empty());
    // Outside 4 and 1 more, inside 4 and 1 more, two jambs, top and bottom.
    assert_eq!(ctx(&model).face_count(), 14);
}

#[test]
fn a_cut_at_the_corner_opens_two_sides() {
    for d in [0.05, 0.15] {
        let mut model = Model::new();
        wall(&mut model);
        cut(&mut model, [3.0, 4.0], [2.0, 2.5], d).unwrap();
        solid(&model);
        near(volume(ctx(&model)), WALL - 0.5 * d);
        open_at(&model, v(3.5, 0.02, 2.5), Z);
        open_at(&model, v(4.0, 0.02, 2.2), X);
        // The wall's six, two sides, and the cut's back if it has one.
        let back = usize::from(d < 0.1);
        assert_eq!(ctx(&model).face_count(), 8 + back);
    }
}

#[test]
fn an_outline_that_meets_the_top_twice() {
    // A U: two slots from the top, joined below.
    let mut model = Model::new();
    let w = wall(&mut model);
    let u = [
        v(1.0, 0.0, 2.5),
        v(1.0, 0.0, 1.0),
        v(2.5, 0.0, 1.0),
        v(2.5, 0.0, 2.5),
        v(2.0, 0.0, 2.5),
        v(2.0, 0.0, 1.5),
        v(1.5, 0.0, 1.5),
        v(1.5, 0.0, 2.5),
    ];
    // Drawn without the two lines along the top, which are there already.
    outline(&mut model, &u);
    let f = face_at(&model, v(1.2, 0.0, 1.2), -Y);
    let r = push(&mut model, f, -0.05).unwrap();
    solid(&model);
    let area = 1.5 * 1.5 - 0.5;
    near(volume(ctx(&model)), WALL - area * 0.05);
    for x in [1.2, 2.2] {
        open_at(&model, v(x, 0.02, 2.5), Z);
    }
    face_at(&model, v(1.7, 0.02, 2.5), Z);
    assert_eq!(r.sides.iter().filter(|s| **s == w[1]).count(), 2);
}

#[test]
fn a_side_partly_under_a_face_keeps_the_rest() {
    // The top steps up at y = 0.1: a cut 0.15 deep is open as far as the step and has a
    // ceiling behind it.
    let mut model = Model::new();
    let pts = [
        v(0.0, 0.0, 0.0),
        v(0.0, 0.3, 0.0),
        v(0.0, 0.3, 2.0),
        v(0.0, 0.1, 2.0),
        v(0.0, 0.1, 1.0),
        v(0.0, 0.0, 1.0),
    ];
    let profile = mesh(&mut model, &pts, &[&[&[0, 1, 2, 3, 4, 5]]])[0];
    let to = normal(ctx(&model), profile).x * 2.0;
    push(&mut model, profile, to).unwrap();
    solid(&model);
    let before = volume(ctx(&model));
    let (_, r) = cut(&mut model, [0.5, 1.5], [0.5, 1.0], 0.15).unwrap();
    solid(&model);
    near(volume(ctx(&model)), before - 0.5 * 0.15);
    open_at(&model, v(1.0, 0.05, 1.0), Z);
    let ceiling = face_at(&model, v(1.0, 0.12, 1.0), -Z);
    assert!(r.sides.contains(&ceiling));
}

// -- the same, pulling ------------------------------------------------------------------------

#[test]
fn a_window_closes_when_a_jamb_is_pulled_across() {
    let mut model = Model::new();
    wall(&mut model);
    cut(&mut model, [2.5, 3.3], [1.0, 1.8], 0.15).unwrap();
    solid(&model);
    assert_eq!(ctx(&model).face_count(), 10);
    let jamb = face_at(&model, v(2.5, 0.07, 1.4), X);
    push(&mut model, jamb, 0.8).unwrap();
    solid(&model);
    let c = ctx(&model);
    near(volume(c), WALL);
    // The plain wall again, with nothing left of the window.
    assert_eq!(c.face_count(), 6);
    assert_eq!(c.edges().count(), 12);
    assert_eq!(c.vertices().count(), 8);
}

#[test]
fn a_block_pulled_along_the_sill_joins_it() {
    let mut model = Model::new();
    wall(&mut model);
    cut(&mut model, [2.5, 3.3], [1.0, 1.8], 0.15).unwrap();
    // Two lines are enough; drawing along the window's rim would fill the opening.
    let corner = v(2.5, 0.1, 1.2);
    let lines = [(v(2.5, 0.1, 1.0), corner), (corner, v(2.5, 0.0, 1.2))];
    let mut target = Target {
        model: &mut model,
        body: BodyId::Root,
        undo: &mut UndoStack::new(),
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &lines, "Line").unwrap();
    let f = face_at(&model, v(2.5, 0.05, 1.1), X);
    push(&mut model, f, 0.3).unwrap();
    solid(&model);
    near(volume(ctx(&model)), WALL - 0.64 * 0.15 + 0.1 * 0.2 * 0.3);
    open_at(&model, v(2.6, 0.05, 1.0), Z);
    face_at(&model, v(3.0, 0.05, 1.0), Z);
    // Level with the wall's outside, so one face with it.
    assert_eq!(
        face_at(&model, v(2.6, 0.0, 1.1), -Y),
        face_at(&model, v(0.5, 0.0, 0.5), -Y)
    );
}

/// Two steps along y, 1 wide: z = 1 for y 0..1, z = 2 for y 1..2.
fn steps() -> Model {
    let mut model = Model::new();
    let pts = [
        v(0.0, 0.0, 0.0),
        v(0.0, 2.0, 0.0),
        v(0.0, 2.0, 2.0),
        v(0.0, 1.0, 2.0),
        v(0.0, 1.0, 1.0),
        v(0.0, 0.0, 1.0),
    ];
    let profile = mesh(&mut model, &pts, &[&[&[0, 1, 2, 3, 4, 5]]])[0];
    let to = normal(ctx(&model), profile).x;
    push(&mut model, profile, to).unwrap();
    near(volume(ctx(&model)), 3.0);
    model
}

#[test]
fn a_block_pulled_up_beside_a_wall_joins_it() {
    // On the lower step, against the riser and level with the left end.
    for h in [0.5, 1.0, 1.5] {
        let mut model = steps();
        let rect = [
            v(0.0, 0.5, 1.0),
            v(0.5, 0.5, 1.0),
            v(0.5, 1.0, 1.0),
            v(0.0, 1.0, 1.0),
        ];
        outline(&mut model, &rect);
        let f = face_at(&model, v(0.25, 0.75, 1.0), Z);
        let r = push(&mut model, f, h).unwrap();
        solid(&model);
        near(volume(ctx(&model)), 3.0 + 0.25 * h);
        open_at(&model, v(0.25, 1.0, 1.2), Y);
        // The left end is one face, across the corner of the riser too.
        let end = face_at(&model, v(0.0, 0.75, 1.2), -X);
        assert_eq!(face_at(&model, v(0.0, 1.5, 1.5), -X), end);
        assert!(!edge_through(ctx(&model), v(0.0, 1.0, 1.2)));
        // Exactly as high as the upper step, the two tops are one face, and that is the cap.
        let top = face_at(&model, v(0.25, 0.75, 1.0 + h), Z);
        assert_eq!(r.cap, top);
        assert_eq!(face_at(&model, v(0.5, 1.5, 2.0), Z) == top, h == 1.0);
    }
}

// -- as before --------------------------------------------------------------------------------

#[test]
fn a_whole_face_slides() {
    let mut model = Model::new();
    let w = wall(&mut model);
    let r = push(&mut model, w[2], -0.05).unwrap();
    assert_eq!((r.cap, r.sides.len()), (w[2], 0));
    solid(&model);
    near(volume(ctx(&model)), 4.0 * 0.1 * 2.5);
    // Onto the far side there would be nothing left.
    assert!(push(&mut model, w[2], -0.1).is_err());
}

#[test]
fn past_the_far_side_is_refused() {
    for (z, d) in [([2.1, 2.5], 0.2), ([0.0, 2.5], 0.2), ([0.0, 2.1], 1.0)] {
        // `push` checks that a refusal changes nothing.
        let mut model = Model::new();
        wall(&mut model);
        assert!(cut(&mut model, [1.0, 1.8], z, d).is_err(), "{z:?} {d}");
    }
}

#[test]
fn across_the_room_to_the_other_wall_is_refused() {
    // To the far wall's inside, into it, and right through it.
    for d in [1.0, 2.85, 2.9, 3.0] {
        let mut model = room();
        assert!(
            cut(&mut model, [1.0, 1.8], [0.0, 2.5], d).is_err(),
            "pushed {d}"
        );
    }
}
