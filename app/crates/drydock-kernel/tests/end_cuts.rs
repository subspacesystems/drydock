// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Board end cuts (`docs/specs/m14-end-cuts.md`): a miter and a bevel angle per end, their
//! limits, the cut geometry and its long-point length, sharing, new values, and the cut list.

use drydock_kernel::board::*;
use drydock_kernel::cutlist::{Scope, cut_list, parts};
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec3};

const T: f64 = 0.0381;
const W: f64 = 0.0889;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A model with a 2x4 board item and a plywood sheet item.
fn setup() -> (Model, StockId, StockId) {
    let mut m = Model::new();
    let mut e = ModelEdit::new();
    let b = m
        .add_stock_item(StockItem::board("2x4 SPF", T, W), &mut e)
        .unwrap();
    let s = m
        .add_stock_item(StockItem::sheet("Birch ply", 0.018, 2.4384, 1.2192), &mut e)
        .unwrap();
    (m, b, s)
}

/// A board of `stock` and `length` with (miter, bevel) at end 0 and end 1.
fn cut(stock: StockId, length: f64, end0: (f64, f64), end1: (f64, f64)) -> PartParams {
    let mut p = BoardParams::new(stock, length);
    p.ends = [EndCut::new(end0.0, end0.1), EndCut::new(end1.0, end1.1)];
    p.into()
}

fn add_root(m: &mut Model, p: &PartParams) -> InstanceId {
    m.add_board(BodyId::Root, p, DMat4::IDENTITY, &mut ModelEdit::new())
        .unwrap()
}

fn def_of(m: &Model, i: InstanceId) -> DefinitionId {
    m.root().instance(i).unwrap().definition
}

fn tan(degrees: f64) -> f64 {
    degrees.to_radians().tan()
}

/// The spec's inset rule, written out on its own.
fn inset(miter: f64, bevel: f64, y: f64, z: f64, w: f64, t: f64) -> f64 {
    let (m, b) = (tan(miter), tan(bevel));
    m * y + b * z - (m * w).min(0.0) - (b * t).min(0.0)
}

/// The eight corners the spec gives for a board of `l` x `w` x `t`, in vertex order.
fn corners(l: f64, w: f64, t: f64, end0: (f64, f64), end1: (f64, f64)) -> Vec<DVec3> {
    let mut out = Vec::new();
    for z in [0.0, t] {
        for (end, y) in [(0, 0.0), (1, 0.0), (1, w), (0, w)] {
            let x = if end == 0 {
                inset(end0.0, end0.1, y, z, w, t)
            } else {
                l - inset(end1.0, end1.1, y, z, w, t)
            };
            out.push(v(x, y, z));
        }
    }
    out
}

fn vertices(m: &Model, d: DefinitionId) -> Vec<DVec3> {
    m.body(BodyId::Definition(d))
        .unwrap()
        .geometry()
        .vertices()
        .map(|(_, vertex)| vertex.position)
        .collect()
}

fn normals(m: &Model, d: DefinitionId) -> Vec<DVec3> {
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    g.faces()
        .map(|(id, _)| g.face_plane(id).unwrap().normal)
        .collect()
}

fn near(a: DVec3, b: DVec3, tol: f64) -> bool {
    (a - b).abs().max_element() <= tol
}

/// Volume of a board of `l` x `w` x `t` with these cuts: the box less half of each end's
/// reach across the width and the thickness.
fn analytic_volume(l: f64, w: f64, t: f64, end0: (f64, f64), end1: (f64, f64)) -> f64 {
    let reach = |(m, b): (f64, f64)| (tan(m).abs() * w + tan(b).abs() * t) / 2.0;
    w * t * (l - reach(end0) - reach(end1))
}

/// The definition holds the cut board: corners in order, 8/12/6, clean, the analytic volume.
fn assert_cut_board(m: &Model, d: DefinitionId, l: f64, end0: (f64, f64), end1: (f64, f64)) {
    let body = m.body(BodyId::Definition(d)).unwrap();
    let g = body.geometry();
    assert_eq!(
        (g.vertex_count(), g.edge_count(), g.face_count()),
        (8, 12, 6)
    );
    let got = vertices(m, d);
    let want = corners(l, W, T, end0, end1);
    for (g, w) in got.iter().zip(&want) {
        assert!(near(*g, *w, 1e-12), "corners {got:?}, want {want:?}");
    }
    let report = check_body(m, BodyId::Definition(d)).unwrap();
    assert!(report.is_clean(), "{report:?}");
    let volume = report.volume.unwrap();
    let expected = analytic_volume(l, W, T, end0, end1);
    assert!(
        (volume - expected).abs() <= 1e-12,
        "volume {volume}, want {expected}"
    );
    assert!(m.validate().is_empty(), "{:?}", m.validate());
}

