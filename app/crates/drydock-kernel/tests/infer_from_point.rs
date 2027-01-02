// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The axes through a reference point (`docs/specs/m22-snap-from-point-kernel.md`).

use drydock_kernel::editpath::EditPath;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::infer::*;
use drydock_kernel::model::*;
use glam::{DMat3, DMat4, DQuat, DVec2, DVec3};
use proptest::prelude::*;

const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];
const PARALLEL: Option<Relation> = Some(Relation::Parallel);

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn assert_close(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-9, "{a:?} != {b:?}");
}

// -- views: parallel, 10 pixels per meter, radius 5 px (0.5 m), anchor at the origin -----------

fn top_project(q: DVec3) -> Option<DVec2> {
    Some(DVec2::new(q.x, q.y) * 10.0)
}

/// Straight down, the cursor over (x, y).
fn top(x: f64, y: f64) -> Probe<'static> {
    Probe {
        cursor: DVec2::new(x, y) * 10.0,
        origin: v(x, y, 100.0),
        dir: DVec3::NEG_Z,
        parallel: true,
        project: &top_project,
        radius: 5.0,
        anchor: Some(DVec3::ZERO),
        axes: AXES,
        centers: &[],
        lock: None,
    }
}

fn front_project(q: DVec3) -> Option<DVec2> {
    Some(DVec2::new(q.x, q.z) * 10.0)
}

/// Along green, the cursor over (x, z).
fn front(x: f64, z: f64) -> Probe<'static> {
    Probe {
        cursor: DVec2::new(x, z) * 10.0,
        origin: v(x, -100.0, z),
        dir: DVec3::Y,
        project: &front_project,
        ..top(0.0, 0.0)
    }
}

fn iso_dir() -> DVec3 {
    v(-1.0, -1.0, -1.0).normalize()
}

fn iso_project(q: DVec3) -> Option<DVec2> {
    let right = v(1.0, -1.0, 0.0).normalize();
    let up = iso_dir().cross(right);
    Some(DVec2::new(q.dot(right), q.dot(up)) * 10.0)
}

/// From (+1, +1, +1), the cursor on the point `q`.
fn iso(q: DVec3) -> Probe<'static> {
    Probe {
        cursor: iso_project(q).unwrap(),
        origin: q - iso_dir() * 100.0,
        dir: iso_dir(),
        project: &iso_project,
        ..top(0.0, 0.0)
    }
}

// -- models ------------------------------------------------------------------------

fn add(model: &mut Model, body: BodyId, lines: &[[DVec3; 2]]) {
    model
        .edit_geometry(body, &mut ModelEdit::new(), |ctx, log| {
            for &[a, b] in lines {
                ctx.add_edge(a, b, log).unwrap();
            }
        })
        .unwrap();
}

fn lines(lines: &[[DVec3; 2]]) -> Model {
    let mut model = Model::new();
    add(&mut model, BodyId::Root, lines);
    model
}

/// The sides of the polygon through these corners.
fn ring(points: &[DVec3]) -> Vec<[DVec3; 2]> {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(&a, &b)| [a, b]).collect()
}

fn define(m: &mut Model) -> DefinitionId {
    let info = DefinitionInfo {
        name: "part".into(),
        group: false,
    };
    m.add_definition(info, &mut ModelEdit::new())
}

fn place(m: &mut Model, body: BodyId, definition: DefinitionId, transform: DMat4) -> InstanceId {
    let instance = Instance {
        definition,
        transform,
        name: String::new(),
        material: None,
    };
    m.add_instance(body, instance, &mut ModelEdit::new())
        .unwrap()
}

/// The reference point of most tests. The anchor is at the origin, so the axes through the two
/// meet at (6, 0, 0) and (0, 4, 0).
const Q: DVec3 = DVec3::new(6.0, 4.0, 0.0);

fn from(point: DVec3) -> Reference {
    Reference {
        point: Some(point),
        ..Reference::default()
    }
}

fn held(point: DVec3, axis: usize) -> Reference {
    Reference {
        point_lock: Some(axis),
        ..from(point)
    }
}

fn ask(model: &Model, probe: &Probe, reference: &Reference) -> Inference {
    infer_with_reference(model, &EditPath::root(), true, probe, reference).expect("an answer")
}

