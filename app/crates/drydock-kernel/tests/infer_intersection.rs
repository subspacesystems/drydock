// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Where two edges cross between their ends is a snap, also when they are in different
//! components (`docs/specs/m22-snap-intersection.md`).

use drydock_kernel::editpath::EditPath;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::infer::*;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use glam::{DMat4, DQuat, DVec2, DVec3};
use proptest::prelude::*;

const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn assert_close(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-9, "{a:?} != {b:?}");
}

/// Looking straight down, parallel: 10 pixels per meter, screen = 10 * (x, y).
fn top_project(q: DVec3) -> Option<DVec2> {
    Some(DVec2::new(q.x, q.y) * 10.0)
}

/// Top view with the cursor over (x, y), no anchor. Radius 5 px (0.5 m).
fn top(x: f64, y: f64) -> Probe<'static> {
    Probe {
        cursor: DVec2::new(x, y) * 10.0,
        origin: v(x, y, 100.0),
        dir: DVec3::NEG_Z,
        parallel: true,
        project: &top_project,
        radius: 5.0,
        anchor: None,
        axes: AXES,
        centers: &[],
        lock: None,
    }
}

fn iso_dir() -> DVec3 {
    v(-1.0, -1.0, -1.0).normalize()
}

fn iso_right() -> DVec3 {
    v(1.0, -1.0, 0.0).normalize()
}

fn iso_up() -> DVec3 {
    iso_dir().cross(iso_right())
}

/// Parallel view from (+1, +1, +1): 10 pixels per meter.
fn iso_project(q: DVec3) -> Option<DVec2> {
    Some(DVec2::new(q.dot(iso_right()), q.dot(iso_up())) * 10.0)
}

/// The view from (+1, +1, +1), the cursor `off` pixels from the world point `q`.
fn iso(q: DVec3, off: DVec2) -> Probe<'static> {
    let cursor = iso_project(q).unwrap() + off;
    let across = iso_right() * (cursor.x / 10.0) + iso_up() * (cursor.y / 10.0);
    Probe {
        cursor,
        origin: across - iso_dir() * 100.0,
        dir: iso_dir(),
        project: &iso_project,
        ..top(0.0, 0.0)
    }
}

// -- models ------------------------------------------------------------------------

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

/// Adds the edges between the points as they are: nothing is split or merged.
fn raw(m: &mut Model, body: BodyId, edges: &[(DVec3, DVec3)]) -> Vec<EdgeId> {
    let mut out = Vec::new();
    m.edit_geometry(body, &mut ModelEdit::new(), |ctx, log| {
        for &(a, b) in edges {
            let (a, b) = (ctx.insert_vertex(a, log), ctx.insert_vertex(b, log));
            out.push(ctx.insert_edge(a, b, log).unwrap());
        }
    })
    .unwrap();
    out
}

/// A square face on the corner (x, y), at height `z`.
fn square(m: &mut Model, body: BodyId, x: f64, y: f64, z: f64, size: f64) {
    let p = [
        v(x, y, z),
        v(x + size, y, z),
        v(x + size, y + size, z),
        v(x, y + size, z),
    ];
    m.edit_geometry(body, &mut ModelEdit::new(), |ctx, log| {
        for i in 0..4 {
            ctx.add_edge(p[i], p[(i + 1) % 4], log).unwrap();
        }
    })
    .unwrap();
}

/// A loose edge, and one inside a component placed at the origin.
fn loose_and_inside(loose: (DVec3, DVec3), inside: (DVec3, DVec3)) -> (Model, [EdgeId; 2]) {
    let mut m = Model::new();
    let a = raw(&mut m, BodyId::Root, &[loose])[0];
    let part = define(&mut m);
    // A first edge far away, so that the two edges have different ids.
    let far = (v(900.0, 0.0, 0.0), v(950.0, 0.0, 0.0));
    let b = raw(&mut m, BodyId::Definition(part), &[far, inside])[1];
    place(&mut m, BodyId::Root, part, DMat4::IDENTITY);
    (m, [a, b])
}

/// A loose edge along red and one in a component along green. They cross at (20, 0, 0), far from
/// their ends and middles.
fn plain() -> (Model, [EdgeId; 2]) {
    loose_and_inside(
        (v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0)),
        (v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0)),
    )
}

fn ask(m: &Model, probe: &Probe) -> Inference {
    infer_model(m, probe).expect("an inference")
}

