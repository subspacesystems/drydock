// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Where an axis from the anchor crosses an edge is a snap of its own
//! (`docs/specs/m22-snap-axis-edge.md`).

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

/// Top view with the cursor over (x, y) and the anchor at the origin. Radius 5 px (0.5 m).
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

/// One loose edge.
fn one(a: DVec3, b: DVec3) -> (Context, EdgeId) {
    let mut ctx = Context::new();
    let id = add(&mut ctx, a, b);
    (ctx, id)
}

fn add(ctx: &mut Context, a: DVec3, b: DVec3) -> EdgeId {
    ctx.add_edge(a, b, &mut Edit::new()).unwrap();
    let at = |p| ctx.find_vertex(p, 1e-9).expect("vertex");
    ctx.edge_between(at(a), at(b)).expect("edge")
}

fn square(ctx: &mut Context, x0: f64, y0: f64, z: f64, size: f64) {
    let p = [
        v(x0, y0, z),
        v(x0 + size, y0, z),
        v(x0 + size, y0 + size, z),
        v(x0, y0 + size, z),
    ];
    for i in 0..4 {
        add(ctx, p[i], p[(i + 1) % 4]);
    }
}

fn ask(ctx: &Context, probe: &Probe) -> Inference {
    infer(ctx, probe).expect("an inference")
}

/// `got` is the crossing of axis `axis` with `edge` at `point`.
fn assert_crossing(got: Inference, edge: EdgeId, axis: usize, point: DVec3) {
    assert_eq!(got.snap, Snap::OnEdge(edge), "{got:?}");
    assert_eq!(got.axis, Some(axis), "{got:?}");
    assert_close(got.point, point);
}

// -- loose edges -------------------------------------------------------------------

#[test]
fn a_crossing_snaps_from_anywhere_in_the_radius() {
    let (ctx, e) = one(v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0));
    for (x, y) in [(20.0, 0.0), (20.2, 0.1), (19.7, -0.3), (20.0, 0.49)] {
        assert_crossing(ask(&ctx, &top(x, y)), e, 0, v(20.0, 0.0, 0.0));
    }
    // Further along the edge it is a plain snap on the edge.
    let r = ask(&ctx, &top(20.1, 0.6));
    assert_eq!((r.snap, r.axis), (Snap::OnEdge(e), None));
    assert_close(r.point, v(20.0, 0.6, 0.0));
    // And further along the axis, one on the axis.
    let r = ask(&ctx, &top(20.6, 0.1));
    assert_eq!((r.snap, r.axis), (Snap::OnAxis(0), Some(0)));
}

#[test]
fn the_axis_runs_both_ways() {
    let (ctx, e) = one(v(-7.0, -20.0, 0.0), v(3.0, -10.0, 0.0));
    // y = x - 13 crosses the green axis behind the anchor.
    assert_crossing(ask(&ctx, &top(0.2, -12.9)), e, 1, v(0.0, -13.0, 0.0));
}

#[test]
fn the_blue_axis_crosses_an_edge_overhead() {
    let (ctx, e) = one(v(-3.0, 3.0, 3.0), v(6.0, -6.0, 3.0));
    let p = v(0.0, 0.0, 3.0);
    assert_crossing(ask(&ctx, &iso(p, DVec2::new(3.0, 2.0))), e, 2, p);
}

#[test]
fn a_perspective_view_finds_the_crossing() {
    fn project(q: DVec3) -> Option<DVec2> {
        let w = 10.0 - q.z;
        (w > 1e-9).then(|| DVec2::new(q.x, q.y) * (100.0 / w))
    }
    let (ctx, e) = one(v(3.0, -1.0, 2.0), v(3.0, 4.0, 2.0));
    let cursor = DVec2::new(37.5 + 2.0, 1.5);
    let probe = Probe {
        cursor,
        origin: v(0.0, 0.0, 10.0),
        dir: v(cursor.x / 100.0, cursor.y / 100.0, -1.0),
        parallel: false,
        project: &project,
        anchor: Some(v(-1.0, 0.0, 2.0)),
        ..top(0.0, 0.0)
    };
    assert_crossing(ask(&ctx, &probe), e, 0, v(3.0, 0.0, 2.0));
}