// ---- values ----

#[test]
fn new_boards_have_square_ends() {
    let p = BoardParams::new(StockId(1), 1.0);
    assert_eq!(p.ends, [EndCut::SQUARE; 2]);
    assert_eq!(EndCut::default(), EndCut::SQUARE);
    assert_eq!(EndCut::SQUARE, EndCut::new(0.0, 0.0));
    assert!(EndCut::SQUARE.is_square());
    assert!(!EndCut::new(45.0, 0.0).is_square());
    assert!(!EndCut::new(0.0, -10.0).is_square());
    assert_eq!(MAX_END_ANGLE, 80.0);
    assert_eq!(END_ANGLE_TOL, 1e-6);
}

#[test]
fn angles_up_to_the_limit_are_good() {
    let (m, b, _) = setup();
    for a in [0.0, 1.0, -1.0, 45.0, -45.0, 79.9, 80.0, -80.0] {
        for (end0, end1) in [
            ((a, 0.0), (0.0, 0.0)),
            ((0.0, a), (0.0, 0.0)),
            ((0.0, 0.0), (a, 0.0)),
            ((0.0, 0.0), (0.0, a)),
            ((a, a), (a, a)),
        ] {
            let p = cut(b, 2.0, end0, end1);
            assert_eq!(m.board_size(&p), Ok(v(2.0, W, T)), "{p:?}");
        }
    }
}

#[test]
fn angles_past_the_limit_or_not_finite_are_refused() {
    let (m, b, _) = setup();
    for a in [
        80.0001,
        -80.0001,
        90.0,
        -90.0,
        135.0,
        f64::NAN,
        f64::INFINITY,
    ] {
        for (end0, end1) in [
            ((a, 0.0), (0.0, 0.0)),
            ((0.0, a), (0.0, 0.0)),
            ((0.0, 0.0), (a, 0.0)),
            ((0.0, 0.0), (0.0, a)),
        ] {
            let p = cut(b, 2.0, end0, end1);
            assert_eq!(m.board_size(&p), Err(ModelError::BadBoard), "{p:?}");
        }
    }
}

#[test]
fn the_stock_checks_come_before_the_angles() {
    let (m, b, s) = setup();
    let bad = (f64::NAN, 95.0);
    assert_eq!(
        m.board_size(&cut(StockId(9), 1.0, bad, bad)),
        Err(ModelError::MissingStock(StockId(9)))
    );
    assert_eq!(
        m.board_size(&cut(s, 1.0, (0.0, 0.0), (0.0, 0.0))),
        Err(ModelError::BadBoard)
    );
    let _ = b;
}

#[test]
fn the_size_is_the_long_point_length_whatever_the_cuts() {
    let (m, b, _) = setup();
    for (end0, end1) in [
        ((45.0, 0.0), (45.0, 0.0)),
        ((45.0, 0.0), (-45.0, 0.0)),
        ((0.0, 30.0), (22.5, -15.0)),
    ] {
        assert_eq!(m.board_size(&cut(b, 0.9, end0, end1)), Ok(v(0.9, W, T)));
    }
    let mut p = BoardParams::new(b, 0.9);
    p.rip = Some(0.05);
    p.planed = Some(0.03);
    p.ends = [EndCut::new(30.0, 10.0), EndCut::new(-30.0, 0.0)];
    assert_eq!(m.board_size(&p.into()), Ok(v(0.9, 0.05, 0.03)));
}