/// Nothing near what the tests look at.
fn empty() -> Model {
    lines(&[[v(50.0, 50.0, 0.0), v(51.0, 50.0, 0.0)]])
}

/// What the hint says besides the snap: axis, relation, from point.
fn said(r: Inference) -> (Option<usize>, Option<Relation>, Option<usize>) {
    (r.axis, r.relation, r.from_point)
}

fn assert_on_line(r: Inference, axis: usize, at: DVec3) {
    assert_eq!(r.snap, Snap::Along, "{r:?}");
    assert_eq!(said(r), (None, None, Some(axis)), "{r:?}");
    assert_close(r.point, at);
}

fn assert_plain(model: &Model, probe: &Probe, reference: &Reference) {
    let plain = infer_in(model, &EditPath::root(), true, probe).unwrap();
    assert_eq!(ask(model, probe, reference), plain);
    assert_eq!(plain.from_point, None);
}

// -- the lines ---------------------------------------------------------------------

#[test]
fn the_axes_through_the_point_run_both_ways() {
    let model = empty();
    for y in [8.0, -5.0, 2.0] {
        let r = ask(&model, &top(6.2, y), &from(Q));
        assert_on_line(r, 1, v(6.0, y, 0.0));
    }
    for x in [9.0, -4.0, 3.0] {
        let r = ask(&model, &top(x, 4.3), &from(Q));
        assert_on_line(r, 0, v(x, 4.0, 0.0));
    }
    // Up and down, at the height the cursor points at.
    for z in [7.0, -3.0] {
        let r = ask(&model, &front(6.2, z), &from(Q));
        assert_on_line(r, 2, v(6.0, 4.0, z));
    }
}

#[test]
fn the_lines_are_at_the_height_of_the_point() {
    let high = Q + DVec3::Z * 3.0;
    let r = ask(&empty(), &top(6.2, 8.0), &from(high));
    assert_on_line(r, 1, v(6.0, 8.0, 3.0));
}

#[test]
fn away_from_the_lines_nothing_changes() {
    let model = empty();
    for (x, y) in [(9.0, 7.0), (3.0, 0.2), (0.2, -3.0), (6.6, 8.0)] {
        assert_plain(&model, &top(x, y), &from(Q));
    }
}

#[test]
fn without_an_anchor_they_are_offered_too() {
    let model = lines(&[[v(2.0, 9.0, 0.0), v(12.0, 9.0, 0.0)]]);
    let loose = |x, y| Probe {
        anchor: None,
        ..top(x, y)
    };
    assert_on_line(ask(&model, &loose(6.2, 7.0), &from(Q)), 1, v(6.0, 7.0, 0.0));
    let r = ask(&model, &loose(6.2, 9.2), &from(Q));
    assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
    assert_eq!(said(r), (None, None, Some(1)));
    assert_close(r.point, v(6.0, 9.0, 0.0));
    assert_plain(&model, &loose(9.0, 7.0), &from(Q));
    // No axes of an anchor to meet.
    assert_on_line(ask(&model, &loose(6.2, 0.1), &from(Q)), 1, v(6.0, 0.1, 0.0));
}

#[test]
fn a_hidden_line_is_not_offered() {
    let slab = [
        v(4.0, 6.0, 5.0),
        v(12.0, 6.0, 5.0),
        v(12.0, 12.0, 5.0),
        v(4.0, 12.0, 5.0),
    ];
    let r = ask(&lines(&ring(&slab)), &top(6.2, 8.0), &from(Q));
    assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");
    assert_eq!(r.from_point, None);
}

// -- against the axes through the anchor -------------------------------------------

#[test]
fn where_they_meet_the_axes_of_the_anchor_is_a_snap() {
    let model = empty();
    for (x, y) in [(5.8, 0.3), (6.3, -0.3), (6.0, 0.0), (6.4, 0.1)] {
        let r = ask(&model, &top(x, y), &from(Q));
        assert_eq!(r.snap, Snap::OnAxis(0), "{r:?}");
        assert_eq!(said(r), (Some(0), None, Some(1)));
        assert_close(r.point, v(6.0, 0.0, 0.0));
    }
    let r = ask(&model, &top(0.2, 4.3), &from(Q));
    assert_eq!(r.snap, Snap::OnAxis(1), "{r:?}");
    assert_eq!(said(r), (Some(1), None, Some(0)));
    assert_close(r.point, v(0.0, 4.0, 0.0));
}

