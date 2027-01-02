// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A locked direction ends where its line meets the edge or face pointed at
//! (`docs/specs/m22-snap-lock-meets.md`).

use drydock_kernel::editpath::EditPath;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::infer::*;
use drydock_kernel::model::*;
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

/// Top view with the cursor over (x, y), locked along `lock` from the origin. Radius 5 px
/// (0.5 m).
fn top(x: f64, y: f64, lock: DVec3) -> Probe<'static> {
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
        lock: Some(lock),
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

/// The view from (+1, +1, +1) with the cursor on the world point `q`, locked along `lock`.
fn iso(q: DVec3, lock: DVec3) -> Probe<'static> {
    Probe {
        cursor: iso_project(q).unwrap(),
        origin: q - iso_dir() * 100.0,
        dir: iso_dir(),
        project: &iso_project,
        ..top(0.0, 0.0, lock)
    }
}

fn add(ctx: &mut Context, a: DVec3, b: DVec3) -> EdgeId {
    ctx.add_edge(a, b, &mut Edit::new()).unwrap();
    let at = |p| ctx.find_vertex(p, 1e-9).expect("vertex");
    ctx.edge_between(at(a), at(b)).expect("edge")
}

fn one(a: DVec3, b: DVec3) -> (Context, EdgeId) {
    let mut ctx = Context::new();
    let id = add(&mut ctx, a, b);
    (ctx, id)
}

fn polygon(ctx: &mut Context, points: &[DVec3]) {
    for (i, &p) in points.iter().enumerate() {
        add(ctx, p, points[(i + 1) % points.len()]);
    }
}

/// The face through these corners, alone in a context.
fn panel(points: &[DVec3]) -> (Context, FaceId) {
    let mut ctx = Context::new();
    polygon(&mut ctx, points);
    let f = ctx.faces().next().expect("a face").0;
    (ctx, f)
}

/// A wall across the red axis at x = 5, facing it.
fn wall() -> [DVec3; 4] {
    [
        v(5.0, -4.0, -3.0),
        v(5.0, 6.0, -3.0),
        v(5.0, 6.0, 7.0),
        v(5.0, -4.0, 7.0),
    ]
}

/// A slope over x = 10..20, y = -4..8 that the red axis enters at x = 13.
fn slope() -> [DVec3; 4] {
    [
        v(10.0, -4.0, 3.0),
        v(20.0, -4.0, -7.0),
        v(20.0, 8.0, -7.0),
        v(10.0, 8.0, 3.0),
    ]
}

fn ask(ctx: &Context, probe: &Probe) -> Inference {
    infer(ctx, probe).expect("a lock always answers")
}

fn assert_is(got: Inference, snap: Snap, point: DVec3) {
    assert_eq!(got.snap, snap, "{got:?}");
    assert_close(got.point, point);
}

// -- edges -------------------------------------------------------------------------

#[test]
fn an_edge_anywhere_along_it_gives_the_crossing() {
    // y = 2(x - 20): crosses red at x = 20.
    let (ctx, e) = one(v(18.0, -4.0, 0.0), v(28.0, 16.0, 0.0));
    for y in [-3.0, -0.3, 0.0, 0.4, 3.0, 9.0, 14.0] {
        let r = ask(&ctx, &top(20.0 + y / 2.0 + 0.2, y, DVec3::X));
        assert_is(r, Snap::OnEdge(e), v(20.0, 0.0, 0.0));
        assert_eq!(r.axis, Some(0));
    }
}

#[test]
fn along_the_line_the_crossing_has_the_normal_radius() {
    let (ctx, e) = one(v(18.0, -4.0, 0.0), v(28.0, 16.0, 0.0));
    for (x, y) in [(20.45, 0.0), (19.6, 0.2), (19.7, -0.3)] {
        let r = ask(&ctx, &top(x, y, DVec3::X));
        assert_is(r, Snap::OnEdge(e), v(20.0, 0.0, 0.0));
    }
    for x in [19.2, 20.9] {
        let r = ask(&ctx, &top(x, 0.1, DVec3::X));
        assert_is(r, Snap::Along, v(x, 0.0, 0.0));
    }
}

#[test]
fn any_direction_and_either_way() {
    let lock = v(3.0, 4.0, 0.0);
    let (ctx, e) = one(v(-10.0, -8.0, 0.0), v(8.0, -8.0, 0.0));
    let r = ask(&ctx, &top(4.0, -7.9, lock));
    assert_is(r, Snap::OnEdge(e), v(-6.0, -8.0, 0.0));
    assert_eq!(r.axis, None);
}