fn assert_cross(got: Inference, edges: [EdgeId; 2], point: DVec3) {
    assert_eq!(
        got.snap,
        Snap::Intersection(edges[0], edges[1]),
        "{:?}",
        got.point
    );
    assert_close(got.point, point);
}

fn is_cross(got: &Inference) -> bool {
    matches!(got.snap, Snap::Intersection(..))
}

// -- where it snaps ----------------------------------------------------------------

#[test]
fn a_loose_edge_crosses_one_in_a_component() {
    let (m, edges) = plain();
    for (x, y) in [(20.0, 0.0), (20.3, 0.1), (19.7, -0.3), (20.0, 0.49)] {
        assert_cross(ask(&m, &top(x, y)), edges, v(20.0, 0.0, 0.0));
    }
    // Further along either edge it is a plain snap on that edge.
    let r = ask(&m, &top(20.1, 0.6));
    assert_eq!(r.snap, Snap::OnEdge(edges[1]));
    let r = ask(&m, &top(20.7, 0.1));
    assert_eq!(r.snap, Snap::OnEdge(edges[0]));
}

#[test]
fn edges_of_two_components_cross() {
    let mut m = Model::new();
    let along = (v(0.0, 0.0, 0.0), v(5.0, 0.0, 0.0));
    let inner = define(&mut m);
    let first = raw(&mut m, BodyId::Definition(inner), &[along])[0];
    // Two deep, stretched and turned on the way: (20, -2, 0) to (20, 8, 0) in the root.
    let outer = define(&mut m);
    let quarter = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
    let turned = DMat4::from_rotation_translation(quarter, v(3.0, 0.0, 0.0));
    place(&mut m, BodyId::Definition(outer), inner, turned);
    let to = DMat4::from_translation(v(17.0, -2.0, 0.0)) * DMat4::from_scale(v(1.0, 2.0, 1.0));
    place(&mut m, BodyId::Root, outer, to);
    let other = define(&mut m);
    let second = raw(&mut m, BodyId::Definition(other), &[along, along])[1];
    let to = DMat4::from_translation(v(14.0, 1.0, 0.0)) * DMat4::from_scale(v(3.0, 1.0, 1.0));
    place(&mut m, BodyId::Root, other, to);

    let r = ask(&m, &top(20.2, 0.8));
    assert!(is_cross(&r), "{r:?}");
    assert_close(r.point, v(20.0, 1.0, 0.0));
    let Snap::Intersection(a, b) = r.snap else {
        unreachable!()
    };
    assert_eq!(a, first);
    // The lower of the two edges that lie on each other.
    assert!(b < second, "{b:?}");
}

#[test]
fn two_places_of_one_component_cross() {
    let mut m = Model::new();
    let part = define(&mut m);
    let run = (v(-4.0, 0.0, 0.0), v(6.0, 0.0, 0.0));
    let e = raw(&mut m, BodyId::Definition(part), &[run])[0];
    place(&mut m, BodyId::Root, part, DMat4::IDENTITY);
    let quarter = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2);
    place(&mut m, BodyId::Root, part, quarter);
    assert_cross(ask(&m, &top(0.3, -0.2)), [e, e], DVec3::ZERO);
}

#[test]
fn edges_of_one_body_that_were_never_split_cross() {
    // An import can have these. Drawing never makes them.
    let mut m = Model::new();
    let edges = raw(
        &mut m,
        BodyId::Root,
        &[
            (v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0)),
            (v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0)),
        ],
    );
    let want = v(20.0, 0.0, 0.0);
    assert_cross(ask(&m, &top(20.2, 0.2)), [edges[0], edges[1]], want);
    let bare = infer(m.root().geometry(), &top(20.2, 0.2)).unwrap();
    assert_cross(bare, [edges[0], edges[1]], want);
}

#[test]
fn a_perspective_view_finds_the_crossing() {
    fn project(q: DVec3) -> Option<DVec2> {
        let w = 10.0 - q.z;
        (w > 1e-9).then(|| DVec2::new(q.x, q.y) * (100.0 / w))
    }
    let (m, edges) = loose_and_inside(
        (v(1.0, 0.0, 2.0), v(9.0, 0.0, 2.0)),
        (v(3.0, -1.0, 2.0), v(3.0, 4.0, 2.0)),
    );
    let cursor = DVec2::new(37.5 + 2.0, 1.5);
    let probe = Probe {
        cursor,
        origin: v(0.0, 0.0, 10.0),
        dir: v(cursor.x / 100.0, cursor.y / 100.0, -1.0),
        parallel: false,
        project: &project,
        ..top(0.0, 0.0)
    };
    assert_cross(ask(&m, &probe), edges, v(3.0, 0.0, 2.0));
}