#[test]
fn turned_axes_cross_edges_too() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let (ctx, e) = one(v(10.0, 0.0, 0.0), v(10.0, 14.0, 0.0));
    let probe = Probe {
        axes: [v(s, s, 0.0), v(-s, s, 0.0), DVec3::Z],
        ..top(10.1, 10.3)
    };
    assert_crossing(ask(&ctx, &probe), e, 0, v(10.0, 10.0, 0.0));
}

#[test]
fn the_nearest_crossing_wins() {
    let mut ctx = Context::new();
    let near = add(&mut ctx, v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0));
    let far = add(&mut ctx, v(20.4, -2.0, 0.0), v(20.4, 8.0, 0.0));
    let r = ask(&ctx, &top(20.1, 0.2));
    assert_crossing(r, near, 0, v(20.0, 0.0, 0.0));
    // The cursor is right on `far`'s side now, and still nearer to `far`'s crossing.
    let r = ask(&ctx, &top(20.3, 0.2));
    assert_crossing(r, far, 0, v(20.4, 0.0, 0.0));
}

// -- what counts as crossing -------------------------------------------------------

#[test]
fn an_edge_over_the_axis_does_not_cross_it() {
    for (gap, crosses) in [(1e-6, true), (-5e-6, true), (1e-4, false), (1.0, false)] {
        let (ctx, e) = one(v(20.0, -2.0, gap), v(20.0, 8.0, gap));
        let r = ask(&ctx, &top(20.1, 0.1));
        if crosses {
            // The point is the one of the axis.
            assert_crossing(r, e, 0, v(20.0, 0.0, 0.0));
        } else {
            assert_eq!(r.snap, Snap::OnEdge(e), "gap {gap}");
            assert_close(r.point, v(20.0, 0.1, gap));
        }
    }
}

#[test]
fn an_edge_that_stops_short_does_not_cross() {
    let (ctx, _) = one(v(20.0, 0.2, 0.0), v(20.0, 8.0, 0.0));
    let r = ask(&ctx, &top(20.0, -0.35));
    assert_eq!(r.snap, Snap::OnAxis(0));
}

#[test]
fn an_edge_along_the_axis_has_no_crossing() {
    // The second one tilts across the axis, but never leaves its tolerance.
    for (from, to) in [(0.0, 0.0), (-2e-6, 8e-6)] {
        let (ctx, e) = one(v(5.0, from, 0.0), v(15.0, to, 0.0));
        let r = ask(&ctx, &top(7.3, 0.2));
        assert_eq!(r.snap, Snap::OnEdge(e));
        assert!((r.point.x - 7.3).abs() < 1e-5, "{r:?}");
    }
}

#[test]
fn an_anchor_on_an_edge_is_no_crossing() {
    let (ctx, e) = one(v(15.0, -5.0, 0.0), v(27.0, 7.0, 0.0));
    let probe = Probe {
        anchor: Some(v(20.0, 0.0, 0.0)),
        ..top(20.2, 0.2)
    };
    let r = ask(&ctx, &probe);
    assert_eq!((r.snap, r.axis), (Snap::OnEdge(e), None));
    assert_close(r.point, v(20.2, 0.2, 0.0));
}

#[test]
fn an_axis_that_points_at_the_viewer_is_skipped() {
    // Blue crosses this edge at (0, 0, 3), which the top view shows right at the anchor.
    let (ctx, e) = one(v(-3.0, -1.0, 3.0), v(6.0, 2.0, 3.0));
    let r = ask(&ctx, &top(0.3, 0.1));
    assert_eq!((r.snap, r.axis), (Snap::OnEdge(e), None));
    assert_close(r.point, v(0.3, 0.1, 3.0));
}

// -- next to other snaps -----------------------------------------------------------