#[test]
fn an_edge_the_line_misses_is_passed_over() {
    // Stops short of the line, runs beside it, passes over it, runs along it, starts at the
    // anchor.
    for (a, b) in [
        (v(20.0, 1.0, 0.0), v(20.0, 15.0, 0.0)),
        (v(2.0, 4.0, 0.0), v(30.0, 4.0, 0.0)),
        (v(20.0, -4.0, 1.0), v(20.0, 15.0, 1.0)),
        (v(3.0, 0.0, 0.0), v(30.0, 0.0, 0.0)),
        (v(0.0, 0.0, 0.0), v(0.0, 18.0, 0.0)),
    ] {
        let (ctx, _) = one(a, b);
        let p = a + (b - a) * 0.3;
        let r = ask(&ctx, &top(p.x, p.y + 0.1, DVec3::X));
        assert_is(r, Snap::Along, v(p.x, 0.0, 0.0));
    }
}

#[test]
fn of_two_edges_in_reach_the_one_the_line_crosses_counts() {
    let (mut ctx, _) = one(v(20.0, 1.0, 0.0), v(20.0, 15.0, 0.0));
    let far = add(&mut ctx, v(20.3, -5.0, 0.0), v(20.3, 25.0, 0.0));
    let r = ask(&ctx, &top(20.0, 5.0, DVec3::X));
    assert_is(r, Snap::OnEdge(far), v(20.3, 0.0, 0.0));
}

#[test]
fn points_still_come_first() {
    let (ctx, _) = one(v(18.0, -4.0, 0.0), v(28.0, 16.0, 0.0));
    let r = ask(&ctx, &top(23.0, 6.1, DVec3::X));
    assert!(matches!(r.snap, Snap::Midpoint(_)), "{r:?}");
    assert_close(r.point, v(23.0, 0.0, 0.0));
    let r = ask(&ctx, &top(28.1, 16.0, DVec3::X));
    assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");
    assert_close(r.point, v(28.0, 0.0, 0.0));
}

// -- faces -------------------------------------------------------------------------

#[test]
fn a_face_anywhere_on_it_gives_the_point_where_the_line_enters() {
    let (ctx, f) = panel(&wall());
    for (y, z) in [(3.0, 4.0), (-3.0, -2.0), (5.0, 6.0), (0.1, 0.1)] {
        let r = ask(&ctx, &iso(v(5.0, y, z), DVec3::X));
        assert_is(r, Snap::OnFace(f), v(5.0, 0.0, 0.0));
        assert_eq!(r.axis, Some(0));
    }
    // And behind the anchor.
    let back = wall().map(|p| p - v(11.0, 0.0, 0.0));
    let (ctx, f) = panel(&back);
    let r = ask(&ctx, &iso(v(-6.0, 3.0, 4.0), DVec3::X));
    assert_is(r, Snap::OnFace(f), v(-6.0, 0.0, 0.0));
}

#[test]
fn along_the_line_a_face_has_the_normal_radius() {
    let (ctx, f) = panel(&slope());
    for x in [12.6, 13.0, 13.4] {
        let r = ask(&ctx, &top(x, 0.2, DVec3::X));
        assert_is(r, Snap::OnFace(f), v(13.0, 0.0, 0.0));
    }
    // Past it the line is above the slope and the cursor follows it.
    let r = ask(&ctx, &top(16.0, 0.2, DVec3::X));
    assert_is(r, Snap::Along, v(16.0, 0.0, 0.0));
    // Before it the slope covers the line: what shows there is the face.
    let r = ask(&ctx, &top(11.0, 0.2, DVec3::X));
    assert_is(r, Snap::OnFace(f), v(13.0, 0.0, 0.0));
}

#[test]
fn a_face_the_line_misses_is_passed_over() {
    // Beside the line, in one plane with it, and across it further up.
    let beside = [
        v(2.0, 3.0, -2.0),
        v(20.0, 3.0, -2.0),
        v(20.0, 9.0, -2.0),
        v(2.0, 9.0, -2.0),
    ];
    let level = beside.map(|p| v(p.x, p.y - 5.0, 0.0));
    let above = slope().map(|p| p + v(0.0, 5.0, 0.0));
    for points in [beside, level, above] {
        let (ctx, _) = panel(&points);
        let r = ask(&ctx, &top(14.0, 3.7, DVec3::X));
        assert_is(r, Snap::Along, v(14.0, 0.0, 0.0));
    }
}