#[test]
fn the_nearest_crossing_wins() {
    let mut m = Model::new();
    raw(
        &mut m,
        BodyId::Root,
        &[(v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0))],
    );
    let part = define(&mut m);
    raw(
        &mut m,
        BodyId::Definition(part),
        &[
            (v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0)),
            (v(20.4, -2.0, 0.0), v(20.4, 8.0, 0.0)),
        ],
    );
    place(&mut m, BodyId::Root, part, DMat4::IDENTITY);
    for (x, want) in [(20.1, 20.0), (20.3, 20.4)] {
        let r = ask(&m, &top(x, 0.2));
        assert!(is_cross(&r), "{r:?}");
        assert_close(r.point, v(want, 0.0, 0.0));
    }
}

#[test]
fn moving_a_component_moves_the_crossing() {
    let (mut m, edges) = plain();
    assert_cross(ask(&m, &top(20.1, 0.1)), edges, v(20.0, 0.0, 0.0));
    let (id, mut instance) = {
        let (id, i) = m.root().instances().next().unwrap();
        (id, i.clone())
    };
    instance.transform = DMat4::from_translation(v(-2.0, 0.0, 0.0));
    m.set_instance(BodyId::Root, id, instance, &mut ModelEdit::new())
        .unwrap();
    assert_cross(ask(&m, &top(18.1, 0.1)), edges, v(18.0, 0.0, 0.0));
    assert_eq!(ask(&m, &top(20.1, 0.1)).snap, Snap::OnEdge(edges[0]));
}

// -- what counts as crossing -------------------------------------------------------

#[test]
fn edges_that_pass_each_other_do_not_cross() {
    for (gap, crosses) in [(8e-6, true), (-8e-6, true), (1e-4, false), (1.0, false)] {
        let (m, edges) = loose_and_inside(
            (v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0)),
            (v(20.0, -2.0, gap), v(20.0, 8.0, gap)),
        );
        let r = ask(&m, &top(20.1, 0.1));
        if crosses {
            // The point is on the open body's own edge.
            assert_cross(r, edges, v(20.0, 0.0, 0.0));
        } else {
            assert!(matches!(r.snap, Snap::OnEdge(_)), "gap {gap}: {r:?}");
        }
    }
}

#[test]
fn an_end_on_an_edge_is_an_endpoint() {
    // On it, just short of it and just past it.
    for y in [0.0, 6e-6, -6e-6] {
        let (m, _) = loose_and_inside(
            (v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0)),
            (v(20.0, y, 0.0), v(20.0, 8.0, 0.0)),
        );
        let r = ask(&m, &top(20.1, -0.1));
        assert!(matches!(r.snap, Snap::Endpoint(_)), "{y}: {r:?}");
        assert_close(r.point, v(20.0, y, 0.0));
    }
    // Well short of it, with its end out of reach.
    let (m, edges) = loose_and_inside(
        (v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0)),
        (v(20.0, 0.3, 0.0), v(20.0, 8.0, 0.0)),
    );
    let r = ask(&m, &top(20.0, -0.25));
    assert_eq!(r.snap, Snap::OnEdge(edges[0]));
}

#[test]
fn edges_along_each_other_do_not_cross() {
    let long = (v(0.0, 0.0, 0.0), v(30.0, 0.0, 0.0));
    // The short one lies on the long one, or tilts across it within the tolerance.
    for (from, to) in [(0.0, 0.0), (-4e-6, 8e-6)] {
        let short = (v(8.0, from, 0.0), v(12.0, to, 0.0));
        for (loose, inside) in [(long, short), (short, long)] {
            let (m, _) = loose_and_inside(loose, inside);
            for i in 0..14 {
                let r = ask(&m, &top(7.3 + 0.4 * f64::from(i), 0.1));
                assert!(!is_cross(&r), "{r:?}");
            }
        }
    }
}

// -- next to other snaps -----------------------------------------------------------

