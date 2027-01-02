// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Lines through the anchor parallel and perpendicular to a reference edge
//! (`docs/specs/m22-snap-parallel-kernel.md`).

use drydock_kernel::editpath::EditPath;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::infer::*;
use drydock_kernel::model::*;
use glam::{DMat3, DMat4, DQuat, DVec2, DVec3};
use proptest::prelude::*;

const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];
const PARALLEL: Option<Relation> = Some(Relation::Parallel);
const PERPENDICULAR: Option<Relation> = Some(Relation::Perpendicular);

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

fn beside(edge: [DVec3; 2]) -> Reference {
    Reference {
        edge: Some(edge),
        ..Reference::default()
    }
}

fn ask(model: &Model, probe: &Probe, edge: [DVec3; 2]) -> Inference {
    infer_with_reference(model, &EditPath::root(), true, probe, &beside(edge)).expect("an answer")
}

fn assert_line(got: Inference, relation: Option<Relation>, a: DVec3) {
    assert_eq!((got.snap, got.relation), (Snap::Along, relation), "{got:?}");
    assert_eq!(got.axis, None, "{got:?}");
    assert!(
        got.point.cross(a.normalize()).length() < 1e-9 && got.point.length() > 0.5,
        "{got:?} is not along {a:?}"
    );
}

/// Level, off the axes: direction (4, 3, 0).
const SKEW: [DVec3; 2] = [DVec3::new(10.0, 10.0, 0.0), DVec3::new(14.0, 13.0, 0.0)];

// -- the lines ---------------------------------------------------------------------

#[test]
fn the_parallel_runs_both_ways_through_the_anchor() {
    let model = lines(&[SKEW]);
    for edge in [SKEW, [SKEW[1], SKEW[0]]] {
        for side in [1.0, -1.0] {
            let r = ask(&model, &top(8.0 * side + 0.2, 6.0 * side - 0.2), edge);
            assert_line(r, PARALLEL, v(4.0, 3.0, 0.0));
            assert!(r.point.distance(v(8.0, 6.0, 0.0) * side) < 0.4);
        }
    }
}

#[test]
fn the_perpendicular_is_level() {
    let model = lines(&[SKEW]);
    for side in [1.0, -1.0] {
        let r = ask(&model, &top(-3.0 * side, 4.0 * side + 0.3), SKEW);
        assert_line(r, PERPENDICULAR, v(-3.0, 4.0, 0.0));
    }
    // Also when the edge is higher up.
    let high = SKEW.map(|p| p + v(0.0, 0.0, 7.0));
    let r = ask(&model, &top(-3.0, 4.3), high);
    assert_line(r, PERPENDICULAR, v(-3.0, 4.0, 0.0));
}

#[test]
fn away_from_the_lines_nothing_changes() {
    let model = lines(&[SKEW]);
    let r = ask(&model, &top(8.0, 2.0), SKEW);
    assert_eq!((r.snap, r.relation), (Snap::Ground, None));
    assert_close(r.point, v(8.0, 2.0, 0.0));
}

#[test]
fn a_sloping_edge_has_an_upright_perpendicular_too() {
    // A rafter in the plane y = 0, drawn without faces; a web square to it.
    let rafter = [v(-4.0, 0.0, -3.0), v(8.0, 0.0, 6.0)];
    let model = lines(&[[v(50.0, 0.0, 0.0), v(51.0, 0.0, 0.0)]]);
    let r = ask(&model, &front(3.1, -3.9), rafter);
    assert_line(r, PERPENDICULAR, v(3.0, 0.0, -4.0));
    let r = ask(&model, &front(4.1, 2.9), rafter);
    assert_line(r, PARALLEL, v(4.0, 0.0, 3.0));
    // And the level one, across the plane.
    let rafter = [DVec3::ZERO, v(4.0, 3.0, 2.0)];
    let r = ask(&model, &iso(v(-3.0, 4.0, 0.0)), rafter);
    assert_line(r, PERPENDICULAR, v(-3.0, 4.0, 0.0));
}

