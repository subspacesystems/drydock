// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! An extrude that ends exactly on a facing surface joins it
//! (`docs/specs/m23-extrude-meet-face.md`).

use std::f64::consts::TAU;

use drydock_kernel::curve::{add_curve, curve_edges};
use drydock_kernel::model::*;
use drydock_kernel::pushpull::*;
use drydock_kernel::topology::*;
use glam::DVec3;

mod pushpull_common;
use pushpull_common::{ctx, face_points, mesh, normal, v, volume};
mod pushpull_meet_common;
use pushpull_meet_common::*;

const X: DVec3 = DVec3::X;
const Y: DVec3 = DVec3::Y;
const Z: DVec3 = DVec3::Z;

fn mats(front: u64) -> FaceMaterials {
    FaceMaterials {
        front: Some(MaterialId(front)),
        ..FaceMaterials::default()
    }
}

fn paint(model: &mut Model, f: FaceId, m: FaceMaterials) {
    while model.materials().count() < 4 {
        let n = model.materials().count();
        let material = Material::new(&format!("m{n}"), [1.0; 4]);
        model.add_material(material, &mut ModelEdit::new());
    }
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

/// Four walls 0.15 thick and 2.5 high around a room, 4 by 3 outside, with a doorway gap in the
/// front wall from x = 1 to x = 1.8, open at the top. Volume 4.725.
fn room() -> Model {
    let mut model = Model::new();
    let plan = [
        v(1.0, 0.0, 0.0),
        v(1.0, 0.15, 0.0),
        v(0.15, 0.15, 0.0),
        v(0.15, 2.85, 0.0),
        v(3.85, 2.85, 0.0),
        v(3.85, 0.15, 0.0),
        v(1.8, 0.15, 0.0),
        v(1.8, 0.0, 0.0),
        v(4.0, 0.0, 0.0),
        v(4.0, 3.0, 0.0),
        v(0.0, 3.0, 0.0),
        v(0.0, 0.0, 0.0),
    ];
    outline(&mut model, &plan);
    let f = ctx(&model).faces().next().unwrap().0;
    let up = normal(ctx(&model), f).z * 2.5;
    push(&mut model, f, up).unwrap();
    near(volume(ctx(&model)), 5.025 - 0.3);
    model
}

/// Draw the rectangle y0..y1, z0..z1 on the left jamb and pull it `d` across. Returns the
/// volume added.
fn header(model: &mut Model, y: [f64; 2], z: [f64; 2], d: f64) -> Result<f64, PushPullError> {
    let before = volume(ctx(model));
    let corner = |j: usize, k: usize| v(1.0, y[j], z[k]);
    outline(
        model,
        &[corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)],
    );
    let f = face_at(model, (corner(0, 0) + corner(1, 1)) / 2.0, X);
    push(model, f, d)?;
    Ok(volume(ctx(model)) - before)
}

#[test]
fn a_door_header_reaches_the_other_jamb() {
    let mut model = room();
    let added = header(&mut model, [0.0, 0.15], [2.1, 2.5], 0.8).unwrap();
    solid(&model);
    near(added, 0.15 * 0.4 * 0.8);
    let c = ctx(&model);
    // 14 faces of the room, plus the underside; less the back of the front wall and its front,
    // which were two faces each.
    assert_eq!(c.face_count(), 13);
    // One face from wall to wall, outside and inside, and round the top.
    for (y, n) in [(0.0, -Y), (0.15, Y)] {
        let header = face_at(&model, v(1.4, y, 2.3), n);
        assert_eq!(face_at(&model, v(0.5, y, 1.0), n), header);
        assert_eq!(face_at(&model, v(3.0, y, 1.0), n), header);
        assert!(!edge_through(c, v(1.0, y, 2.3)));
        assert!(!edge_through(c, v(1.8, y, 2.3)));
    }
    let top = face_at(&model, v(1.4, 0.07, 2.5), Z);
    assert_eq!(face_at(&model, v(2.0, 2.9, 2.5), Z), top);
    assert_eq!(c.face(top).unwrap().inner.len(), 1, "the top is a ring now");
    // The jambs stop under the header.
    for (x, n) in [(1.0, X), (1.8, -X)] {
        let jamb = face_at(&model, v(x, 0.07, 1.0), n);
        assert!(face_points(c, jamb).iter().all(|p| p.z < 2.1 + 1e-9));
    }
}