#[test]
fn lines_that_only_look_like_they_meet_do_not() {
    // 3 m above the red axis; from above the two cross at (6, 0).
    let high = Q + DVec3::Z * 3.0;
    assert_plain(&empty(), &top(5.8, 0.1), &from(high));
    // The tolerance is that of the kernel.
    for (z, meets) in [(0.9 * LINEAR_TOL, true), (1.1 * LINEAR_TOL, false)] {
        let r = ask(&empty(), &top(5.8, 0.1), &from(Q + DVec3::Z * z));
        assert_eq!(r.snap, Snap::OnAxis(0));
        assert_eq!(r.from_point, meets.then_some(1), "{z}");
        assert_close(r.point, v(if meets { 6.0 } else { 5.8 }, 0.0, 0.0));
    }
}

#[test]
fn a_line_that_points_at_the_viewer_can_meet_an_axis_but_not_be_met() {
    // Straight below the red axis: blue from the point comes up through it.
    let r = ask(&empty(), &top(5.8, 0.2), &from(v(6.0, 0.0, -3.0)));
    assert_eq!(r.snap, Snap::OnAxis(0), "{r:?}");
    assert_eq!(said(r), (Some(0), None, Some(2)));
    assert_close(r.point, v(6.0, 0.0, 0.0));
    // Green from this one meets blue 3 m above the anchor, which looks like the anchor itself.
    assert_plain(&empty(), &top(0.1, 0.2), &from(v(0.0, 5.0, 3.0)));
}

#[test]
fn an_axis_that_looks_the_same_wins() {
    // Seen from the front, the red axis through the point lies on that of the anchor.
    let behind = v(-1.0, 5.0, 0.0);
    for i in 1..60 {
        let x = 0.13 * f64::from(i) + 0.6;
        assert_plain(&empty(), &front(x, 0.2), &from(behind));
    }
    // And the nearer one wins when they are apart: red at y = 0 and at y = 0.4.
    let close = v(-20.0, 0.4, 0.0);
    let r = ask(&empty(), &top(7.0, 0.15), &from(close));
    assert_eq!((r.snap, r.from_point), (Snap::OnAxis(0), None));
    assert_on_line(
        ask(&empty(), &top(7.0, 0.25), &from(close)),
        0,
        v(7.0, 0.4, 0.0),
    );
}

#[test]
fn an_axis_the_anchor_is_on_is_named_once() {
    let on_red = v(5.0, 0.0, 0.0);
    for x in [8.0, 3.0, 5.2, -4.0] {
        assert_plain(&empty(), &top(x, 0.2), &from(on_red));
    }
    let r = ask(&empty(), &top(5.2, 3.0), &from(on_red));
    assert_on_line(r, 1, v(5.0, 3.0, 0.0));
    // From the anchor itself there is nothing to add.
    for (x, y) in [(5.0, 0.2), (0.2, -3.0), (4.0, 4.0), (0.1, 0.1)] {
        assert_plain(&empty(), &top(x, y), &from(DVec3::ZERO));
    }
}

// -- with other snaps --------------------------------------------------------------

#[test]
fn they_end_where_they_cross_an_edge() {
    let model = lines(&[[v(2.0, 7.0, 0.0), v(12.0, 12.0, 0.0)]]);
    for (x, y) in [(6.2, 9.2), (5.8, 8.7), (6.3, 8.9)] {
        let r = ask(&model, &top(x, y), &from(Q));
        assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
        assert_eq!(said(r), (None, None, Some(1)));
        assert_close(r.point, v(6.0, 9.0, 0.0));
    }
    // Further along, the edge alone.
    assert_plain(&model, &top(8.0, 10.2), &from(Q));
    // An edge 3 m higher isn't crossed.
    let model = lines(&[[v(2.0, 7.0, 3.0), v(12.0, 12.0, 3.0)]]);
    assert_plain(&model, &top(6.1, 9.1), &from(Q));
}