#[test]
fn points_still_win() {
    let (ctx, _) = one(v(20.0, -0.3, 0.0), v(20.0, 8.0, 0.0));
    let r = ask(&ctx, &top(20.0, 0.0));
    assert!(matches!(r.snap, Snap::Endpoint(_)), "{r:?}");
    assert_close(r.point, v(20.0, -0.3, 0.0));

    let (ctx, e) = one(v(20.0, -4.0, 0.0), v(20.0, 4.4, 0.0));
    let r = ask(&ctx, &top(20.0, 0.0));
    assert_eq!(r.snap, Snap::Midpoint(e));
    assert_close(r.point, v(20.0, 0.2, 0.0));

    let (ctx, _) = one(v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0));
    let centers = [v(20.3, 0.3, 0.0)];
    let probe = Probe {
        centers: &centers,
        ..top(20.0, 0.0)
    };
    assert_eq!(ask(&ctx, &probe).snap, Snap::Center(0));
}

#[test]
fn only_with_an_anchor_and_under_a_lock_only_on_its_line() {
    let (ctx, e) = one(v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0));
    let no_anchor = Probe {
        anchor: None,
        ..top(20.1, 0.1)
    };
    let r = ask(&ctx, &no_anchor);
    assert_eq!((r.snap, r.axis), (Snap::OnEdge(e), None));
    assert_close(r.point, v(20.0, 0.1, 0.0));

    let locked = Probe {
        lock: Some(DVec3::Y),
        ..top(20.1, 0.1)
    };
    let r = ask(&ctx, &locked);
    assert_eq!(r.snap, Snap::Along);
    assert_close(r.point, v(0.0, 0.1, 0.0));
    // A zero lock is no lock.
    let unlocked = Probe {
        lock: Some(DVec3::ZERO),
        ..top(20.1, 0.1)
    };
    assert_crossing(ask(&ctx, &unlocked), e, 0, v(20.0, 0.0, 0.0));
}

#[test]
fn picking_is_about_the_edge_under_the_cursor() {
    let mut ctx = Context::new();
    add(&mut ctx, v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0));
    // Starts beside the axis, so only the other edge has a crossing.
    let under = add(&mut ctx, v(20.2, 0.3, 0.0), v(29.0, 0.3, 0.0));
    let probe = top(20.3, 0.3);
    assert_eq!(pick(&ctx, &probe), Some(Entity::Edge(under)));
}