#[test]
fn a_bar_below_the_top_reaches_the_other_jamb() {
    let mut model = room();
    let added = header(&mut model, [0.0, 0.15], [1.9, 2.2], 0.8).unwrap();
    solid(&model);
    near(added, 0.15 * 0.3 * 0.8);
    // Both jambs are in two parts, above and below the bar.
    for (x, n) in [(1.0, X), (1.8, -X)] {
        let below = face_at(&model, v(x, 0.07, 1.0), n);
        let above = face_at(&model, v(x, 0.07, 2.4), n);
        assert_ne!(below, above);
    }
    assert_eq!(ctx(&model).face_count(), 16);
}

#[test]
fn a_bar_level_with_one_side_joins_that_side_only() {
    let mut model = room();
    let added = header(&mut model, [0.0, 0.1], [1.9, 2.2], 0.8).unwrap();
    solid(&model);
    near(added, 0.1 * 0.3 * 0.8);
    let bar = face_at(&model, v(1.4, 0.0, 2.0), -Y);
    assert_eq!(face_at(&model, v(3.0, 0.0, 1.0), -Y), bar);
    let back = face_at(&model, v(1.4, 0.1, 2.0), Y);
    assert_eq!(face_points(ctx(&model), back).len(), 4);
}

#[test]
fn a_bar_inside_the_jamb_still_makes_a_hole_in_the_other() {
    let mut model = room();
    let added = header(&mut model, [0.03, 0.12], [1.9, 2.2], 0.8).unwrap();
    solid(&model);
    near(added, 0.09 * 0.3 * 0.8);
    let jamb = face_at(&model, v(1.8, 0.07, 1.0), -X);
    assert_eq!(ctx(&model).face(jamb).unwrap().inner.len(), 1);
}

#[test]
fn a_whole_jamb_closes_the_gap() {
    let mut model = room();
    let jamb = face_at(&model, v(1.0, 0.07, 1.0), X);
    push(&mut model, jamb, 0.8).unwrap();
    solid(&model);
    near(volume(ctx(&model)), 5.025);
    // Four walls outside, four inside, top and bottom.
    assert_eq!(ctx(&model).face_count(), 10);
}

#[test]
fn a_distance_a_hair_off_still_joins() {
    for d in [0.8 - 4e-6, 0.8 + 4e-6] {
        let mut model = room();
        header(&mut model, [0.0, 0.15], [2.1, 2.5], d).unwrap();
        check_solid(ctx(&model)).unwrap();
        assert_eq!(ctx(&model).face_count(), 13);
    }
}

#[test]
fn short_of_the_surface_and_past_it_are_as_before() {
    let mut model = room();
    header(&mut model, [0.0, 0.15], [2.1, 2.5], 0.5).unwrap();
    solid(&model);
    assert!(edge_through(ctx(&model), v(1.5, 0.0, 2.3)));
    for z in [[2.1, 2.5], [1.9, 2.2]] {
        // `push` checks that a refusal changes nothing.
        assert!(header(&mut room(), [0.0, 0.15], z, 0.9).is_err());
    }
}

// -- two solids: the pushed face slides when nothing is in its way ----------------------------

/// Two boxes 1 apart: x 0..1 and x 2..3. The first is a unit cube; `lo` and `hi` are the y and z
/// range of the second. Returns their faces.
fn two_boxes(model: &mut Model, lo: [f64; 2], hi: [f64; 2]) -> [[FaceId; 6]; 2] {
    let a = block(model, DVec3::ZERO, DVec3::ONE, |p| p);
    let b = block(model, v(2.0, lo[0], lo[1]), v(3.0, hi[0], hi[1]), |p| p);
    [a, b]
}

#[test]
fn a_slide_onto_the_same_outline_makes_one_box() {
    let mut model = Model::new();
    let [a, b] = two_boxes(&mut model, [0.0, 0.0], [1.0, 1.0]);
    paint(&mut model, a[2], mats(1));
    paint(&mut model, b[2], mats(2));
    push(&mut model, a[5], 1.0).unwrap();
    solid(&model);
    let c = ctx(&model);
    near(volume(c), 3.0);
    assert_eq!(c.face_count(), 6);
    assert!(c.face(a[5]).is_none() && c.face(b[4]).is_none());
    // The lower id of two joined faces stays, with its own paint.
    assert_eq!(face_at(&model, v(2.5, 0.0, 0.5), -Y), a[2]);
    assert_eq!(front(&model, a[2]), Some(MaterialId(1)));
}