/// A roof through the origin: its eaves run along (4, 3, 0), its slope along the second
/// direction. Corners, eaves direction, slope direction.
fn roof() -> ([DVec3; 4], DVec3, DVec3) {
    let eaves = v(0.8, 0.6, 0.0);
    let slope = v(-0.6, 0.8, 0.0) * 0.8 - DVec3::Z * 0.6;
    let p = |x: f64, y: f64| eaves * x + slope * y;
    let corners = [p(-9.0, -7.0), p(8.0, -7.0), p(8.0, 9.0), p(-9.0, 9.0)];
    (corners, eaves, slope)
}

#[test]
fn on_a_face_the_perpendicular_lies_in_it() {
    let (corners, _, slope) = roof();
    let model = lines(&ring(&corners));
    let edge = [corners[0], corners[1]];
    for along in [3.0, 6.0, -3.0] {
        let r = ask(&model, &iso(slope * along + v(0.1, 0.0, 0.0)), edge);
        assert_line(r, PERPENDICULAR, slope);
    }
    // The level one is not offered there as well.
    let level = v(-0.6, 0.8, 0.0);
    let q = (1..8).map(|i| level * f64::from(i));
    for q in q.chain([v(0.0, 0.0, 2.0)]) {
        let r = ask(&model, &iso(q), edge);
        assert!(
            r.point.length() < 1e-9 || r.point.normalize().dot(level).abs() < 0.99,
            "{r:?}"
        );
    }
    // A face that doesn't hold the anchor is not what is being drawn on.
    let raised = Probe {
        anchor: Some(v(0.0, 0.0, 3.0)),
        ..iso(v(0.0, 0.0, 3.0) + level * 3.0)
    };
    let r = ask(&model, &raised, edge);
    assert_eq!((r.snap, r.relation), (Snap::Along, PERPENDICULAR));
    assert!((r.point - v(0.0, 0.0, 3.0)).cross(level).length() < 1e-9);
}

#[test]
fn from_a_post_the_perpendicular_goes_straight_to_it() {
    let post = [v(6.0, 2.0, 1.0), v(6.0, 2.0, 4.0)];
    let model = lines(&[[v(50.0, 0.0, 0.0), v(51.0, 0.0, 0.0)]]);
    let r = ask(&model, &top(3.0, 1.2), post);
    assert_line(r, PERPENDICULAR, v(6.0, 2.0, 0.0));
    // Nothing from a point on the post but the axes.
    let on_post = Probe {
        anchor: Some(v(6.0, 2.0, 0.0)),
        ..top(3.0, 1.2)
    };
    let r = ask(&model, &on_post, post);
    assert_eq!((r.snap, r.relation), (Snap::Ground, None));
}

// -- against the axes --------------------------------------------------------------

#[test]
fn along_an_axis_the_axis_is_named() {
    let model = lines(&[[v(50.0, 0.0, 0.0), v(51.0, 0.0, 0.0)]]);
    let edge = [v(3.0, 5.0, 2.0), v(9.0, 5.0, 2.0)];
    for (x, y, axis) in [(4.0, 0.3, 0), (0.2, -4.0, 1)] {
        let r = ask(&model, &top(x, y), edge);
        assert_eq!((r.snap, r.axis), (Snap::OnAxis(axis), Some(axis)));
        assert_eq!(r.relation, None);
    }
}

#[test]
fn a_hair_off_an_axis_is_the_axis() {
    // 3 mm at 100 m, which the hint would call on the axis anyway.
    let model = lines(&[[v(50.0, 9.0, 0.0), v(51.0, 9.0, 0.0)]]);
    let edge = [v(0.0, 5.0, 0.0), v(100.0, 5.003, 0.0)];
    let r = ask(&model, &top(100.0, 0.01), edge);
    assert_eq!((r.snap, r.relation), (Snap::OnAxis(0), None));
    assert_close(r.point, v(100.0, 0.0, 0.0));
}