#[test]
fn a_hole_is_no_face() {
    let (mut ctx, _) = panel(&slope());
    // The line enters at (13, 0, 0), in the middle of the hole.
    let hole = [(12.0, -1.0), (14.0, -1.0), (14.0, 1.0), (12.0, 1.0)];
    polygon(&mut ctx, &hole.map(|(x, y)| v(x, y, 13.0 - x)));
    let inner: Vec<_> = ctx.faces().filter(|(_, f)| f.inner.is_empty()).collect();
    assert_eq!(inner.len(), 1, "the hole's own face");
    let id = inner[0].0;
    ctx.delete_face(id, &mut Edit::new()).unwrap();
    let r = ask(&ctx, &top(16.0, 4.0, DVec3::X));
    assert_is(r, Snap::Along, v(16.0, 0.0, 0.0));
}

#[test]
fn a_line_that_starts_on_a_face_never_ends_on_it() {
    // The face is a hair off the lock direction and off the anchor, as real parts are: within
    // the tolerance the line runs in it.
    let tilt = |x: f64, y: f64| v(x, y, 4e-6 - x * 1e-6);
    let points = [
        tilt(-3.0, -5.0),
        tilt(30.0, -5.0),
        tilt(30.0, 9.0),
        tilt(-3.0, 9.0),
    ];
    let (ctx, _) = panel(&points);
    for (x, y) in [(4.0, 0.1), (4.0, 6.0), (17.0, 3.0)] {
        let r = ask(&ctx, &top(x, y, DVec3::X));
        assert_is(r, Snap::Along, v(x, 0.0, 0.0));
    }
}

#[test]
fn only_the_face_in_front_is_pointed_at() {
    let (mut ctx, _) = panel(&slope());
    // A lid above the slope, level with the lock: it doesn't meet the line and covers the slope.
    let lid = slope().map(|p| v(p.x, p.y, 9.0));
    polygon(&mut ctx, &lid);
    let r = ask(&ctx, &top(16.0, 4.0, DVec3::X));
    assert_is(r, Snap::Along, v(16.0, 0.0, 0.0));
}

#[test]
fn an_edge_comes_before_the_face_it_bounds() {
    // The near edge of a wall that starts at the line's height.
    let points = wall().map(|p| v(p.x, p.y, p.z.max(0.0)));
    let (ctx, f) = panel(&points);
    let e = {
        let at = |p| ctx.find_vertex(p, 1e-9).unwrap();
        ctx.edge_between(at(points[0]), at(points[1])).unwrap()
    };
    let r = ask(&ctx, &iso(v(5.0, 3.0, 0.1), DVec3::X));
    assert_is(r, Snap::OnEdge(e), v(5.0, 0.0, 0.0));
    let r = ask(&ctx, &iso(v(5.0, 3.0, 3.0), DVec3::X));
    assert_is(r, Snap::OnFace(f), v(5.0, 0.0, 0.0));
}

#[test]
fn a_line_toward_the_viewer_meets_what_is_pointed_at() {
    // From above with blue locked, the cursor says no height of its own.
    let (ctx, f) = panel(&slope().map(|p| p + v(-14.0, 0.0, 5.0)));
    for (x, y) in [(0.0, 0.0), (0.2, 0.1), (3.0, 4.5)] {
        let r = ask(&ctx, &top(x, y, DVec3::Z));
        // z = 13 - (x + 14) + 5 over the anchor.
        assert_is(r, Snap::OnFace(f), v(0.0, 0.0, 4.0));
        assert_eq!(r.axis, Some(2));
    }
    let r = ask(&ctx, &top(20.0, 0.0, DVec3::Z));
    assert_is(r, Snap::Along, DVec3::ZERO);
}

// -- components --------------------------------------------------------------------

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

/// The slope two components deep, turned and stretched on the way, where `slope` has it in the
/// root. Returns the outer instance.
fn nested() -> (Model, InstanceId) {
    let mut m = Model::new();
    let inner = define(&mut m);
    let outer = define(&mut m);
    let quarter = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
    let turned = DMat4::from_rotation_translation(quarter, v(3.0, 0.0, 0.0));
    let stretched =
        DMat4::from_translation(v(17.0, -2.0, 0.0)) * DMat4::from_scale(v(1.0, 2.0, 1.0));
    let back = (stretched * turned).inverse();
    m.edit_geometry(
        BodyId::Definition(inner),
        &mut ModelEdit::new(),
        |ctx, _| polygon(ctx, &slope().map(|p| back.transform_point3(p))),
    )
    .unwrap();
    place(&mut m, BodyId::Definition(outer), inner, turned);
    let i = place(&mut m, BodyId::Root, outer, stretched);
    (m, i)
}