#[test]
fn points_come_first_and_say_when_they_are_on_a_line() {
    let on = [v(6.0, 8.0, 0.0), v(9.0, 9.0, 0.0)];
    let r = ask(&lines(&[on]), &top(6.3, 7.8), &from(Q));
    assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");
    assert_eq!(said(r), (None, None, Some(1)));
    assert_close(r.point, on[0]);
    let beside = on.map(|p| p + v(0.3, 0.0, 0.0));
    assert_plain(&lines(&[beside]), &top(6.0, 8.0), &from(Q));
    // Off by 0.2 mm is off, however far away.
    let off = on.map(|p| p + v(0.0002, 4.0, 0.0));
    assert_plain(&lines(&[off]), &top(6.0, 12.0), &from(Q));
    // The point itself is only a corner.
    let corner = [Q, v(9.0, 9.0, 0.0)];
    assert_plain(&lines(&[corner]), &top(6.1, 4.1), &from(Q));
}

/// Level, off the axes; its parallel from the origin runs through (8, 6, 0).
const SKEW: [DVec3; 2] = [DVec3::new(10.0, 10.0, 0.0), DVec3::new(14.0, 13.0, 0.0)];

#[test]
fn they_meet_the_lines_of_a_reference_edge() {
    let both = Reference {
        edge: Some(SKEW),
        ..from(v(8.0, -3.0, 0.0))
    };
    let model = empty();
    let r = ask(&model, &top(8.3, 5.9), &both);
    assert_eq!(r.snap, Snap::Along, "{r:?}");
    assert_eq!(said(r), (None, PARALLEL, Some(1)));
    assert_close(r.point, v(8.0, 6.0, 0.0));
    // Each line on its own.
    let r = ask(&model, &top(4.0, 3.1), &both);
    assert_eq!(said(r), (None, PARALLEL, None));
    assert_on_line(ask(&model, &top(8.2, 3.0), &both), 1, v(8.0, 3.0, 0.0));
    // The perpendicular, (-3, 4, 0), on the other side.
    let r = ask(
        &model,
        &top(-3.1, 4.3),
        &Reference {
            edge: Some(SKEW),
            ..from(v(-9.0, 4.0, 0.0))
        },
    );
    assert_eq!(said(r), (None, Some(Relation::Perpendicular), Some(0)));
    assert_close(r.point, v(-3.0, 4.0, 0.0));
}

// -- a locked direction from the anchor --------------------------------------------

#[test]
fn a_locked_direction_meets_them() {
    let model = empty();
    let locked = |x, y, a| Probe {
        lock: Some(a),
        ..top(x, y)
    };
    let slope = v(2.0, 2.0, 0.0);
    for (x, y) in [(6.2, 6.1), (5.7, 6.0), (6.1, 6.3)] {
        let r = ask(&model, &locked(x, y, slope), &from(Q));
        assert_eq!(r.snap, Snap::Along, "{r:?}");
        assert_eq!(said(r), (None, None, Some(1)));
        assert_close(r.point, v(6.0, 6.0, 0.0));
    }
    let r = ask(&model, &locked(4.1, 4.0, slope), &from(Q));
    assert_eq!(said(r), (None, None, Some(0)));
    assert_close(r.point, v(4.0, 4.0, 0.0));
    // Elsewhere the line runs free, also where the cursor is on a line from the point.
    for (x, y) in [(8.0, 8.0), (2.0, 1.0), (6.0, 9.0)] {
        assert_plain(&model, &locked(x, y, slope), &from(Q));
    }
    // Along an axis.
    let r = ask(&model, &locked(5.8, 0.3, DVec3::X), &from(Q));
    assert_eq!(r.snap, Snap::Along);
    assert_eq!(said(r), (Some(0), None, Some(1)));
    assert_close(r.point, v(6.0, 0.0, 0.0));
    // An edge that is clearly nearer comes first, and so does one in the same place.
    for (x, hit) in [(6.0, 6.0), (6.3, 6.3)] {
        let post = lines(&[[v(x, 1.0, 0.0), v(x, 9.5, 0.0)]]);
        let r = ask(&post, &locked(6.25, 6.25, slope), &from(Q));
        assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
        assert_close(r.point, v(hit, hit, 0.0));
    }
    // With a reference edge the lock still says how it lies to that.
    let both = Reference {
        edge: Some(SKEW),
        ..from(v(8.0, -3.0, 0.0))
    };
    let r = ask(&model, &locked(8.2, 6.2, v(4.0, 3.0, 0.0)), &both);
    assert_eq!(said(r), (None, PARALLEL, Some(1)));
    assert_close(r.point, v(8.0, 6.0, 0.0));
}