#[test]
fn the_nearest_line_wins() {
    let model = lines(&[[v(50.0, 0.0, 0.0), v(51.0, 0.0, 0.0)]]);
    // At x = 10 this is 0.4 m from red, both in reach.
    let edge = [v(0.0, 9.0, 0.0), v(10.0, 9.4, 0.0)];
    let r = ask(&model, &top(10.0, 0.15), edge);
    assert_eq!((r.snap, r.relation), (Snap::OnAxis(0), None));
    let r = ask(&model, &top(10.0, 0.25), edge);
    assert_line(r, PARALLEL, v(10.0, 0.4, 0.0));
}

#[test]
fn a_line_that_looks_like_an_axis_gives_way_to_it() {
    // Seen from the front, level lines all lie on red.
    let model = lines(&[[v(50.0, 0.0, 0.0), v(51.0, 0.0, 0.0)]]);
    for i in 1..60 {
        let r = ask(&model, &front(0.13 * f64::from(i) + 0.6, 0.2), SKEW);
        assert_eq!((r.snap, r.relation), (Snap::OnAxis(0), None), "{r:?}");
    }
    // And from above, the parallel and the upright perpendicular of a slope look the same.
    let slope = [DVec3::ZERO, v(4.0, 3.0, 2.0)];
    for i in 1..60 {
        let t = 0.05 * f64::from(i) + 0.2;
        let r = ask(&model, &top(4.0 * t, 3.0 * t + 0.1), slope);
        assert_eq!((r.snap, r.relation), (Snap::Along, PARALLEL), "{r:?}");
    }
}

// -- with other snaps --------------------------------------------------------------

/// Crosses the parallel of `SKEW` at (8, 6, 0).
const THIRD: [DVec3; 2] = [DVec3::new(8.0, -4.0, 0.0), DVec3::new(8.0, 11.0, 0.0)];

#[test]
fn a_line_ends_where_it_crosses_an_edge() {
    let model = lines(&[SKEW, THIRD]);
    let r = ask(&model, &top(8.3, 6.3), SKEW);
    assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
    assert_close(r.point, v(8.0, 6.0, 0.0));
    assert_eq!((r.axis, r.relation), (None, PARALLEL));
    // Further along, the edge alone.
    let r = ask(&model, &top(8.3, 8.0), SKEW);
    assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
    assert_close(r.point, v(8.0, 8.0, 0.0));
    assert_eq!(r.relation, None);
    // Where an axis crosses it, as before.
    let r = ask(&model, &top(8.1, 0.2), SKEW);
    assert_close(r.point, v(8.0, 0.0, 0.0));
    assert_eq!((r.axis, r.relation), (Some(0), None));
    // The perpendicular ends square on the reference itself.
    let r = ask(
        &model,
        &top(-3.0, 4.0),
        [v(0.0, 6.0, 0.0), v(4.0, 9.0, 0.0)],
    );
    assert_line(r, PERPENDICULAR, v(-3.0, 4.0, 0.0));
    let wide = [v(-11.0, -2.0, 0.0), v(9.0, 13.0, 0.0)];
    let model = lines(&[wide]);
    let r = ask(&model, &top(-3.1, 4.2), wide);
    assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
    assert_eq!(r.relation, PERPENDICULAR);
    assert!(r.point.dot(v(4.0, 3.0, 0.0)).abs() < 1e-9, "{r:?}");
}

#[test]
fn points_come_first_and_say_when_they_are_on_a_line() {
    let on = [v(8.0, 6.0, 0.0), v(9.0, 1.0, 0.0)];
    let r = ask(&lines(&[on]), &top(7.8, 5.8), SKEW);
    assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");
    assert_close(r.point, on[0]);
    assert_eq!(r.relation, PARALLEL);
    let beside = on.map(|p| p + v(0.3, 0.0, 0.0));
    let r = ask(&lines(&[beside]), &top(8.0, 6.0), SKEW);
    assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");
    assert_close(r.point, beside[0]);
    assert_eq!(r.relation, None);
}

#[test]
fn a_hidden_line_is_not_offered() {
    // A slab between the viewer and the parallel.
    let slab = [
        v(2.0, 1.0, 5.0),
        v(12.0, 1.0, 5.0),
        v(12.0, 11.0, 5.0),
        v(2.0, 11.0, 5.0),
    ];
    let r = ask(&lines(&ring(&slab)), &top(6.0, 4.5), SKEW);
    assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");
    assert_eq!(r.relation, None);
}