#[test]
fn endpoints_midpoints_and_centers_win() {
    let red = (v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0));
    let (m, _) = loose_and_inside(red, (v(20.0, -0.3, 0.0), v(20.0, 8.0, 0.0)));
    let r = ask(&m, &top(20.0, 0.0));
    assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");

    let (m, edges) = loose_and_inside(red, (v(20.0, -4.0, 0.0), v(20.0, 4.4, 0.0)));
    let r = ask(&m, &top(20.0, 0.0));
    assert_eq!(r.snap, Snap::Midpoint(edges[1]));
    // Out of the midpoint's reach, still in the crossing's.
    let r = ask(&m, &top(20.0, -0.35));
    assert_cross(r, edges, v(20.0, 0.0, 0.0));

    let (m, _) = plain();
    let centers = [v(20.3, 0.3, 0.0)];
    let probe = Probe {
        centers: &centers,
        ..top(20.0, 0.0)
    };
    assert_eq!(ask(&m, &probe).snap, Snap::Center(0));
}

#[test]
fn it_wins_over_where_an_axis_crosses_an_edge() {
    let (m, edges) = plain();
    // Green from the anchor crosses the loose edge at (20.2, 0, 0), right under the cursor.
    let probe = Probe {
        anchor: Some(v(20.2, 5.0, 0.0)),
        ..top(20.2, 0.0)
    };
    let r = ask(&m, &probe);
    assert_cross(r, edges, v(20.0, 0.0, 0.0));
    assert_eq!(r.axis, None);
    // The axis is named when the crossing is on it.
    let probe = Probe {
        anchor: Some(v(16.0, 0.0, 0.0)),
        ..top(20.2, 0.2)
    };
    let r = ask(&m, &probe);
    assert_cross(r, edges, v(20.0, 0.0, 0.0));
    assert_eq!(r.axis, Some(0));
}

#[test]
fn a_locked_direction_ends_level_with_it() {
    let (m, edges) = plain();
    let probe = Probe {
        anchor: Some(v(11.0, 0.3, 0.0)),
        lock: Some(DVec3::X),
        ..top(20.2, 0.2)
    };
    let r = ask(&m, &probe);
    assert_cross(r, edges, v(20.0, 0.3, 0.0));
    assert_eq!(r.axis, Some(0));
}

#[test]
fn picking_is_about_the_edge_under_the_cursor() {
    let (m, edges) = plain();
    assert_eq!(
        pick_model(&m, &top(20.3, 0.1)),
        Some(Entity::Edge(edges[0]))
    );
    let part = m.root().instances().next().unwrap().0;
    assert_eq!(
        pick_model(&m, &top(20.1, 0.3)),
        Some(Entity::Instance(part))
    );
}

// -- hidden ------------------------------------------------------------------------

#[test]
fn a_hidden_crossing_is_skipped() {
    let (mut m, edges) = plain();
    // A roof over the crossing and everything near it.
    square(&mut m, BodyId::Root, 12.0, -9.0, 2.0, 10.0);
    let r = ask(&m, &top(20.1, 0.1));
    assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");

    // The next one, further from the cursor, is beside the roof.
    let (mut m, _) = plain();
    let inside = BodyId::Definition(m.root().instances().next().unwrap().1.definition);
    raw(&mut m, inside, &[(v(20.4, -2.0, 0.0), v(20.4, 8.0, 0.0))]);
    square(&mut m, BodyId::Root, 10.2, -9.0, 2.0, 10.0);
    let r = ask(&m, &top(20.1, 0.1));
    assert!(is_cross(&r), "{r:?}");
    assert_close(r.point, v(20.4, 0.0, 0.0));
    assert!(!matches!(r.snap, Snap::Intersection(a, b) if [a, b] == edges));
}

/// The second edge's face doesn't hide the crossing, though the tolerance puts it in front.
#[test]
fn the_face_of_the_second_edge_never_hides_it() {
    fn project(q: DVec3) -> Option<DVec2> {
        Some(DVec2::new(q.y, q.z) * 10.0)
    }
    // A square 8 micrometers up, seen from low over its far side. The loose edge passes its near
    // side from below to above: the crossing, on the loose edge, is just under the square.
    let mut m = Model::new();
    let steep = (v(-1.0, 1.0, -3.0), v(1.5, 1.0, 4.5));
    let loose = raw(&mut m, BodyId::Root, &[steep])[0];
    let part = define(&mut m);
    square(&mut m, BodyId::Definition(part), 0.0, -2.0, 8e-6, 7.0);
    place(&mut m, BodyId::Root, part, DMat4::IDENTITY);
    let q = v(0.0, 1.0, 0.0);
    let dir = v(-1.0, 0.0, -0.05).normalize();
    let probe = Probe {
        cursor: project(q).unwrap(),
        origin: q - dir * 50.0,
        dir,
        project: &project,
        ..top(0.0, 0.0)
    };
    let r = ask(&m, &probe);
    assert!(
        matches!(r.snap, Snap::Intersection(a, _) if a == loose),
        "{r:?}"
    );
    assert!(r.point.distance(q) < LINEAR_TOL, "{r:?}");
}