#[test]
fn cuts_that_meet_are_refused() {
    let (m, b, _) = setup();
    let ok = |l: f64, end0: (f64, f64), end1: (f64, f64)| m.board_size(&cut(b, l, end0, end1));
    // The same miter at both ends: the back edge is l - 2·W·tan 45.
    let need = 2.0 * W * tan(45.0);
    assert_eq!(
        ok(need + 3.0 * LINEAR_TOL, (45.0, 0.0), (45.0, 0.0)),
        Ok(v(need + 3.0 * LINEAR_TOL, W, T))
    );
    for l in [need + 0.5 * LINEAR_TOL, need, need - 0.01, W] {
        assert_eq!(
            ok(l, (45.0, 0.0), (45.0, 0.0)),
            Err(ModelError::BadBoard),
            "{l}"
        );
        assert_eq!(
            ok(l, (-45.0, 0.0), (-45.0, 0.0)),
            Err(ModelError::BadBoard),
            "{l}"
        );
    }
    // Opposite miters (a parallelogram): every long edge is l - W·tan 45.
    let need = W * tan(45.0);
    assert!(ok(need + 3.0 * LINEAR_TOL, (45.0, 0.0), (-45.0, 0.0)).is_ok());
    assert_eq!(
        ok(need + 0.5 * LINEAR_TOL, (45.0, 0.0), (-45.0, 0.0)),
        Err(ModelError::BadBoard)
    );
    // Bevels at both ends: the top edge is l - 2·T·tan 30.
    let need = 2.0 * T * tan(30.0);
    assert!(ok(need + 3.0 * LINEAR_TOL, (0.0, 30.0), (0.0, 30.0)).is_ok());
    assert_eq!(
        ok(need - 1e-4, (0.0, 30.0), (0.0, 30.0)),
        Err(ModelError::BadBoard)
    );
    // A compound cut at one end only: the shortest edge is l - W·tan 60 - T·tan 20.
    let need = W * tan(60.0) + T * tan(20.0);
    assert!(ok(need + 3.0 * LINEAR_TOL, (60.0, 20.0), (0.0, 0.0)).is_ok());
    assert_eq!(
        ok(need - 1e-4, (60.0, 20.0), (0.0, 0.0)),
        Err(ModelError::BadBoard)
    );
    // A short board with a steep cut.
    assert_eq!(ok(0.5, (0.0, 0.0), (80.0, 0.0)), Err(ModelError::BadBoard));
    assert!(ok(0.51, (0.0, 0.0), (80.0, 0.0)).is_ok());
}

#[test]
fn the_ripped_width_and_planed_thickness_set_how_far_a_cut_reaches() {
    let (m, b, _) = setup();
    // Ripped to 0.04: 45° miters at both ends need just over 0.08, not 2·W.
    let mut p = BoardParams::new(b, 0.081);
    p.rip = Some(0.04);
    p.ends = [EndCut::new(45.0, 0.0), EndCut::new(45.0, 0.0)];
    assert_eq!(m.board_size(&p.clone().into()), Ok(v(0.081, 0.04, T)));
    p.rip = None;
    assert_eq!(m.board_size(&p.into()), Err(ModelError::BadBoard));
    // Planed to 0.02: 45° bevels at both ends need just over 0.04.
    let mut p = BoardParams::new(b, 0.041);
    p.planed = Some(0.02);
    p.ends = [EndCut::new(0.0, 45.0), EndCut::new(0.0, 45.0)];
    assert!(m.board_size(&p.clone().into()).is_ok());
    p.planed = None;
    assert_eq!(m.board_size(&p.into()), Err(ModelError::BadBoard));
}

#[test]
fn end_cuts_match_within_the_angle_tolerance_end_by_end() {
    let (_, b, s) = setup();
    let a = cut(b, 1.0, (45.0, 10.0), (-30.0, 0.0));
    assert!(params_match(&a, &a.clone()));
    assert!(params_match(
        &a,
        &cut(b, 1.0, (45.0 + 0.9e-6, 10.0 - 0.9e-6), (-30.0, 0.9e-6))
    ));
    for other in [
        cut(b, 1.0, (45.0 + 2e-6, 10.0), (-30.0, 0.0)),
        cut(b, 1.0, (45.0, 10.0), (-30.0, 2e-6)),
        // The ends swapped.
        cut(b, 1.0, (-30.0, 0.0), (45.0, 10.0)),
        // A sign flipped.
        cut(b, 1.0, (-45.0, 10.0), (-30.0, 0.0)),
        cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)),
    ] {
        assert!(!params_match(&a, &other), "{other:?}");
    }
    assert!(!params_match(
        &cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)),
        &PanelParams::new(s, 1.0, 0.5).into()
    ));
    let sq = [EndCut::SQUARE; 2];
    assert!(ends_match(&sq, &[EndCut::new(1e-6, -1e-6); 2]));
    assert!(!ends_match(
        &sq,
        &[EndCut::new(0.0, 1.1e-6), EndCut::SQUARE]
    ));
}