// -- locked ------------------------------------------------------------------------

/// The direction of the answer, as a tool takes it when Shift goes down.
fn lock_of(r: Inference) -> Option<DVec3> {
    Some(r.point.normalize())
}

#[test]
fn a_locked_parallel_ends_on_a_third_edge_a_face_or_level_with_a_point() {
    let wall = [
        v(12.0, -5.0, -2.0),
        v(12.0, 30.0, -2.0),
        v(12.0, 30.0, 6.0),
        v(12.0, -5.0, 6.0),
    ];
    let mut all = ring(&wall);
    all.extend([THIRD, [v(-8.0, 0.0, 0.0), v(-8.0, 3.0, 0.0)]]);
    let model = lines(&all);
    let lock = lock_of(ask(&model, &top(4.1, 2.9), SKEW));
    // The third edge, pointed at well away from the line.
    for y in [-3.0, -1.0, 1.0, 8.5] {
        let r = ask(
            &model,
            &Probe {
                lock,
                ..top(8.2, y)
            },
            SKEW,
        );
        assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
        assert_close(r.point, v(8.0, 6.0, 0.0));
        assert_eq!(r.relation, PARALLEL);
    }
    // The wall.
    let on_wall = Probe {
        lock,
        ..iso(v(12.0, 20.0, 1.0))
    };
    let r = ask(&model, &on_wall, SKEW);
    assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");
    assert_close(r.point, v(12.0, 9.0, 0.0));
    assert_eq!(r.relation, PARALLEL);
    // Level with the end of another line: (-8, 3) onto (4, 3) / 5.
    let r = ask(
        &model,
        &Probe {
            lock,
            ..top(-8.1, 3.1)
        },
        SKEW,
    );
    assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");
    assert_close(r.point, v(4.0, 3.0, 0.0) * (-23.0 / 25.0));
    assert_eq!(r.relation, PARALLEL);
}

#[test]
fn a_lock_says_how_it_lies_to_the_edge() {
    let model = lines(&[[v(50.0, 0.0, 0.0), v(51.0, 0.0, 0.0)]]);
    let locked = |a: DVec3, edge| {
        let probe = Probe {
            lock: Some(a),
            ..top(5.0, 5.0)
        };
        let r = ask(&model, &probe, edge);
        assert_eq!(r.snap, Snap::Along);
        (r.axis, r.relation)
    };
    assert_eq!(locked(v(8.0, 6.0, 0.0), SKEW), (None, PARALLEL));
    assert_eq!(locked(v(-4.0, -3.0, 0.0), SKEW), (None, PARALLEL));
    // Any perpendicular, also one that isn't offered without the lock.
    assert_eq!(locked(v(-3.0, 4.0, 0.0), SKEW), (None, PERPENDICULAR));
    assert_eq!(locked(v(-3.0, 4.0, 2.0), SKEW), (None, PERPENDICULAR));
    assert_eq!(locked(v(1.0, 1.0, 0.0), SKEW), (None, None));
    assert_eq!(locked(DVec3::X, SKEW), (Some(0), None));
    assert_eq!(locked(DVec3::X, AXES_EDGE), (Some(0), None));
}

const AXES_EDGE: [DVec3; 2] = [DVec3::new(0.0, 3.0, 0.0), DVec3::new(0.0, 9.0, 0.0)];

// -- components --------------------------------------------------------------------

#[test]
fn an_edge_deep_in_a_component_is_a_reference() {
    // Two deep: turned, mirrored, and the outer one stretched.
    let mut model = Model::new();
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
    let edge = SKEW.map(|p| back.transform_point3(p));
    add(&mut model, BodyId::Definition(inner), &[edge]);
    place(&mut model, BodyId::Definition(outer), inner, inside);
    place(&mut model, BodyId::Root, outer, outside);

    let over = Probe {
        anchor: None,
        ..top(11.0, 10.9)
    };
    let root = EditPath::root();
    let ends = edge_under(&model, &root, true, &over).expect("the edge");
    assert_close(ends[0], SKEW[0]);
    assert_close(ends[1], SKEW[1]);
    let r = ask(&model, &top(-4.0, -3.1), ends);
    assert_line(r, PARALLEL, v(4.0, 3.0, 0.0));
}