#[test]
fn a_hidden_crossing_is_skipped() {
    let (mut ctx, _) = one(v(20.0, -2.0, 0.0), v(20.0, 8.0, 0.0));
    square(&mut ctx, 15.0, -9.0, 2.0, 10.0);
    // A roof covers the axis and the edge below y = 1.
    let r = ask(&ctx, &top(20.1, 0.1));
    assert!(matches!(r.snap, Snap::OnFace(_)), "{r:?}");

    // The edge's own face never hides it: the near side of a roof over the anchor.
    let mut ctx = Context::new();
    square(&mut ctx, 20.0, -2.0, 0.0, 10.0);
    let r = ask(&ctx, &top(20.1, 0.1));
    assert_eq!(r.axis, Some(0));
    assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
    assert_close(r.point, v(20.0, 0.0, 0.0));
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

fn draw(m: &mut Model, body: BodyId, a: DVec3, b: DVec3) -> EdgeId {
    m.edit_geometry(body, &mut ModelEdit::new(), |ctx, log| {
        ctx.add_edge(a, b, log).unwrap();
    })
    .unwrap();
    let ctx = m.body(body).unwrap().geometry();
    let at = |p| ctx.find_vertex(p, 1e-9).expect("vertex");
    ctx.edge_between(at(a), at(b)).expect("edge")
}

/// An edge two components deep, turned and stretched on the way: in the root it runs from
/// (20, -2, 0) to (20, 8, 0). Returns the outer instance and the edge.
fn nested() -> (Model, InstanceId, EdgeId) {
    let mut m = Model::new();
    let inner = define(&mut m);
    let outer = define(&mut m);
    let e = draw(
        &mut m,
        BodyId::Definition(inner),
        v(0.0, 0.0, 0.0),
        v(5.0, 0.0, 0.0),
    );
    let quarter = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
    let turned = DMat4::from_rotation_translation(quarter, v(3.0, 0.0, 0.0));
    place(&mut m, BodyId::Definition(outer), inner, turned);
    let stretched =
        DMat4::from_translation(v(17.0, -2.0, 0.0)) * DMat4::from_scale(v(1.0, 2.0, 1.0));
    let i = place(&mut m, BodyId::Root, outer, stretched);
    (m, i, e)
}

#[test]
fn an_edge_deep_in_a_component_is_crossed() {
    let (mut m, i, e) = nested();
    let r = infer_model(&m, &top(20.2, 0.1)).unwrap();
    assert_crossing(r, e, 0, v(20.0, 0.0, 0.0));

    // Not when its tag is hidden.
    let mut log = ModelEdit::new();
    let tag = m.add_tag("Hidden", &mut log).unwrap();
    m.assign_tag(i, Some(tag), &mut log).unwrap();
    m.set_tag_visible(tag, false, &mut log).unwrap();
    let r = infer_model(&m, &top(20.2, 0.1)).unwrap();
    assert_eq!(r.snap, Snap::OnAxis(0));
}

#[test]
fn an_open_component_crosses_the_edges_around_it() {
    let (mut m, _, _) = nested();
    let def = define(&mut m);
    draw(
        &mut m,
        BodyId::Definition(def),
        v(0.0, 3.0, 0.0),
        v(1.0, 3.0, 0.0),
    );
    let lid = place(
        &mut m,
        BodyId::Root,
        def,
        DMat4::from_translation(v(5.0, 0.0, 0.0)),
    );
    let path = EditPath::root().open(&m, lid).unwrap();
    // The probe is in the open body, 5 m along red: the nested edge is at x = 15 there.
    let r = infer_in(&m, &path, true, &top(15.2, 0.1)).unwrap();
    assert_eq!(r.axis, Some(0));
    assert!(matches!(r.snap, Snap::OnEdge(_)), "{r:?}");
    assert_close(r.point, v(15.0, 0.0, 0.0));
    let r = infer_in(&m, &path, false, &top(15.2, 0.1)).unwrap();
    assert_eq!(r.snap, Snap::OnAxis(0));
}

// -- properties --------------------------------------------------------------------

fn coord() -> impl Strategy<Value = f64> {
    -10.0f64..10.0
}

fn point() -> impl Strategy<Value = DVec3> {
    (coord(), coord(), coord()).prop_map(DVec3::from)
}

/// Turned axes, or the world's.
fn axes() -> impl Strategy<Value = [DVec3; 3]> {
    let turned = (point(), 0.0f64..6.0)
        .prop_filter("an axis to turn about", |(a, _)| a.length() > 0.1)
        .prop_map(|(a, by)| {
            let q = DQuat::from_axis_angle(a.normalize(), by);
            AXES.map(|x| q * x)
        });
    prop_oneof![Just(AXES), turned]
}

/// How far `p` is from the segment.
fn off_segment(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let u = b - a;
    let s = ((p - a).dot(u) / u.dot(u)).clamp(0.0, 1.0);
    p.distance(a + u * s)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// An edge through a point of an axis snaps there, on both lines, whatever the cursor does
    /// inside the radius. Moved off the axis it has no crossing.
    #[test]
    fn a_crossing_is_found_and_a_near_miss_is_not(
        anchor in point(),
        axes in axes(),
        i in 0usize..3,
        along in prop_oneof![-15.0f64..-1.0, 1.0f64..15.0],
        run in point(),
        split in prop_oneof![0.2f64..0.4, 0.6f64..0.8],
        off in (-3.4f64..3.4, -3.4f64..3.4).prop_map(DVec2::from),
        miss in prop_oneof![Just(0.0), 2e-5f64..1.0, -1.0f64..-2e-5],
    ) {
        let axis = axes[i];
        prop_assume!(run.length() > 1.0);
        prop_assume!(axis.cross(run.normalize()).length() > 0.1);
        // Seen side-on enough, and long enough on screen to be clear of the three points.
        prop_assume!(iso_dir().cross(axis).length() > 0.1);
        let run = run.normalize() * 200.0;
        prop_assume!(iso_dir().cross(run.normalize()).length() > 0.2);
        let crossing = anchor + axis * along;
        let side = axis.cross(run).normalize() * miss;
        let (a, b) = (crossing - run * split + side, crossing + run * (1.0 - split) + side);
        let (ctx, e) = one(a, b);
        let probe = Probe { anchor: Some(anchor), axes, ..iso(crossing, off) };
        let got = ask(&ctx, &probe);
        // Another axis may cross the edge only where it passes the anchor: not with this miss.
        if miss == 0.0 {
            prop_assert_eq!(got.snap, Snap::OnEdge(e));
            prop_assert_eq!(got.axis, Some(i));
            prop_assert!(got.point.distance(crossing) < 1e-7, "{:?} != {:?}", got.point, crossing);
            let t = got.point - anchor;
            prop_assert!((t - axis * t.dot(axis)).length() < 1e-9);
            prop_assert!(off_segment(got.point, a, b) < LINEAR_TOL);
        } else if let Snap::OnEdge(_) = got.snap {
            // A plain point of the edge, at the place nearest to the cursor.
            prop_assert!(off_segment(got.point, a, b) < 1e-9);
            let screen = iso_project(got.point).unwrap().distance(probe.cursor);
            let cross = iso_project(crossing + side).unwrap().distance(probe.cursor);
            prop_assert!(screen <= cross + 1e-6);
        }
    }

    /// Among any edges: a result on an edge with an axis is on both, and nothing in the radius
    /// that is a crossing loses to a plain snap.
    #[test]
    fn a_crossing_in_reach_never_loses_to_an_edge_or_an_axis(
        ends in prop::collection::vec((0u8..7, 0u8..7, 0u8..7, 0u8..7), 1..8),
        cursor in (0.0f64..6.0, 0.0f64..6.0),
        anchor in (0u8..7, 0u8..7),
    ) {
        // Flat edges on a grid of meters, seen from above; the anchor is off the grid lines'
        // corners by a third, so most axes cross edges between their ends.
        let mut ctx = Context::new();
        for (x, y, u, w) in ends {
            let at = |x: u8, y: u8| v(f64::from(x), f64::from(y), 0.0);
            if (x, y) != (u, w) {
                ctx.add_edge(at(x, y), at(u, w), &mut Edit::new()).unwrap();
            }
        }
        let anchor = v(f64::from(anchor.0) + 1.0 / 3.0, f64::from(anchor.1) + 1.0 / 3.0, 0.0);
        let probe = Probe { anchor: Some(anchor), ..top(cursor.0, cursor.1) };
        let got = ask(&ctx, &probe);

        // Every crossing in the plane, worked out from the edges' equations.
        let mut nearest = f64::INFINITY;
        for (_, edge) in ctx.edges() {
            let [a, b] = edge.ends.map(|e| ctx.vertex(e).unwrap().position);
            for i in 0..2 {
                let (from, to) = (a[1 - i] - anchor[1 - i], b[1 - i] - anchor[1 - i]);
                if from * to < 0.0 {
                    let p = a + (b - a) * (from / (from - to));
                    if p.distance(anchor) > 1e-4 {
                        let screen = top_project(p).unwrap().distance(probe.cursor);
                        nearest = nearest.min(screen);
                    }
                }
            }
        }
        match got.snap {
            Snap::Endpoint(_) | Snap::Midpoint(_) => {}
            Snap::OnEdge(e) if nearest < 5.0 - 1e-6 => {
                let i = got.axis.expect("the crossing in reach");
                let t = got.point - anchor;
                prop_assert!((t - AXES[i] * t.dot(AXES[i])).length() < 1e-9);
                let [a, b] = ctx.edge(e).unwrap().ends.map(|e| ctx.vertex(e).unwrap().position);
                prop_assert!(off_segment(got.point, a, b) < LINEAR_TOL);
                let screen = top_project(got.point).unwrap().distance(probe.cursor);
                prop_assert!((screen - nearest).abs() < 1e-6, "{screen} != {nearest}");
            }
            _ => prop_assert!(nearest > 5.0 - 1e-6, "{got:?} beat a crossing at {nearest} px"),
        }
    }
}