#[test]
fn equality_compares_end_cuts() {
    let (_, b, _) = setup();
    assert_ne!(
        cut(b, 1.0, (45.0, 0.0), (0.0, 0.0)),
        cut(b, 1.0, (0.0, 0.0), (0.0, 0.0))
    );
    assert_eq!(
        cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)),
        PartParams::from(BoardParams::new(b, 1.0))
    );
}

// ---- geometry ----

#[test]
fn board_corners_follow_the_inset_rule() {
    let size = v(1.0, W, T);
    let sq = board_corners(size, &[EndCut::SQUARE; 2]);
    let box_corners = [
        v(0.0, 0.0, 0.0),
        v(1.0, 0.0, 0.0),
        v(1.0, W, 0.0),
        v(0.0, W, 0.0),
        v(0.0, 0.0, T),
        v(1.0, 0.0, T),
        v(1.0, W, T),
        v(0.0, W, T),
    ];
    assert_eq!(sq, box_corners);
    for (end0, end1) in [
        ((45.0, 0.0), (45.0, 0.0)),
        ((45.0, 0.0), (-45.0, 0.0)),
        ((0.0, 30.0), (0.0, -30.0)),
        ((22.5, -10.0), (-60.0, 45.0)),
    ] {
        let got = board_corners(
            size,
            &[EndCut::new(end0.0, end0.1), EndCut::new(end1.0, end1.1)],
        );
        let want = corners(1.0, W, T, end0, end1);
        for (g, w) in got.iter().zip(&want) {
            assert!(near(*g, *w, 1e-12), "{end0:?} {end1:?}: {got:?}");
        }
    }
}

#[test]
fn a_positive_miter_shortens_the_back_and_a_positive_bevel_the_top() {
    let (mut m, b, _) = setup();
    let l = 1.0;
    // +45 miter at end 1: the back edge ends W short of the front edge.
    let i = add_root(&mut m, &cut(b, l, (0.0, 0.0), (45.0, 0.0)));
    let p = vertices(&m, def_of(&m, i));
    assert!(near(p[1], v(l, 0.0, 0.0), 1e-12), "{p:?}");
    assert!(near(p[2], v(l - W, W, 0.0), 1e-12), "{p:?}");
    assert!(near(p[6], v(l - W, W, T), 1e-12), "{p:?}");
    // -45 miter at end 0: the front edge starts W in.
    let i = add_root(&mut m, &cut(b, l, (-45.0, 0.0), (0.0, 0.0)));
    let p = vertices(&m, def_of(&m, i));
    assert!(near(p[0], v(W, 0.0, 0.0), 1e-12), "{p:?}");
    assert!(near(p[3], v(0.0, W, 0.0), 1e-12), "{p:?}");
    // +45 bevel at end 0: the top edge starts T in.
    let i = add_root(&mut m, &cut(b, l, (0.0, 45.0), (0.0, 0.0)));
    let p = vertices(&m, def_of(&m, i));
    assert!(near(p[0], v(0.0, 0.0, 0.0), 1e-12), "{p:?}");
    assert!(near(p[4], v(T, 0.0, T), 1e-12), "{p:?}");
    assert!(near(p[7], v(T, W, T), 1e-12), "{p:?}");
}

#[test]
fn a_cut_board_is_a_clean_solid_with_the_analytic_volume() {
    let (mut m, b, _) = setup();
    for (l, end0, end1) in [
        (1.0, (45.0, 0.0), (0.0, 0.0)),
        (1.0, (45.0, 0.0), (45.0, 0.0)),
        (1.0, (45.0, 0.0), (-45.0, 0.0)),
        (0.5, (0.0, 30.0), (0.0, 30.0)),
        (0.75, (22.5, -15.0), (-60.0, 45.0)),
        (2.0, (80.0, 80.0), (-80.0, -80.0)),
    ] {
        let i = add_root(&mut m, &cut(b, l, end0, end1));
        assert_cut_board(&m, def_of(&m, i), l, end0, end1);
    }
}