// -- a locked axis through the point -----------------------------------------------

#[test]
fn a_locked_axis_through_the_point_holds_the_answer() {
    let model = empty();
    for (x, y) in [(9.0, 7.0), (-3.0, 7.0), (6.1, 7.0)] {
        let r = ask(&model, &top(x, y), &held(Q, 1));
        assert_on_line(r, 1, v(6.0, 7.0, 0.0));
        let loose = Probe {
            anchor: None,
            ..top(x, y)
        };
        assert_on_line(ask(&model, &loose, &held(Q, 1)), 1, v(6.0, 7.0, 0.0));
    }
    assert_on_line(
        ask(&model, &front(9.0, 7.0), &held(Q, 2)),
        2,
        v(6.0, 4.0, 7.0),
    );
    // An axis that points at the viewer leaves the point itself.
    assert_close(ask(&model, &top(9.0, 7.0), &held(Q, 2)).point, Q);
}

#[test]
fn a_locked_axis_through_the_point_ends_on_edges_faces_and_level_with_points() {
    let wall = [
        v(-9.0, 14.0, -2.0),
        v(20.0, 14.0, -2.0),
        v(20.0, 14.0, 6.0),
        v(-9.0, 14.0, 6.0),
    ];
    let mut all = ring(&wall);
    all.extend([
        [v(-6.0, 9.0, 0.0), v(12.0, 9.0, 0.0)],
        [v(-8.0, 2.0, 0.0), v(-8.0, 3.0, 5.0)],
    ]);
    let model = lines(&all);
    for anchor in [Some(DVec3::ZERO), None] {
        let hold = |probe: Probe<'static>| ask(&model, &Probe { anchor, ..probe }, &held(Q, 1));
        // The edge, pointed at well away from the line.
        for x in [-4.0, 1.0, 6.2, 11.0] {
            let r = hold(top(x, 9.2));
            assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
            assert_eq!(said(r), (None, None, Some(1)));
            assert_close(r.point, v(6.0, 9.0, 0.0));
        }
        let r = hold(front(15.0, 1.0));
        assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");
        assert_eq!(said(r), (None, None, Some(1)));
        assert_close(r.point, v(6.0, 14.0, 0.0));
        let r = hold(top(-8.1, 1.9));
        assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");
        assert_eq!(said(r), (None, None, Some(1)));
        assert_close(r.point, v(6.0, 2.0, 0.0));
    }
}

#[test]
fn a_locked_axis_through_the_point_meets_the_lines_through_the_anchor() {
    let model = empty();
    let r = ask(&model, &top(5.7, 0.3), &held(Q, 1));
    assert_eq!(r.snap, Snap::Along, "{r:?}");
    assert_eq!(said(r), (Some(0), None, Some(1)));
    assert_close(r.point, v(6.0, 0.0, 0.0));
    // And those of a reference edge.
    let both = Reference {
        edge: Some(SKEW),
        ..held(v(8.0, -3.0, 0.0), 1)
    };
    let r = ask(&model, &top(8.2, 5.8), &both);
    assert_eq!(r.snap, Snap::Along, "{r:?}");
    assert_eq!(said(r), (None, PARALLEL, Some(1)));
    assert_close(r.point, v(8.0, 6.0, 0.0));
}

#[test]
fn of_two_locks_the_one_from_the_anchor_counts() {
    let probe = Probe {
        lock: Some(v(1.0, 1.0, 0.0)),
        ..top(9.0, 8.0)
    };
    assert_plain(&empty(), &probe, &held(Q, 1));
    // Without an anchor it is no lock.
    let loose = Probe {
        anchor: None,
        ..probe
    };
    assert_on_line(ask(&empty(), &loose, &held(Q, 1)), 1, v(6.0, 8.0, 0.0));
}

// -- components --------------------------------------------------------------------