#[test]
fn a_slide_onto_a_larger_face_leaves_the_rest_of_it() {
    // Level at the bottom, inside at the other three sides.
    let mut model = Model::new();
    let [a, b] = two_boxes(&mut model, [-1.0, 0.0], [2.0, 2.0]);
    paint(&mut model, b[4], mats(1));
    let r = push(&mut model, a[5], 1.0).unwrap();
    solid(&model);
    near(volume(ctx(&model)), 1.0 + 1.0 + 6.0);
    assert_eq!(r.cap, b[4], "the facing face keeps its id");
    assert_eq!(front(&model, b[4]), Some(MaterialId(1)));
    assert_eq!(ctx(&model).face_count(), 10);
    assert_eq!(face_at(&model, v(2.0, -0.5, 0.5), -X), b[4]);
}

#[test]
fn a_cap_larger_than_the_facing_face_keeps_the_rest() {
    let mut model = Model::new();
    let [a, b] = two_boxes(&mut model, [0.25, 0.0], [0.75, 0.5]);
    paint(&mut model, a[5], mats(1));
    let r = push(&mut model, a[5], 1.0).unwrap();
    solid(&model);
    near(volume(ctx(&model)), 2.0 + 0.25);
    assert!(ctx(&model).face(b[4]).is_none());
    assert_eq!(face_at(&model, v(2.0, 0.5, 0.9), X), r.cap);
    assert_eq!(front(&model, r.cap), Some(MaterialId(1)));
    assert_eq!(ctx(&model).face_count(), 10);
}

#[test]
fn a_cap_hanging_over_the_facing_face_keeps_both_rests() {
    let mut model = Model::new();
    let [a, b] = two_boxes(&mut model, [0.5, 0.5], [1.5, 1.5]);
    push(&mut model, a[5], 1.0).unwrap();
    solid(&model);
    near(volume(ctx(&model)), 3.0);
    face_at(&model, v(2.0, 0.25, 0.25), X);
    assert_eq!(face_at(&model, v(2.0, 1.25, 1.25), -X), b[4]);
    assert_eq!(faces_at(&model, v(2.0, 0.75, 0.75), X), []);
    assert_eq!(faces_at(&model, v(2.0, 0.75, 0.75), -X), []);
}

#[test]
fn a_bar_across_the_facing_face_leaves_both_ends_painted() {
    let mut model = Model::new();
    let a = block(&mut model, v(0.0, 0.0, 1.0), v(1.0, 1.0, 2.0), |p| p);
    let b = block(&mut model, v(2.0, 0.0, 0.0), v(3.0, 1.0, 3.0), |p| p);
    paint(&mut model, b[4], mats(2));
    push(&mut model, a[5], 1.0).unwrap();
    solid(&model);
    for z in [0.5, 2.5] {
        let part = face_at(&model, v(2.0, 0.5, z), -X);
        assert_eq!(front(&model, part), Some(MaterialId(2)), "at {z}");
    }
}

#[test]
fn a_line_between_two_faces_that_go_goes_too() {
    let mut model = Model::new();
    let [a, _] = two_boxes(&mut model, [0.0, 0.0], [1.0, 1.0]);
    // The facing side is in two halves.
    outline(
        &mut model,
        &[
            v(2.0, 0.0, 0.0),
            v(2.0, 1.0, 0.0),
            v(2.0, 1.0, 0.5),
            v(2.0, 0.0, 0.5),
        ],
    );
    assert_eq!(ctx(&model).face_count(), 13);
    push(&mut model, a[5], 1.0).unwrap();
    solid(&model);
    assert!(!edge_through(ctx(&model), v(2.0, 0.5, 0.5)));
    assert_eq!(ctx(&model).face_count(), 6);
}