/// Many edges on each other cross a loose one at the same point: the lowest id is named.
#[test]
fn the_lowest_edge_of_a_pile_is_named() {
    let mut m = Model::new();
    let red = (v(14.0, 0.0, 0.0), v(30.0, 0.0, 0.0));
    let loose = raw(&mut m, BodyId::Root, &[red])[0];
    let part = define(&mut m);
    let pile = [(v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0)); 60];
    let pile = raw(&mut m, BodyId::Definition(part), &pile);
    place(&mut m, BodyId::Root, part, DMat4::IDENTITY);
    let r = ask(&m, &top(20.1, 0.1));
    assert_cross(r, [loose, pile[0]], v(20.0, 0.0, 0.0));
}

#[test]
fn a_hidden_tag_takes_its_crossings_along() {
    let (mut m, edges) = plain();
    let part = m.root().instances().next().unwrap().0;
    let mut log = ModelEdit::new();
    let tag = m.add_tag("Hidden", &mut log).unwrap();
    m.assign_tag(part, Some(tag), &mut log).unwrap();
    m.set_tag_visible(tag, false, &mut log).unwrap();
    assert_eq!(ask(&m, &top(20.1, 0.1)).snap, Snap::OnEdge(edges[0]));
}

#[test]
fn an_open_component_crosses_the_edges_around_it() {
    let (mut m, edges) = plain();
    let lid = define(&mut m);
    let run = (v(0.0, 5.0, 0.0), v(25.0, 5.0, 0.0));
    let own = raw(&mut m, BodyId::Definition(lid), &[run, run])[0];
    let at = DMat4::from_translation(v(5.0, 0.0, 0.0));
    let lid = place(&mut m, BodyId::Root, lid, at);
    let path = EditPath::root().open(&m, lid).unwrap();
    // In the open body, 5 m along red: the other component's edge is at x = 15 there. The open
    // body's own edge comes first, whatever the order of the model.
    let r = infer_in(&m, &path, true, &top(15.2, 5.1)).unwrap();
    assert_cross(r, [own, edges[1]], v(15.0, 5.0, 0.0));
    // Two edges that are both outside cross too.
    let r = infer_in(&m, &path, true, &top(15.2, 0.1)).unwrap();
    assert!(is_cross(&r), "{r:?}");
    assert_close(r.point, v(15.0, 0.0, 0.0));
    // With the rest of the model hidden, neither is there.
    let r = infer_in(&m, &path, false, &top(15.2, 5.1)).unwrap();
    assert_eq!(r.snap, Snap::OnEdge(own));
}

// -- properties --------------------------------------------------------------------

fn coord() -> impl Strategy<Value = f64> {
    -10.0f64..10.0
}

fn point() -> impl Strategy<Value = DVec3> {
    (coord(), coord(), coord()).prop_map(DVec3::from)
}

/// Turned, moved, and stretched or mirrored.
fn transform() -> impl Strategy<Value = DMat4> {
    let size = || prop_oneof![-3.0f64..-0.5, 0.5f64..3.0];
    (point(), 0.0f64..6.0, point(), (size(), size(), size()))
        .prop_filter("an axis to turn about", |(a, ..)| a.length() > 0.1)
        .prop_map(|(a, by, to, size)| {
            let turn = DQuat::from_axis_angle(a.normalize(), by);
            DMat4::from_scale_rotation_translation(DVec3::from(size), turn, to)
        })
}