#[test]
fn a_corner_deep_in_a_component_is_a_reference() {
    let mut model = empty();
    let (inner, outer) = (define(&mut model), define(&mut model));
    let inside = DMat4::from_scale_rotation_translation(
        v(-1.0, 1.0, 2.0),
        DQuat::from_rotation_z(0.7),
        v(1.0, 2.0, 0.0),
    );
    let outside = DMat4::from_scale_rotation_translation(
        v(3.0, 0.5, 1.0),
        DQuat::from_rotation_x(0.3),
        v(4.0, 4.0, 0.0),
    );
    let back = (outside * inside).inverse();
    let edge = [Q, v(9.0, 9.0, 0.0)].map(|p| back.transform_point3(p));
    add(&mut model, BodyId::Definition(inner), &[edge]);
    place(&mut model, BodyId::Definition(outer), inner, inside);
    place(&mut model, BodyId::Root, outer, outside);

    let root = EditPath::root();
    let corner = infer_in(&model, &root, true, &top(6.2, 4.1)).unwrap();
    assert!(matches!(corner.snap, Snap::Endpoint(_)));
    let r = ask(&model, &top(6.2, 0.2), &from(corner.point));
    assert_eq!(said(r), (Some(0), None, Some(1)));
    assert_close(r.point, v(6.0, 0.0, 0.0));
    assert_on_line(
        ask(&model, &top(6.2, -5.0), &from(corner.point)),
        1,
        v(6.0, -5.0, 0.0),
    );
}

/// An open component with this transform; the axes as a tool passes them.
fn opened(transform: DMat4) -> (Model, EditPath, [DVec3; 3]) {
    let mut model = Model::new();
    let part = define(&mut model);
    let i = place(&mut model, BodyId::Root, part, transform);
    let path = EditPath::root().open(&model, i).unwrap();
    let back = DMat3::from_mat4(transform).inverse();
    (model, path, AXES.map(|a| (back * a).normalize()))
}

#[test]
fn in_a_turned_component_the_axes_are_those_shown() {
    let (model, path, axes) = opened(DMat4::from_rotation_z(0.5));
    let along = axes[1] * 5.0;
    let aim = Q + along;
    let probe = Probe {
        axes,
        ..top(aim.x, aim.y)
    };
    let r = infer_with_reference(&model, &path, true, &probe, &from(Q)).unwrap();
    assert_eq!((r.snap, r.from_point), (Snap::Along, Some(1)));
    assert_close(r.point, aim);
    // Not the component's own.
    let probe = Probe {
        axes,
        ..top(6.0, 8.0)
    };
    let r = infer_with_reference(&model, &path, true, &probe, &from(Q)).unwrap();
    assert_eq!((r.snap, r.from_point), (Snap::Ground, None));
}

/// Turned -45 degrees about red, the component's green axis through a point looks like red in
/// this view. The first axis is the answer, whichever of the two the cursor was aimed along.
#[test]
fn of_two_axes_that_look_the_same_the_first_is_the_answer() {
    let turned = |angle: f64| {
        DMat4::from_scale_rotation_translation(
            DVec3::splat(0.3),
            DQuat::from_rotation_x(angle),
            DVec3::ZERO,
        )
    };
    let ask_along_green = |angle: f64| {
        let (model, path, axes) = opened(turned(angle));
        let aim = axes[1] * -2.0;
        let probe = Probe {
            anchor: None,
            axes,
            ..iso(aim)
        };
        let r = infer_with_reference(&model, &path, true, &probe, &from(DVec3::ZERO)).unwrap();
        assert!(off_screen(r.point, &probe) <= 0.011, "{r:?}");
        assert_eq!(r.snap, Snap::Along);
        (r, aim, axes)
    };

    let (r, aim, axes) = ask_along_green(-std::f64::consts::FRAC_PI_4);
    assert_eq!(r.from_point, Some(0));
    assert!(r.point.cross(axes[0]).length() < 1e-6, "{:?}", r.point);
    assert!(r.point.distance(aim) > 1.0, "{:?}", r.point);

    // Turned less, the two can be told apart.
    let (r, aim, _) = ask_along_green(-0.2);
    assert_eq!(r.from_point, Some(1));
    assert_close(r.point, aim);
}

// -- nothing to go by --------------------------------------------------------------

#[test]
fn no_usable_point_changes_nothing() {
    let model = lines(&[SKEW]);
    let infinite = v(6.0, f64::INFINITY, 0.0);
    for (x, y) in [(6.0, 8.0), (6.1, 0.1), (3.0, 3.0), (10.1, 10.1)] {
        for point in [v(f64::NAN, 4.0, 0.0), infinite] {
            assert_plain(&model, &top(x, y), &from(point));
            assert_plain(&model, &top(x, y), &held(point, 1));
        }
        let no_point = Reference {
            point_lock: Some(1),
            ..Reference::default()
        };
        assert_plain(&model, &top(x, y), &no_point);
        // There is no fourth axis to hold.
        let want = ask(&model, &top(x, y), &from(Q));
        assert_eq!(ask(&model, &top(x, y), &held(Q, 3)), want);
    }
}