#[test]
fn a_cap_with_a_hole_leaves_the_hole_open() {
    // A square tube pulled against a wall: the wall keeps the part outside the tube and, as a
    // face of its own, the part that closes the tube's end.
    let mut model = Model::new();
    let wall = block(&mut model, v(2.0, -1.0, -1.0), v(3.0, 2.0, 2.0), |p| p);
    paint(&mut model, wall[4], mats(3));
    let pts = [
        v(0.0, 0.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(0.0, 1.0, 1.0),
        v(0.0, 0.0, 1.0),
        v(0.0, 0.25, 0.25),
        v(0.0, 0.75, 0.25),
        v(0.0, 0.75, 0.75),
        v(0.0, 0.25, 0.75),
    ];
    let ring = mesh(&mut model, &pts, &[&[&[0, 1, 2, 3], &[4, 7, 6, 5]]])[0];
    assert!(normal(ctx(&model), ring).x > 0.0);
    push(&mut model, ring, 2.0).unwrap();
    solid(&model);
    near(volume(ctx(&model)), 9.0 + 0.75 * 2.0);
    let outside = face_at(&model, v(2.0, -0.5, 0.5), -X);
    let island = face_at(&model, v(2.0, 0.5, 0.5), -X);
    assert_ne!(outside, island);
    assert_eq!(front(&model, outside), Some(MaterialId(3)));
    assert_eq!(front(&model, island), Some(MaterialId(3)));
}

/// A cylinder along x with `n` sides and a curve around each end. Returns the two curves, and
/// the end that fronts `+x`.
fn cylinder(model: &mut Model, x0: f64, x1: f64, n: usize) -> ([CurveId; 2], FaceId) {
    let ring = |x: f64| {
        (0..n).map(move |i| {
            let a = TAU * i as f64 / n as f64;
            v(x, a.cos(), a.sin())
        })
    };
    let points: Vec<DVec3> = ring(x0).chain(ring(x1)).collect();
    let sides: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            vec![i, j, j + n, i + n]
        })
        .collect();
    let start: Vec<usize> = (0..n).rev().collect();
    let end: Vec<usize> = (n..2 * n).collect();
    let loops: Vec<[&[usize]; 1]> = std::iter::once(&start)
        .chain([&end])
        .chain(&sides)
        .map(|l| [l.as_slice()])
        .collect();
    let faces: Vec<&[&[usize]]> = loops.iter().map(|l| l.as_slice()).collect();
    let ids = mesh(model, &points, &faces);
    let curves = model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), |c, log| {
            [&points[..n], &points[n..]].map(|p| add_curve(c, p, true, log).unwrap())
        })
        .unwrap();
    (curves, ids[1])
}

#[test]
fn two_cylinders_become_one() {
    let mut model = Model::new();
    let ([start, _], end) = cylinder(&mut model, 0.0, 1.0, 12);
    let ([_, far], _) = cylinder(&mut model, 2.0, 3.0, 12);
    push(&mut model, end, 1.0).unwrap();
    solid(&model);
    let c = ctx(&model);
    assert_eq!(c.face_count(), 14);
    // The circles at the joint went with their edges.
    let left: Vec<CurveId> = c.curves().map(|(id, _)| id).collect();
    assert_eq!(left, [start, far]);
    assert!(left.iter().all(|&id| curve_edges(c, id).len() == 12));
}

// -- still refused ----------------------------------------------------------------------------

#[test]
fn landing_beside_a_face_is_refused() {
    // The cap shares an edge with the facing side but covers none of it.
    let mut model = Model::new();
    let [a, _] = two_boxes(&mut model, [1.0, 0.0], [2.0, 1.0]);
    assert!(push(&mut model, a[5], 1.0).is_err());
}

#[test]
fn touching_the_outline_at_a_corner_is_refused() {
    // What is left of the facing side would touch itself at one point.
    let mut model = Model::new();
    block(&mut model, v(2.0, -2.0, -2.0), v(3.0, 2.0, 1.0), |p| p);
    let pts = [
        v(0.0, 0.0, -1.0),
        v(0.0, 1.0, 0.0),
        v(0.0, 0.0, 1.0),
        v(0.0, -1.0, 0.0),
    ];
    let diamond = mesh(&mut model, &pts, &[&[&[0, 1, 2, 3]]])[0];
    assert!(push(&mut model, diamond, 2.0).is_err());
    // A little lower it fits.
    let mut model = Model::new();
    block(&mut model, v(2.0, -2.0, -2.0), v(3.0, 2.0, 1.1), |p| p);
    let diamond = mesh(&mut model, &pts, &[&[&[0, 1, 2, 3]]])[0];
    push(&mut model, diamond, 2.0).unwrap();
    solid(&model);
}

#[test]
fn a_push_inward_that_comes_out_partly_beside_the_solid_is_refused() {
    // An L on its side: z 0..1 for x 0..1, z 0.5..1 for x 1..2. A rectangle on top, over both
    // parts, pushed down to the bottom.
    let mut model = Model::new();
    let profile = [
        v(0.0, 0.0, 0.0),
        v(1.0, 0.0, 0.0),
        v(1.0, 0.0, 0.5),
        v(2.0, 0.0, 0.5),
        v(2.0, 0.0, 1.0),
        v(0.0, 0.0, 1.0),
    ];
    let f = mesh(&mut model, &profile, &[&[&[0, 1, 2, 3, 4, 5]]])[0];
    push(&mut model, f, -1.0).unwrap();
    let corners = [
        v(0.5, 0.25, 1.0),
        v(1.5, 0.25, 1.0),
        v(1.5, 0.75, 1.0),
        v(0.5, 0.75, 1.0),
    ];
    outline(&mut model, &corners);
    let rect = face_at(&model, v(1.1, 0.5, 1.0), Z);
    assert!(push(&mut model, rect, -1.0).is_err());
}