/// How far `p` is from the segment.
fn off_segment(p: DVec3, (a, b): (DVec3, DVec3)) -> f64 {
    let u = b - a;
    let s = ((p - a).dot(u) / u.dot(u)).clamp(0.0, 1.0);
    p.distance(a + u * s)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Two edges through one point snap there, whatever the components they are in and wherever
    /// the cursor is inside the radius. Moved apart they have no crossing.
    #[test]
    fn a_crossing_is_found_and_a_near_miss_is_not(
        crossing in point(),
        runs in (point(), point()),
        splits in (
            prop_oneof![0.2f64..0.4, 0.6f64..0.8],
            prop_oneof![0.2f64..0.4, 0.6f64..0.8],
        ),
        places in (prop::option::of(transform()), transform()),
        off in (-3.4f64..3.4, -3.4f64..3.4).prop_map(DVec2::from),
        miss in prop_oneof![Just(0.0), 2e-5f64..1.0, -1.0f64..-2e-5],
    ) {
        prop_assume!(runs.0.length() > 1.0 && runs.1.length() > 1.0);
        let (u, w) = (runs.0.normalize(), runs.1.normalize());
        prop_assume!(u.cross(w).length() > 0.1);
        // Long enough on screen for the ends and middles to be out of reach.
        prop_assume!(iso_dir().cross(u).length() > 0.2 && iso_dir().cross(w).length() > 0.2);
        let side = u.cross(w).normalize() * miss;
        let through = |run: DVec3, split: f64, by: DVec3| {
            (crossing - run * 200.0 * split + by, crossing + run * 200.0 * (1.0 - split) + by)
        };
        let (a, b) = (through(u, splits.0, DVec3::ZERO), through(w, splits.1, side));

        let mut m = Model::new();
        let mut put = |(from, to): (DVec3, DVec3), at: Option<DMat4>| {
            let Some(at) = at else {
                return raw(&mut m, BodyId::Root, &[(from, to)])[0];
            };
            let back = at.inverse();
            let part = define(&mut m);
            let inside = (back.transform_point3(from), back.transform_point3(to));
            let e = raw(&mut m, BodyId::Definition(part), &[inside])[0];
            place(&mut m, BodyId::Root, part, at);
            e
        };
        let edges = [put(a, places.0), put(b, Some(places.1))];
        let probe = iso(crossing, off);
        let got = ask(&m, &probe);
        if miss == 0.0 {
            prop_assert_eq!(got.snap, Snap::Intersection(edges[0], edges[1]));
            prop_assert!(got.point.distance(crossing) < 1e-7, "{:?} != {crossing:?}", got.point);
            prop_assert!(off_segment(got.point, a) < 1e-7);
            prop_assert!(off_segment(got.point, b) < LINEAR_TOL);
        } else {
            prop_assert!(!is_cross(&got), "{got:?}");
        }
    }

    /// Flat edges on a grid, each in the root or in one of three components: the answer is the
    /// nearest crossing in reach, worked out from the edges' equations.
    #[test]
    fn the_nearest_crossing_in_reach_wins(
        ends in prop::collection::vec(((0i32..7, 0i32..7), (0i32..7, 0i32..7), 0usize..4), 2..9),
        cursor in (0.0f64..6.0, 0.0f64..6.0),
    ) {
        let mut m = Model::new();
        let parts = [define(&mut m), define(&mut m), define(&mut m)];
        let bodies = [
            BodyId::Root,
            BodyId::Definition(parts[0]),
            BodyId::Definition(parts[1]),
            BodyId::Definition(parts[2]),
        ];
        let ends: Vec<_> = ends.into_iter().filter(|(a, b, _)| a != b).collect();
        for &(a, b, body) in &ends {
            let at = |p: (i32, i32)| v(p.0.into(), p.1.into(), 0.0);
            raw(&mut m, bodies[body], &[(at(a), at(b))]);
        }
        for part in parts {
            place(&mut m, BodyId::Root, part, DMat4::IDENTITY);
        }
        let probe = top(cursor.0, cursor.1);
        let got = ask(&m, &probe);

        // Whole numbers: the sides of the other edge the ends are on, exactly.
        let side = |a: (i32, i32), b: (i32, i32), p: (i32, i32)| {
            (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
        };
        let mut nearest = f64::INFINITY;
        for (i, &(a, b, _)) in ends.iter().enumerate() {
            for &(c, e, _) in &ends[i + 1..] {
                let (sa, sb) = (side(c, e, a), side(c, e, b));
                let (sc, se) = (side(a, b, c), side(a, b, e));
                if sa * sb < 0 && sc * se < 0 {
                    let s = f64::from(sa) / f64::from(sa - sb);
                    let at = |p: (i32, i32)| DVec2::new(p.0.into(), p.1.into());
                    let p = at(a) + (at(b) - at(a)) * s;
                    nearest = nearest.min((p * 10.0).distance(probe.cursor));
                }
            }
        }
        match got.snap {
            Snap::Endpoint(_) | Snap::Midpoint(_) => {}
            Snap::Intersection(..) => {
                let screen = top_project(got.point).unwrap().distance(probe.cursor);
                prop_assert!((screen - nearest).abs() < 1e-6, "{screen} != {nearest}");
            }
            _ => prop_assert!(nearest > 5.0 - 1e-6, "{got:?} beat a crossing at {nearest} px"),
        }
    }
}