// -- properties --------------------------------------------------------------------

fn point() -> impl Strategy<Value = DVec3> {
    (-10.0f64..10.0, -10.0f64..10.0, -10.0f64..10.0).prop_map(DVec3::from)
}

fn open_at() -> impl Strategy<Value = DMat4> {
    let scale = prop_oneof![
        Just(DVec3::ONE),
        Just(v(-1.0, 1.0, 1.0)),
        Just(v(2.0, 0.5, 1.0)),
        Just(DVec3::splat(0.3)),
    ];
    let turn = (-3.0f64..3.0, -3.0f64..3.0)
        .prop_map(|(z, x)| DQuat::from_rotation_z(z) * DQuat::from_rotation_x(x));
    (scale, prop_oneof![Just(DQuat::IDENTITY), turn], point())
        .prop_map(|(s, r, t)| DMat4::from_scale_rotation_translation(s, r, t))
}

/// How far, in pixels, the line through `q` along `axis` passes from the cursor.
fn line_off_screen(q: DVec3, axis: DVec3, probe: &Probe) -> f64 {
    let across = probe.dir.cross(axis).cross(probe.dir);
    let along = (probe.origin - q).dot(across) / axis.dot(across);
    off_screen(q + axis * along, probe)
}

fn off_screen(p: DVec3, probe: &Probe) -> f64 {
    iso_project(p).unwrap().distance(probe.cursor)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// With the cursor on an axis through the point, in any open component, something is offered
    /// that is at least as near as that. It is that axis, unless another axis through the point
    /// passes within 0.011 px of the cursor too, or one through the anchor looks the same there.
    #[test]
    fn the_axes_are_found(
        at in open_at(),
        q in point(),
        anchor in prop::option::of(point()),
        i in 0usize..3,
        along in prop_oneof![-9.0f64..-2.0, 2.0f64..9.0],
    ) {
        let (model, path, axes) = opened(at);
        prop_assume!(iso_dir().cross(axes[i]).length() > 0.2);
        let aim = q + axes[i] * along;
        let probe = Probe { anchor, axes, ..iso(aim) };
        let got = infer_with_reference(&model, &path, true, &probe, &from(q)).unwrap();
        prop_assert!(off_screen(got.point, &probe) <= 0.011, "{:?}", got);
        match got.snap {
            Snap::Along => {
                let Some(k) = got.from_point else {
                    return Err(TestCaseError::fail(format!("no axis: {got:?}")));
                };
                let px = line_off_screen(q, axes[k], &probe);
                prop_assert!(k == i || px <= 0.011, "axis {k} for {i}, {px} px away");
                prop_assert!((got.point - q).cross(axes[k]).length() < 1e-6, "{:?}", got.point);
                if k == i {
                    prop_assert!(got.point.distance(aim) < 1e-6, "{:?}", got.point);
                }
            }
            Snap::OnAxis(_) => prop_assert!(anchor.is_some()),
            other => prop_assert!(false, "{:?}", other),
        }
    }

    /// At the same height as the anchor, or level with it along another axis, the axes meet in
    /// two places, and each is a snap from a few pixels away, locked either way or not at all.
    #[test]
    fn the_meetings_are_found(
        at in open_at(),
        anchor in point(),
        apart in (2.0f64..9.0, 2.0f64..9.0, any::<bool>(), any::<bool>()),
        level in 0usize..3,
        swap in any::<bool>(),
        off in (-0.15f64..0.15, -0.15f64..0.15, -0.15f64..0.15),
        lock in 0usize..3,
    ) {
        let (model, path, axes) = opened(at);
        let (mut i, mut j) = ((level + 1) % 3, (level + 2) % 3);
        if swap {
            std::mem::swap(&mut i, &mut j);
        }
        let sign = |minus: bool| if minus { -1.0 } else { 1.0 };
        let (x, y) = (apart.0 * sign(apart.2), apart.1 * sign(apart.3));
        let q = anchor + axes[i] * x + axes[j] * y;
        let meeting = anchor + axes[i] * x;
        let probe = Probe {
            anchor: Some(anchor),
            axes,
            lock: (lock == 1).then(|| axes[i]),
            ..iso(meeting + DVec3::from(off))
        };
        // Only this one in reach, and no line that points at the viewer.
        let screen = |p: DVec3| off_screen(p, &probe);
        prop_assume!(screen(anchor + axes[j] * y) > 6.0);
        prop_assume!(axes.iter().all(|a| iso_dir().cross(*a).length() > 0.05));
        let reference = if lock == 2 { held(q, j) } else { from(q) };
        let got = infer_with_reference(&model, &path, true, &probe, &reference).unwrap();
        prop_assert!(got.point.distance(meeting) < 1e-9, "{:?} for {:?}", got, meeting);
        prop_assert_eq!(said(got), (Some(i), None, Some(j)));
        let snap = if lock == 0 { Snap::OnAxis(i) } else { Snap::Along };
        prop_assert_eq!(got.snap, snap);
    }

    /// Among any edges and faces, in any open component, locked or not: what is said of the
    /// answer is true, and with nothing said it is the answer without the point.
    #[test]
    fn the_hint_is_true(
        at in open_at(),
        boxes in prop::collection::vec((point(), 1.0f64..8.0, point()), 1..5),
        edge in prop::option::of((point(), point())),
        q in point(),
        anchor in prop::option::weighted(0.8, point()),
        level in any::<bool>(),
        aim in (0usize..3, -9.0f64..9.0, point()),
        lock in prop::option::weighted(0.3, point()),
        point_lock in prop::option::weighted(0.4, 0usize..3),
    ) {
        let (mut model, path, axes) = opened(at);
        let mut all = Vec::new();
        for (at, size, n) in boxes {
            prop_assume!(n.length() > 0.1);
            let (u, w) = n.normalize().any_orthonormal_pair();
            all.extend(ring(&[DVec3::ZERO, u, u + w, w].map(|q| at + q * size)));
        }
        let body = path.body(&model).unwrap();
        add(&mut model, body, &all);
        let anchor = anchor.map(|a| if level { q + axes[0] * a.x + axes[1] * a.y } else { a });
        let (on, along, near) = aim;
        let probe = Probe {
            anchor,
            axes,
            lock,
            ..iso(q + axes[on] * along + near * 0.01)
        };
        let edge = edge.map(|(a, b)| [a, b]);
        let reference = Reference { edge, point: Some(q), point_lock };
        let got = infer_with_reference(&model, &path, true, &probe, &reference);
        let alone = Reference { edge, ..Reference::default() };
        let plain = infer_with_reference(&model, &path, true, &probe, &alone);
        let by_anchor = anchor.is_some() && lock.is_some_and(|a| a.length() > 0.0);
        let held = point_lock.filter(|_| !by_anchor);
        let Some(got) = got else {
            prop_assert!(held.is_none() && plain.is_none());
            return Ok(());
        };
        let off = |p: DVec3, a: DVec3| (p - q).cross(a).length();
        match got.from_point {
            Some(i) => {
                prop_assert!(off(got.point, axes[i]) <= LINEAR_TOL * 1.01);
                prop_assert!(got.point.distance(q) > LINEAR_TOL);
                if let Some(anchor) = anchor {
                    prop_assert!(off(anchor, axes[i]) > LINEAR_TOL);
                }
            }
            None if held.is_none() => prop_assert_eq!(Some(got), plain),
            None => {}
        }
        if let Some(i) = held {
            prop_assert!(off(got.point, axes[i]) < 1e-8, "left the locked line");
        }
        if let (Some(anchor), Some(i)) = (anchor, got.axis) {
            let away = (got.point - anchor).normalize();
            prop_assert!(away.cross(axes[i]).length() < 1e-4);
        }
        if let Snap::OnEdge(e) = got.snap {
            let ctx = model.body(body).unwrap().geometry();
            let [a, b] = ctx.edge(e).unwrap().ends.map(|v| ctx.vertex(v).unwrap().position);
            let s = ((got.point - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            prop_assert!(got.point.distance(a + (b - a) * s) < LINEAR_TOL * 1.01);
        }
    }
}