#[test]
fn faces_and_edges_deep_in_a_component_are_met() {
    let (mut m, i) = nested();
    let r = infer_model(&m, &top(17.0, 5.0, DVec3::X)).unwrap();
    assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");
    assert_close(r.point, v(13.0, 0.0, 0.0));
    // Its high edge, from an anchor at that height.
    let raised = Probe {
        anchor: Some(v(0.0, 0.0, 3.0)),
        ..top(10.2, 5.0, DVec3::X)
    };
    let r = infer_model(&m, &raised).unwrap();
    assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
    assert_close(r.point, v(10.0, 0.0, 3.0));

    // Not when its tag is hidden.
    let mut log = ModelEdit::new();
    let tag = m.add_tag("Hidden", &mut log).unwrap();
    m.assign_tag(i, Some(tag), &mut log).unwrap();
    m.set_tag_visible(tag, false, &mut log).unwrap();
    let r = infer_model(&m, &top(17.0, 5.0, DVec3::X)).unwrap();
    assert_is(r, Snap::Along, v(17.0, 0.0, 0.0));
}

#[test]
fn an_open_component_meets_what_is_around_it() {
    let (mut m, _) = nested();
    let def = define(&mut m);
    let at = DMat4::from_translation(v(5.0, 0.0, 0.0));
    let open = place(&mut m, BodyId::Root, def, at);
    let path = EditPath::root().open(&m, open).unwrap();
    // The probe is in the open body, 5 m along red.
    let probe = top(12.0, 5.0, DVec3::X);
    let r = infer_in(&m, &path, true, &probe).unwrap();
    assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");
    assert_close(r.point, v(8.0, 0.0, 0.0));
    let r = infer_in(&m, &path, false, &probe).unwrap();
    assert_is(r, Snap::Along, v(12.0, 0.0, 0.0));
}

// -- properties --------------------------------------------------------------------

fn point() -> impl Strategy<Value = DVec3> {
    (-10.0f64..10.0, -10.0f64..10.0, -10.0f64..10.0).prop_map(DVec3::from)
}

fn direction() -> impl Strategy<Value = DVec3> {
    let any = point().prop_filter("a direction", |d| d.length() > 0.5);
    prop_oneof![Just(DVec3::X), Just(DVec3::NEG_Y), Just(DVec3::Z), any]
}

/// How far `p` is from the line through `anchor` along `lock`.
fn off_line(p: DVec3, anchor: DVec3, lock: DVec3) -> f64 {
    (p - anchor).cross(lock.normalize()).length()
}

fn ends(ctx: &Context, e: EdgeId) -> [DVec3; 2] {
    let edge = ctx.edge(e).expect("the edge");
    edge.ends.map(|e| ctx.vertex(e).unwrap().position)
}