#[test]
fn the_board_spans_its_long_point_length() {
    let (mut m, b, _) = setup();
    for (end0, end1) in [
        ((45.0, 0.0), (45.0, 0.0)),
        ((45.0, 0.0), (-45.0, 0.0)),
        ((-45.0, 0.0), (45.0, 0.0)),
        ((0.0, -30.0), (0.0, 30.0)),
        ((22.5, -15.0), (-60.0, 45.0)),
    ] {
        let i = add_root(&mut m, &cut(b, 0.8, end0, end1));
        let p = vertices(&m, def_of(&m, i));
        let lo = p.iter().fold(DVec3::splat(f64::INFINITY), |a, b| a.min(*b));
        let hi = p
            .iter()
            .fold(DVec3::splat(f64::NEG_INFINITY), |a, b| a.max(*b));
        assert!(near(lo, DVec3::ZERO, 1e-12), "{end0:?} {end1:?}: {lo:?}");
        assert!(near(hi, v(0.8, W, T), 1e-12), "{end0:?} {end1:?}: {hi:?}");
    }
}

#[test]
fn the_end_faces_lean_with_the_cuts() {
    let (mut m, b, _) = setup();
    let (end0, end1) = ((30.0, -20.0), (-45.0, 10.0));
    let i = add_root(&mut m, &cut(b, 1.0, end0, end1));
    let got = normals(&m, def_of(&m, i));
    let want = [
        v(0.0, 0.0, -1.0),
        v(0.0, 0.0, 1.0),
        v(0.0, -1.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(1.0, tan(end1.0), tan(end1.1)).normalize(),
        v(-1.0, tan(end0.0), tan(end0.1)).normalize(),
    ];
    assert_eq!(got.len(), 6);
    for (g, w) in got.iter().zip(want) {
        assert!((*g - w).length() < 1e-12, "normals {got:?}");
    }
}

#[test]
fn every_face_is_flat() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &cut(b, 1.0, (33.0, -12.0), (-71.0, 44.0)));
    let g = m
        .body(BodyId::Definition(def_of(&m, i)))
        .unwrap()
        .geometry();
    for (id, face) in g.faces() {
        let plane = g.face_plane(id).unwrap();
        for p in g.loop_points(&face.outer) {
            let off = (p - plane.point).dot(plane.normal);
            assert!(off.abs() < 1e-12, "face {id:?} point {p:?} off by {off}");
        }
    }
}

// ---- definitions ----

#[test]
fn boards_that_differ_only_in_end_cuts_are_different_definitions() {
    let (mut m, b, _) = setup();
    let square = add_root(&mut m, &cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)));
    let one = add_root(&mut m, &cut(b, 1.0, (45.0, 0.0), (0.0, 0.0)));
    let other_end = add_root(&mut m, &cut(b, 1.0, (0.0, 0.0), (45.0, 0.0)));
    let bevel = add_root(&mut m, &cut(b, 1.0, (0.0, 45.0), (0.0, 0.0)));
    let again = add_root(&mut m, &cut(b, 1.0, (45.0, 0.0), (0.0, 0.0)));
    let defs: Vec<DefinitionId> = [square, one, other_end, bevel]
        .iter()
        .map(|&i| def_of(&m, i))
        .collect();
    for x in 0..defs.len() {
        for y in x + 1..defs.len() {
            assert_ne!(defs[x], defs[y]);
        }
    }
    assert_eq!(def_of(&m, again), defs[1]);
    assert_eq!(m.board_definitions().count(), 4);
    assert_eq!(
        m.board_params(defs[1]),
        Some(&cut(b, 1.0, (45.0, 0.0), (0.0, 0.0)))
    );
}