#[test]
fn the_edge_under_the_cursor() {
    let far = [v(20.0, 0.0, 0.0), v(30.0, 0.0, 0.0)];
    let slab = [
        v(19.0, -3.0, 5.0),
        v(24.0, -3.0, 5.0),
        v(24.0, 3.0, 5.0),
        v(19.0, 3.0, 5.0),
    ];
    let mut all = ring(&slab);
    all.push(far);
    let mut model = lines(&all);
    let root = EditPath::root();
    assert_eq!(
        edge_under(&model, &root, true, &top(27.0, 0.4)),
        Some(far),
        "in reach"
    );
    assert_eq!(edge_under(&model, &root, true, &top(27.0, 0.6)), None);
    assert_eq!(edge_under(&model, &root, true, &top(21.0, 0.0)), None);

    // From inside an open component, the rest of the model counts when it is shown.
    let part = define(&mut model);
    let at = DMat4::from_rotation_translation(
        DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
        v(27.0, 0.0, 0.0),
    );
    let i = place(&mut model, BodyId::Root, part, at);
    let path = root.open(&model, i).unwrap();
    let ends = edge_under(&model, &path, true, &top(0.2, 1.0)).expect("the edge");
    assert_close(ends[0], v(0.0, 7.0, 0.0));
    assert_close(ends[1], v(0.0, -3.0, 0.0));
    assert_eq!(edge_under(&model, &path, false, &top(0.2, 1.0)), None);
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
fn in_a_stretched_component_perpendicular_is_as_it_shows() {
    let stretch = DMat4::from_scale(v(1.0, 2.0, 1.0));
    let (model, path, axes) = opened(stretch);
    // (4, 1.5, 0) shows as (4, 3, 0), so the perpendicular shows as (-3, 4, 0).
    let edge = [v(0.0, 9.0, 0.0), v(4.0, 10.5, 0.0)];
    let probe = Probe {
        axes,
        ..top(-3.0, 2.1)
    };
    let r = infer_with_reference(&model, &path, true, &probe, &beside(edge)).unwrap();
    assert_line(r, PERPENDICULAR, v(-3.0, 2.0, 0.0));
    let probe = Probe {
        axes,
        ..top(4.0, 1.6)
    };
    let r = infer_with_reference(&model, &path, true, &probe, &beside(edge)).unwrap();
    assert_line(r, PARALLEL, v(4.0, 1.5, 0.0));
}

#[test]
fn on_a_face_of_a_stretched_component_too() {
    let stretch = DMat4::from_scale(v(1.0, 2.0, 1.0));
    let (mut model, path, axes) = opened(stretch);
    let back = stretch.inverse();
    let (corners, _, slope) = roof();
    let corners = corners.map(|p| back.transform_point3(p));
    let body = path.body(&model).unwrap();
    add(&mut model, body, &ring(&corners));
    let slope = back.transform_vector3(slope);
    for along in [3.0, 6.0, -3.0] {
        let probe = Probe {
            axes,
            ..iso(slope * along)
        };
        let edge = beside([corners[0], corners[1]]);
        let r = infer_with_reference(&model, &path, true, &probe, &edge).unwrap();
        assert_line(r, PERPENDICULAR, slope);
    }
}

// -- nothing to go by --------------------------------------------------------------

#[test]
fn no_anchor_or_no_direction_changes_nothing() {
    let model = lines(&[SKEW, THIRD]);
    let root = EditPath::root();
    let point = [v(1.0, 1.0, 0.0); 2];
    let nan = [DVec3::NAN, DVec3::ZERO];
    for (x, y) in [(8.0, 6.0), (4.0, 3.0), (-3.0, 4.0), (2.0, 0.1)] {
        let loose = Probe {
            anchor: None,
            ..top(x, y)
        };
        let want = infer_in(&model, &root, true, &loose);
        let got = infer_with_reference(&model, &root, true, &loose, &beside(SKEW));
        assert_eq!(got, want);
        for edge in [point, nan] {
            let want = infer_in(&model, &root, true, &top(x, y));
            let got = infer_with_reference(&model, &root, true, &top(x, y), &beside(edge));
            assert_eq!(got, want);
        }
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

/// Sine and cosine of the angle between two directions.
fn angle(a: DVec3, b: DVec3) -> (f64, f64) {
    let (a, b) = (a.normalize(), b.normalize());
    (a.cross(b).length(), a.dot(b).abs())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// On the parallel, in any open component, something is offered at least as near as it is,
    /// and it is the parallel unless an axis or an edge's line is as near.
    #[test]
    fn the_parallel_is_found(
        at in open_at(),
        edge in (point(), point()).prop_filter("long", |(a, b)| a.distance(*b) > 1.0),
        anchor in point(),
        along in prop_oneof![-9.0f64..-2.0, 2.0f64..9.0],
    ) {
        let (model, path, axes) = opened(at);
        let edge = [edge.0, edge.1];
        let r = (edge[1] - edge[0]).normalize();
        prop_assume!(iso_dir().cross(r).length() > 0.2);
        prop_assume!(axes.iter().all(|a| a.cross(r).length() > 1e-3));
        let aim = anchor + r * along;
        let probe = Probe { anchor: Some(anchor), axes, ..iso(aim) };
        let got = infer_with_reference(&model, &path, true, &probe, &beside(edge)).unwrap();
        if got.axis.is_none() {
            prop_assert_eq!((got.snap, got.relation), (Snap::Along, PARALLEL));
            prop_assert!(got.point.distance(aim) < 1e-6, "{:?}", got.point);
        } else {
            // Only an axis that looks the same there.
            let off = iso_project(got.point).unwrap().distance(probe.cursor);
            prop_assert!(off <= 0.011, "{} px", off);
        }
    }

    /// Among any edges and faces, in any open component, locked or not: what is said of the
    /// answer is true in the world, and the point is where it is said to be.
    #[test]
    fn the_hint_is_true(
        at in open_at(),
        boxes in prop::collection::vec((point(), 1.0f64..8.0, point()), 1..5),
        edge in (point(), point()).prop_filter("long", |(a, b)| a.distance(*b) > 1.0),
        anchor in point(),
        on in 0usize..3,
        aim in point(),
        lock in prop::option::weighted(0.3, 0usize..3),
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
        let edge = [edge.0, edge.1];
        let world = DMat3::from_mat4(at);
        let run = world * (edge[1] - edge[0]);
        let level = (world * axes[2]).cross(run);
        prop_assume!(level.length() > 0.1);
        let ways = [run, level, run.cross(level)].map(|w| (world.inverse() * w).normalize());
        let probe = Probe {
            anchor: Some(anchor),
            axes,
            lock: lock.map(|i| ways[i]),
            ..iso(anchor + ways[on] * aim.x + aim * 0.01)
        };
        let got = infer_with_reference(&model, &path, true, &probe, &beside(edge));
        let Some(got) = got else { return Ok(()) };
        let plain = infer_in(&model, &path, true, &probe).map(|r| (r.snap, r.point, r.axis));
        let away = got.point - anchor;
        match got.relation {
            None => prop_assert_eq!(Some((got.snap, got.point, got.axis)), plain),
            Some(relation) => {
                prop_assert_eq!(got.axis, None);
                prop_assert!(away.length() > LINEAR_TOL);
                let (sin, cos) = angle(world * away, run);
                let off = if relation == Relation::Parallel { sin } else { cos };
                prop_assert!(off < 1e-3, "{:?} is off by {}", relation, off);
            }
        }
        if let Some(i) = lock {
            prop_assert!(away.cross(ways[i]).length() < 1e-8);
        }
        if let Snap::OnEdge(e) = got.snap {
            let ctx = model.body(body).unwrap().geometry();
            let [a, b] = ctx.edge(e).unwrap().ends.map(|v| ctx.vertex(v).unwrap().position);
            let s = ((got.point - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            prop_assert!(got.point.distance(a + (b - a) * s) < LINEAR_TOL * 1.01);
        }
    }
}