fn off_segment(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let u = b - a;
    let s = ((p - a).dot(u) / u.dot(u)).clamp(0.0, 1.0);
    p.distance(a + u * s)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Wherever along a crossed edge the cursor is, the line ends at the crossing. An edge moved
    /// off the line says nothing.
    #[test]
    fn a_crossed_edge_gives_its_crossing_from_anywhere(
        anchor in point(),
        lock in direction(),
        along in prop_oneof![-15.0f64..-1.0, 1.0f64..15.0],
        run in point(),
        hover in prop_oneof![0.05f64..0.45, 0.55f64..0.95],
        miss in prop_oneof![Just(0.0), 2e-5f64..1.0],
    ) {
        let a = lock.normalize();
        prop_assume!(run.length() > 1.0);
        let run = run.normalize();
        prop_assume!(a.cross(run).length() > 0.1);
        prop_assume!(iso_dir().cross(run).length() > 0.2);
        let crossing = anchor + a * along;
        let side = a.cross(run).normalize() * miss;
        let from = crossing - run * 60.0 + side;
        let to = from + run * 200.0;
        let (ctx, e) = one(from, to);
        let probe = Probe { anchor: Some(anchor), ..iso(from + (to - from) * hover, lock) };
        let got = ask(&ctx, &probe);
        prop_assert!(off_line(got.point, anchor, lock) < 1e-9);
        if miss == 0.0 {
            prop_assert_eq!(got.snap, Snap::OnEdge(e));
            prop_assert!(got.point.distance(crossing) < 1e-6, "{:?}", got.point);
        } else {
            prop_assert_eq!(got.snap, Snap::Along);
        }
    }

    /// The same for a face: a big triangle around a point of the line, or beside it.
    #[test]
    fn a_face_gives_the_point_where_the_line_passes_through(
        anchor in point(),
        lock in direction(),
        along in prop_oneof![-15.0f64..-1.0, 1.0f64..15.0],
        normal in point(),
        hover in (0.15f64..0.7, 0.15f64..0.7).prop_filter("inside", |(s, t)| s + t < 0.85),
        beside in any::<bool>(),
    ) {
        let a = lock.normalize();
        prop_assume!(normal.length() > 1.0);
        let n = normal.normalize();
        prop_assume!(a.dot(n).abs() > 0.1 && iso_dir().dot(n).abs() > 0.2);
        let through = anchor + a * along;
        let (u, w) = n.any_orthonormal_pair();
        let shift = if beside { u * 200.0 } else { DVec3::ZERO };
        let c = [u * 90.0, w * 80.0 - u * 45.0, -w * 80.0 - u * 45.0].map(|p| through + shift + p);
        let (ctx, f) = panel(&c);
        let at = c[0] + (c[1] - c[0]) * hover.0 + (c[2] - c[0]) * hover.1;
        let probe = Probe { anchor: Some(anchor), ..iso(at, lock) };
        let got = ask(&ctx, &probe);
        prop_assert!(off_line(got.point, anchor, lock) < 1e-9);
        match got.snap {
            Snap::OnFace(id) => {
                prop_assert!(!beside);
                prop_assert_eq!(id, f);
                prop_assert!(got.point.distance(through) < 1e-6, "{:?}", got.point);
            }
            // The cursor is at the line, and the line is in front of the face there.
            Snap::Along if !beside => {
                let screen = iso_project(got.point).unwrap().distance(probe.cursor);
                prop_assert!(screen <= 5.0 + 1e-6, "{} px off the line", screen);
                prop_assert!((got.point - at).dot(iso_dir()) < 1.0);
            }
            Snap::Along | Snap::Midpoint(_) => {}
            other => prop_assert!(false, "{:?}", other),
        }
    }

    /// Among any edges and faces: always on the lock line, and "on edge" and "on face" are said
    /// only of a point that is on that edge or face.
    #[test]
    fn the_hint_is_true(
        boxes in prop::collection::vec((point(), 1.0f64..8.0, direction()), 1..5),
        anchor in point(),
        lock in direction(),
        aim in point(),
    ) {
        let mut ctx = Context::new();
        for (at, size, n) in boxes {
            let (u, w) = n.normalize().any_orthonormal_pair();
            let p = [DVec3::ZERO, u, u + w, w].map(|q| at + q * size);
            for i in 0..4 {
                ctx.add_edge(p[i], p[(i + 1) % 4], &mut Edit::new()).unwrap();
            }
        }
        let probe = Probe { anchor: Some(anchor), ..iso(aim, lock) };
        let got = ask(&ctx, &probe);
        prop_assert!(off_line(got.point, anchor, lock) < 1e-9);
        match got.snap {
            Snap::OnEdge(e) => {
                let [a, b] = ends(&ctx, e);
                prop_assert!(off_segment(got.point, a, b) < LINEAR_TOL * 1.01);
            }
            Snap::OnFace(f) => {
                let plane = ctx.face_plane(f).expect("a plane");
                prop_assert!(plane.signed_distance(got.point).abs() < 1e-7);
                let from = got.point + plane.normal;
                let mut alone = Context::new();
                let outer = ctx.loop_points(&ctx.face(f).unwrap().outer);
                polygon(&mut alone, &outer);
                let hit = ray_face(&alone, from, -plane.normal);
                let near_side = (0..outer.len()).any(|i| {
                    off_segment(got.point, outer[i], outer[(i + 1) % outer.len()]) < 1e-6
                });
                prop_assert!(near_side || hit.is_some(), "{:?} is beside the face", got.point);
            }
            Snap::OnAxis(_) | Snap::Ground => prop_assert!(false, "{:?}", got.snap),
            _ => {}
        }
    }
}