#[test]
fn new_end_cuts_regenerate_through_a_new_definition() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)));
    let old = def_of(&m, i);
    let before = m.clone();
    let mut log = ModelEdit::new();
    let p = cut(b, 1.0, (45.0, 0.0), (-45.0, 15.0));
    m.set_board_params(i, &p, &mut log).unwrap();
    let new = def_of(&m, i);
    assert_ne!(new, old);
    assert!(m.definition(old).is_none(), "the unused square board goes");
    assert_eq!(m.board_params(new), Some(&p));
    assert_cut_board(&m, new, 1.0, (45.0, 0.0), (-45.0, 15.0));
    let after = m.clone();
    let mut undo = UndoStack::new();
    undo.push("Board", log);
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
    undo.redo(&mut m).unwrap();
    assert_eq!(m, after);
    // Back to square ends: a new square board.
    m.set_board_params(i, &BoardParams::new(b, 1.0).into(), &mut ModelEdit::new())
        .unwrap();
    assert_cut_board(&m, def_of(&m, i), 1.0, (0.0, 0.0), (0.0, 0.0));
    assert_eq!(m.board_definitions().count(), 1);
}

#[test]
fn bad_end_cuts_change_nothing() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)));
    for p in [
        cut(b, 1.0, (85.0, 0.0), (0.0, 0.0)),
        cut(b, 1.0, (0.0, f64::NAN), (0.0, 0.0)),
        cut(b, 0.1, (45.0, 0.0), (45.0, 0.0)),
    ] {
        let before = m.clone();
        let mut log = ModelEdit::new();
        assert_eq!(
            m.add_board(BodyId::Root, &p, DMat4::IDENTITY, &mut log),
            Err(ModelError::BadBoard),
            "{p:?}"
        );
        assert_eq!(
            m.set_board_params(i, &p, &mut log),
            Err(ModelError::BadBoard),
            "{p:?}"
        );
        assert_eq!(
            m.board_definition(&p, &mut log),
            Err(ModelError::BadBoard),
            "{p:?}"
        );
        assert_eq!(m, before, "{p:?}");
        assert!(log.is_empty(), "{p:?}");
    }
}

#[test]
fn the_set_board_record_refuses_bad_end_cuts() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)));
    let d = def_of(&m, i);
    let from = m.board_params(d).cloned();
    let before = m.clone();
    let record = ModelRecord::Stock(StockRecord::SetBoard {
        definition: d,
        from: from.clone(),
        to: Some(cut(b, 1.0, (0.0, 0.0), (0.0, 90.0))),
    });
    assert_eq!(m.apply(&record), Err(ModelError::BadBoard));
    assert_eq!(m, before);
    // Good end cuts through the record: the values change, the geometry doesn't.
    let good = cut(b, 1.0, (10.0, 0.0), (0.0, 0.0));
    m.apply(&ModelRecord::Stock(StockRecord::SetBoard {
        definition: d,
        from,
        to: Some(good.clone()),
    }))
    .unwrap();
    assert_eq!(m.board_params(d), Some(&good));
}

#[test]
fn turning_freeform_drops_the_end_cuts_and_keeps_the_shape() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &cut(b, 1.0, (45.0, 0.0), (45.0, 0.0)));
    let d = def_of(&m, i);
    assert_eq!(m.turn_freeform(d, &mut ModelEdit::new()), Ok(true));
    assert_eq!(m.board_params(d), None);
    assert_cut_board(&m, d, 1.0, (45.0, 0.0), (45.0, 0.0));
}

// ---- cut list ----

/// Two named "Rail" in the root at `x`.
fn add_named(m: &mut Model, p: &PartParams, name: &str, x: f64) -> InstanceId {
    let i = m
        .add_board(
            BodyId::Root,
            p,
            DMat4::from_translation(v(x, 0.0, 0.0)),
            &mut ModelEdit::new(),
        )
        .unwrap();
    let mut instance = m.root().instance(i).unwrap().clone();
    instance.name = name.into();
    m.set_instance(BodyId::Root, i, instance, &mut ModelEdit::new())
        .unwrap();
    i
}

#[test]
fn parts_and_rows_carry_the_end_cuts() {
    let (mut m, b, s) = setup();
    let mitered = cut(b, 1.0, (45.0, 0.0), (45.0, 0.0));
    let ends = [EndCut::new(45.0, 0.0), EndCut::new(45.0, 0.0)];
    add_named(&mut m, &mitered, "Rail", 0.0);
    add_named(&mut m, &mitered, "Rail", 1.0);
    add_named(&mut m, &cut(b, 1.0, (0.0, 0.0), (0.0, 0.0)), "Rail", 2.0);
    add_named(&mut m, &PanelParams::new(s, 0.6, 0.4).into(), "Top", 3.0);
    let all = parts(&m, &Scope::Model);
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].ends, ends);
    assert_eq!(all[1].ends, ends);
    assert_eq!(all[2].ends, [EndCut::SQUARE; 2]);
    assert_eq!(all[3].ends, [EndCut::SQUARE; 2]);
    // The mitered rails and the square rail have the same name, stock and size, but are
    // different rows.
    let rows = cut_list(&m, &Scope::Model);
    assert_eq!(rows.len(), 3, "{rows:?}");
    let rails: Vec<_> = rows.iter().filter(|r| r.name == "Rail").collect();
    assert_eq!(rails.len(), 2, "{rows:?}");
    for r in &rails {
        assert!((r.size - v(1.0, W, T)).abs().max_element() < 1e-12, "{r:?}");
        assert_eq!(r.stock, Some(b));
    }
    let mitered_row = rails.iter().find(|r| r.ends == ends).unwrap();
    assert_eq!(mitered_row.quantity, 2);
    let square_row = rails
        .iter()
        .find(|r| r.ends == [EndCut::SQUARE; 2])
        .unwrap();
    assert_eq!(square_row.quantity, 1);
    assert_eq!(end_cut_text(&mitered_row.ends), "45° miter both ends");
    assert_eq!(end_cut_text(&square_row.ends), "");
}

#[test]
fn the_cut_list_size_of_a_cut_board_is_its_long_point_length() {
    let (mut m, b, _) = setup();
    add_root(&mut m, &cut(b, 0.6, (45.0, 0.0), (-45.0, 30.0)));
    let rows = cut_list(&m, &Scope::Model);
    assert_eq!(rows.len(), 1);
    assert!(
        (rows[0].size - v(0.6, W, T)).abs().max_element() < 1e-12,
        "{rows:?}"
    );
    assert!(!rows[0].oversize);
}

#[test]
fn a_freeform_cut_board_lists_square_ends() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &cut(b, 1.0, (45.0, 0.0), (0.0, 0.0)));
    m.turn_freeform(def_of(&m, i), &mut ModelEdit::new())
        .unwrap();
    let rows = cut_list(&m, &Scope::Model);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].ends, [EndCut::SQUARE; 2]);
    assert_eq!(rows[0].stock, Some(b));
}

// ---- text ----

#[test]
fn end_cut_text_names_the_cuts() {
    let e = EndCut::new;
    let sq = EndCut::SQUARE;
    let cases = [
        ([sq, sq], ""),
        ([e(45.0, 0.0), sq], "45° miter one end"),
        ([sq, e(-45.0, 0.0)], "45° miter one end"),
        ([e(0.0, 30.0), sq], "30° bevel one end"),
        ([sq, e(45.0, -30.0)], "45° miter, 30° bevel one end"),
        ([e(45.0, 0.0), e(45.0, 0.0)], "45° miter both ends"),
        ([e(45.0, 0.0), e(-45.0, 0.0)], "45° miter both ends"),
        ([e(0.0, 15.0), e(0.0, 15.0)], "15° bevel both ends"),
        (
            [e(45.0, 30.0), e(-45.0, 30.0)],
            "45° miter, 30° bevel both ends",
        ),
        (
            [e(45.0, 0.0), e(22.5, 0.0)],
            "45° miter one end; 22.5° miter other end",
        ),
        (
            [e(0.0, 15.0), e(45.0, 0.0)],
            "15° bevel one end; 45° miter other end",
        ),
        (
            [e(45.0, 0.0), e(45.0, 10.0)],
            "45° miter one end; 45° miter, 10° bevel other end",
        ),
        ([e(33.333, 0.0), sq], "33.3° miter one end"),
        ([e(-7.66, 0.0), sq], "7.7° miter one end"),
        ([e(44.96, 0.0), e(45.0, 0.0)], "45° miter both ends"),
        ([e(80.0, 0.0), sq], "80° miter one end"),
        // Within the angle tolerance of 0: square.
        ([e(0.9e-6, -0.9e-6), sq], ""),
    ];
    for (ends, want) in cases {
        assert_eq!(end_cut_text(&ends), want, "{ends:?}");
    }
}
