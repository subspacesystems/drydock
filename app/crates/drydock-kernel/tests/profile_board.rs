// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Boards cut from stock with a profile (`docs/specs/m19-profile-board.md`): the extruded
//! outline, end cuts, no rip or planed value, stock changes, the cut list, copies, the file.

mod cutlist_common;

use drydock_kernel::board::*;
use drydock_kernel::copy::{extract, insert};
use drydock_kernel::cutlist::{Scope, cut_list};
use drydock_kernel::format::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec2, DVec3};
use proptest::prelude::*;

const W: f64 = 0.089;
const T: f64 = 0.019;

type Cuts = [(f64, f64); 2];
const SQUARE: Cuts = [(0.0, 0.0); 2];

/// Points from fractions of the width and thickness.
fn outline(fractions: &[(f64, f64)]) -> Vec<DVec2> {
    fractions
        .iter()
        .map(|&(x, y)| DVec2::new(x * W, y * T))
        .collect()
}

fn rectangle() -> Vec<DVec2> {
    outline(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)])
}

/// Concave, seven points: a flat back and a face with a hollow.
fn casing() -> Vec<DVec2> {
    outline(&[
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.75, 1.0),
        (0.6, 0.3),
        (0.2, 0.5),
        (0.0, 0.4),
    ])
}

/// Seven points like `casing`, another shape.
fn other_casing() -> Vec<DVec2> {
    let mut points = casing();
    points[4] = DVec2::new(0.5 * W, 0.8 * T);
    points
}

/// A quarter round: the corner at full width and full thickness is missing.
fn quarter_round() -> Vec<DVec2> {
    let mut points = vec![(0.0, 0.0), (1.0, 0.0)];
    for k in 1..8 {
        let a = std::f64::consts::FRAC_PI_2 * k as f64 / 8.0;
        points.push((a.cos(), a.sin()));
    }
    points.push((0.0, 1.0));
    outline(&points)
}

fn item(profile: Option<Vec<DVec2>>) -> StockItem {
    let mut item = StockItem::board("Trim", T, W);
    item.profile = profile;
    item
}

fn model(profile: Option<Vec<DVec2>>) -> (Model, StockId) {
    let mut m = Model::new();
    let id = m
        .add_stock_item(item(profile), &mut ModelEdit::new())
        .unwrap();
    (m, id)
}

fn board(stock: StockId, length: f64, cuts: Cuts) -> PartParams {
    let mut p = BoardParams::new(stock, length);
    p.ends = cuts.map(|(miter, bevel)| EndCut::new(miter, bevel));
    p.into()
}

fn ripped(stock: StockId, length: f64, rip: Option<f64>, planed: Option<f64>) -> PartParams {
    let mut p = BoardParams::new(stock, length);
    p.rip = rip;
    p.planed = planed;
    p.into()
}

fn add_root(m: &mut Model, p: &PartParams) -> DefinitionId {
    let i = m
        .add_board(BodyId::Root, p, DMat4::IDENTITY, &mut ModelEdit::new())
        .unwrap();
    m.root().instance(i).unwrap().definition
}

fn set_stock(m: &mut Model, id: StockId, item: StockItem) -> ModelEdit {
    let mut log = ModelEdit::new();
    m.set_stock_item(id, item, &mut log).unwrap();
    log
}

/// The spec's rule, written out on its own: what the cut takes away at each point.
fn insets(points: &[DVec2], (miter, bevel): (f64, f64)) -> Vec<f64> {
    let (m, b) = (miter.to_radians().tan(), bevel.to_radians().tan());
    let raw: Vec<f64> = points.iter().map(|p| m * p.x + b * p.y).collect();
    let least = raw.iter().copied().fold(f64::INFINITY, f64::min);
    raw.iter().map(|x| x - least).collect()
}

/// The most both cuts take away along any one point's edge.
fn need(points: &[DVec2], cuts: Cuts) -> f64 {
    let (a, b) = (insets(points, cuts[0]), insets(points, cuts[1]));
    a.iter().zip(&b).map(|(a, b)| a + b).fold(0.0, f64::max)
}

fn corners(points: &[DVec2], l: f64, cuts: Cuts) -> Vec<DVec3> {
    let ends = [insets(points, cuts[0]), insets(points, cuts[1])];
    let start = points.iter().zip(&ends[0]);
    let end = points.iter().zip(&ends[1]);
    start
        .map(|(p, x)| DVec3::new(*x, p.x, p.y))
        .chain(end.map(|(p, x)| DVec3::new(l - x, p.x, p.y)))
        .collect()
}

/// The outline's area times the length left at its centroid (the cuts are planes).
fn volume(points: &[DVec2], l: f64, cuts: Cuts) -> f64 {
    let (mut area, mut moment) = (0.0, DVec2::ZERO);
    for (k, p) in points.iter().enumerate() {
        let q = points[(k + 1) % points.len()];
        let cross = p.perp_dot(q);
        area += cross / 2.0;
        moment += (*p + q) * cross / 6.0;
    }
    let mut with_centroid = points.to_vec();
    with_centroid.push(moment / area);
    let at = |cut| *insets(&with_centroid, cut).last().unwrap();
    area * (l - at(cuts[0]) - at(cuts[1]))
}

fn near(got: &[DVec3], want: &[DVec3]) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!(
            (*g - *w).abs().max_element() <= 1e-12,
            "got {got:?}\nwant {want:?}"
        );
    }
}

fn vertices(m: &Model, d: DefinitionId) -> Vec<DVec3> {
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    g.vertices().map(|(_, vertex)| vertex.position).collect()
}

/// The definition's geometry is what its values and its stock item say, a clean solid.
fn assert_shape(m: &Model, d: DefinitionId) {
    let PartParams::Board(p) = m.board_params(d).expect("a board").clone() else {
        panic!("a panel");
    };
    let cuts = p.ends.map(|end| (end.miter, end.bevel));
    let item = m.stock_item(p.stock).unwrap();
    let size = m.board_size(&p.clone().into()).unwrap();
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    let counts = (g.vertex_count(), g.edge_count(), g.face_count());
    let report = check_body(m, BodyId::Definition(d)).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert!(m.validate().is_empty(), "{:?}", m.validate());
    let Some(points) = &item.profile else {
        assert_eq!(counts, (8, 12, 6));
        near(&vertices(m, d), &board_corners(size, &p.ends));
        return;
    };
    let n = points.len();
    assert_eq!(counts, (2 * n, 3 * n, n + 2));
    near(&vertices(m, d), &corners(points, p.length, cuts));
    let want = volume(points, p.length, cuts);
    let got = report.volume.unwrap();
    assert!(
        (got - want).abs() <= 1e-9 * want,
        "volume {got}, not {want}"
    );
    for (id, face) in g.faces() {
        let plane = g.face_plane(id).unwrap();
        for q in g.loop_points(&face.outer) {
            let off = (q - plane.point).dot(plane.normal);
            assert!(off.abs() < 1e-9, "{id:?} is off its plane by {off}");
        }
    }
}

/// Undoing `log` gives `before` back exactly, redoing it `m` again.
fn assert_undo(before: &Model, m: &Model, log: &ModelEdit) {
    let mut copy = m.clone();
    copy.apply_edit(&log.inverse()).unwrap();
    assert_eq!(&copy, before);
    copy.apply_edit(log).unwrap();
    assert_eq!(&copy, m);
}

// -- the shape ----------------------------------------------------------------------------

#[test]
fn a_board_is_the_outline_along_its_length() {
    let (mut m, s) = model(Some(casing()));
    let p = board(s, 1.2, SQUARE);
    assert_eq!(m.board_size(&p), Ok(DVec3::new(1.2, W, T)));
    let d = add_root(&mut m, &p);
    assert_shape(&m, d);
    // Point 3 of the profile, (0.75 W, T), at both ends.
    let got = vertices(&m, d);
    assert_eq!(got[3], DVec3::new(0.0, 0.75 * W, T));
    assert_eq!(got[10], DVec3::new(1.2, 0.75 * W, T));
    // The same values share the definition.
    assert_eq!(add_root(&mut m, &p), d);
}

#[test]
fn the_faces_follow_the_profiles_edges_then_the_ends() {
    let (mut m, s) = model(Some(casing()));
    let d = add_root(&mut m, &board(s, 1.0, SQUARE));
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    let got: Vec<DVec3> = g
        .faces()
        .map(|(id, _)| g.face_plane(id).unwrap().normal)
        .collect();
    let points = casing();
    let mut want: Vec<DVec3> = (0..points.len())
        .map(|k| {
            let along = (points[(k + 1) % points.len()] - points[k]).normalize();
            DVec3::new(0.0, along.y, -along.x)
        })
        .collect();
    want.extend([DVec3::X, DVec3::NEG_X]);
    for (g, w) in got.iter().zip(&want) {
        assert!(g.distance(*w) < 1e-9, "got {got:?}\nwant {want:?}");
    }
}

#[test]
fn end_cuts_lean_the_ends_and_keep_the_long_point_length() {
    let (mut m, s) = model(Some(casing()));
    for cuts in [
        [(45.0, 0.0), (45.0, 0.0)],
        [(-45.0, 0.0), (45.0, 0.0)],
        [(0.0, 30.0), (0.0, -45.0)],
        [(30.0, -20.0), (-10.0, 60.0)],
    ] {
        let d = add_root(&mut m, &board(s, 1.0, cuts));
        assert_shape(&m, d);
    }
}

#[test]
fn the_long_point_is_a_point_the_profile_has() {
    // These cuts are longest at full width and thickness, where a quarter round has no wood.
    let cuts = [(-45.0, -45.0), (-30.0, -60.0)];
    let ends = cuts.map(|(miter, bevel)| EndCut::new(miter, bevel));
    let points = quarter_round();
    near(
        &profile_corners(0.7, &points, &ends),
        &corners(&points, 0.7, cuts),
    );
    let (mut m, s) = model(Some(points));
    let d = add_root(&mut m, &board(s, 0.7, cuts));
    assert_shape(&m, d);
    let x: Vec<f64> = vertices(&m, d).iter().map(|p| p.x).collect();
    assert_eq!(x.iter().copied().fold(f64::INFINITY, f64::min), 0.0);
    assert_eq!(x.iter().copied().fold(f64::NEG_INFINITY, f64::max), 0.7);
}

#[test]
fn a_four_point_rectangle_is_a_box_too() {
    let (mut m, s) = model(Some(rectangle()));
    let d = add_root(&mut m, &board(s, 1.0, [(45.0, 0.0), (0.0, 10.0)]));
    assert_shape(&m, d);
}

#[test]
fn a_profile_too_fine_for_the_model_is_not_good() {
    // Two points, then two edges, closer than the model's tolerance of 1e-5.
    let mut close = casing();
    close.insert(4, close[3] - DVec2::new(5e-6, 0.0));
    assert!(!profile_is_good(&close, W, T));
    let slot = |gap: f64| {
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(W, 0.0),
            DVec2::new(W, T),
            DVec2::new(0.5 * W + gap, T),
            DVec2::new(0.5 * W + gap, 0.5 * T),
            DVec2::new(0.5 * W, 0.5 * T),
            DVec2::new(0.5 * W, T),
            DVec2::new(0.0, T),
        ]
    };
    assert!(!profile_is_good(&slot(5e-6), W, T));
    assert!(profile_is_good(&slot(1e-4), W, T));
}

// -- no rip width or planed thickness -----------------------------------------------------

#[test]
fn rip_and_planed_are_refused() {
    let (mut m, s) = model(Some(casing()));
    let i = m
        .add_board(
            BodyId::Root,
            &board(s, 1.0, SQUARE),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap();
    let before = m.clone();
    for (rip, planed) in [
        (Some(0.05), None),
        (None, Some(0.01)),
        (Some(W), None),
        (None, Some(T)),
    ] {
        let p = ripped(s, 1.0, rip, planed);
        assert_eq!(m.board_size(&p), Err(ModelError::BadBoard));
        let mut log = ModelEdit::new();
        assert_eq!(
            m.add_board(BodyId::Root, &p, DMat4::IDENTITY, &mut log),
            Err(ModelError::BadBoard)
        );
        assert_eq!(
            m.set_board_params(i, &p, &mut log),
            Err(ModelError::BadBoard)
        );
        assert!(log.is_empty());
        assert_eq!(m, before);
        assert_eq!(
            restock_params(&p, &item(Some(casing()))),
            board(s, 1.0, SQUARE)
        );
        assert_eq!(restock_params(&p, &item(None)), p);
    }
}

// -- changing the stock item --------------------------------------------------------------

#[test]
fn a_rename_leaves_the_boards_alone() {
    let (mut m, s) = model(Some(casing()));
    let d = add_root(&mut m, &board(s, 1.0, [(45.0, 0.0), (0.0, 0.0)]));
    let mut renamed = item(Some(casing()));
    renamed.name = "Door casing".into();
    let log = set_stock(&mut m, s, renamed);
    assert_eq!(log.records.len(), 1, "{log:?}");
    assert!(m.is_parametric(d));
    assert_shape(&m, d);
}

#[test]
fn a_profile_with_as_many_points_moves_the_corners() {
    let (mut m, s) = model(Some(casing()));
    let d = add_root(&mut m, &board(s, 1.0, [(45.0, 0.0), (0.0, 20.0)]));
    let body = BodyId::Definition(d);
    let red = m.add_material(
        Material::new("Red", [1.0, 0.0, 0.0, 1.0]),
        &mut ModelEdit::new(),
    );
    let faces: Vec<_> = m
        .body(body)
        .unwrap()
        .geometry()
        .faces()
        .map(|(id, _)| id)
        .collect();
    let paint = FaceMaterials {
        front: Some(red),
        ..FaceMaterials::default()
    };
    m.set_face_materials(body, faces[4], paint, &mut ModelEdit::new())
        .unwrap();
    let before = m.clone();
    let log = set_stock(&mut m, s, item(Some(other_casing())));
    assert_shape(&m, d);
    let now = m.body(body).unwrap();
    assert!(now.geometry().faces().map(|(id, _)| id).eq(faces.clone()));
    assert_eq!(now.face_materials(faces[4]), paint);
    assert_undo(&before, &m, &log);
}

#[test]
fn another_kind_of_shape_replaces_the_geometry() {
    let shapes = [
        None,
        Some(casing()),
        Some(quarter_round()),
        Some(rectangle()),
    ];
    for from in &shapes {
        for to in &shapes {
            let (mut m, s) = model(from.clone());
            let d = add_root(&mut m, &board(s, 1.0, [(45.0, 0.0), (0.0, 20.0)]));
            let body = BodyId::Definition(d);
            cutlist_common::guide_point_in(&mut m, body, DVec3::new(0.5, 0.0, 0.1));
            let red = m.add_material(
                Material::new("Red", [1.0, 0.0, 0.0, 1.0]),
                &mut ModelEdit::new(),
            );
            let face = m.body(body).unwrap().geometry().faces().next().unwrap().0;
            let paint = FaceMaterials {
                front: Some(red),
                ..FaceMaterials::default()
            };
            m.set_face_materials(body, face, paint, &mut ModelEdit::new())
                .unwrap();
            let before = m.clone();
            let log = set_stock(&mut m, s, item(to.clone()));
            assert!(m.is_parametric(d), "{from:?} -> {to:?}");
            assert_shape(&m, d);
            let now = m.body(body).unwrap();
            for (id, _) in now.face_material_entries() {
                assert!(
                    now.geometry().face(id).is_some(),
                    "paint left on a face that is gone"
                );
            }
            assert!(!now.guides().is_empty(), "the guide stays");
            assert_undo(&before, &m, &log);
        }
    }
}

#[test]
fn a_new_profile_clears_rip_and_planed_and_merges_what_matches() {
    let (mut m, s) = model(None);
    let full = add_root(&mut m, &board(s, 1.0, SQUARE));
    let narrow = add_root(&mut m, &ripped(s, 1.0, Some(0.05), None));
    let thin = add_root(&mut m, &ripped(s, 2.0, None, Some(0.01)));
    let before = m.clone();
    let log = set_stock(&mut m, s, item(Some(casing())));
    assert!(m.definition(narrow).is_none(), "merged into the first");
    assert_eq!(m.instances_of(full).len(), 2);
    assert_eq!(m.board_params(full), Some(&board(s, 1.0, SQUARE)));
    assert_eq!(m.board_params(thin), Some(&board(s, 2.0, SQUARE)));
    assert_shape(&m, full);
    assert_shape(&m, thin);
    assert_undo(&before, &m, &log);
}

#[test]
fn a_profile_the_end_cuts_do_not_fit_is_refused() {
    let cuts = [(-60.0, 0.0), (60.0, 0.0)];
    let mut tight = item(Some(casing()));
    let (mut m, s) = model(tight.profile.clone());
    add_root(&mut m, &board(s, need(&casing(), cuts) + 0.01, cuts));
    let before = m.clone();
    tight.kind = StockKind::Board {
        width: 2.0 * W,
        lengths: vec![],
    };
    for p in tight.profile.as_mut().unwrap() {
        p.x *= 2.0;
    }
    let mut log = ModelEdit::new();
    let result = m.set_stock_item(s, tight, &mut log);
    // Opposite miters: the board is a parallelogram and loses the same everywhere.
    assert_eq!(result, Err(ModelError::BadBoard));
    assert!(log.is_empty());
    assert_eq!(m, before);
}

#[test]
fn a_reshaped_profiled_board_turns_freeform() {
    let (mut m, s) = model(Some(casing()));
    let d = add_root(&mut m, &board(s, 1.0, SQUARE));
    let e = add_root(&mut m, &board(s, 2.0, SQUARE));
    cutlist_common::polyline_in(
        &mut m,
        BodyId::Definition(d),
        &[DVec3::new(0.2, 0.02, 0.1), DVec3::new(0.3, 0.02, 0.1)],
    );
    let reshaped = vertices(&m, d);
    set_stock(&mut m, s, item(Some(quarter_round())));
    assert!(!m.is_parametric(d));
    assert_eq!(vertices(&m, d), reshaped);
    assert_shape(&m, e);
}

// -- the cut list, copies and the file ----------------------------------------------------

#[test]
fn the_cut_list_has_the_bounding_size() {
    let (mut m, s) = model(Some(quarter_round()));
    add_root(&mut m, &board(s, 1.0, [(-45.0, -45.0), (0.0, 0.0)]));
    let rows = cut_list(&m, &Scope::Model);
    assert_eq!(rows.len(), 1);
    let off = rows[0].size - DVec3::new(1.0, W, T);
    assert!(off.abs().max_element() < 1e-12, "{:?}", rows[0].size);
    assert_eq!((rows[0].stock, rows[0].oversize), (Some(s), false));
}

#[test]
fn a_copy_in_another_model_is_the_same_board() {
    let (mut m, s) = model(Some(casing()));
    let d = add_root(&mut m, &board(s, 1.0, [(45.0, 0.0), (0.0, 0.0)]));
    let i = m.instances_of(d)[0].1;
    let clip = extract(&m, BodyId::Root, &[Entity::Instance(i)]).unwrap();
    // Its stock has the same name but no profile, so the profiled item comes along.
    let (mut other, plain) = model(None);
    insert(
        &mut other,
        BodyId::Root,
        &clip,
        DMat4::IDENTITY,
        &mut UndoStack::new(),
        "Paste",
    )
    .unwrap();
    let (d, p) = other.board_definitions().next().unwrap();
    assert_ne!(p.stock(), plain);
    assert_shape(&other, d);
}

#[test]
fn a_profiled_board_round_trips_in_the_native_file() {
    let (mut m, s) = model(Some(casing()));
    add_root(&mut m, &board(s, 1.0, [(45.0, 0.0), (0.0, 20.0)]));
    let text = to_text(&m).unwrap();
    assert_eq!(from_text(&text).unwrap(), m);
    let line = text.lines().find(|l| l.starts_with("board ")).unwrap();
    let mut fields: Vec<&str> = line.split(' ').collect();
    assert_eq!(fields[4], "-", "{line}");
    fields[4] = "0.05";
    let error = from_text(&text.replace(line, &fields.join(" "))).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::Rejected(ModelError::BadBoard));
}

// -- properties ---------------------------------------------------------------------------

/// A simple outline, usually concave: one point per slice of the circle at any distance from
/// the middle, stretched to reach all four sides.
fn any_outline() -> impl Strategy<Value = Vec<DVec2>> {
    proptest::collection::vec((0.0..0.8f64, 0.3..1.0f64), 4..12).prop_map(|points| {
        let n = points.len() as f64;
        let points: Vec<DVec2> = points
            .iter()
            .enumerate()
            .map(|(k, &(jitter, radius))| {
                let angle = std::f64::consts::TAU * (k as f64 + jitter) / n;
                DVec2::from_angle(angle) * radius
            })
            .collect();
        let min = points.iter().copied().reduce(DVec2::min).unwrap();
        let max = points.iter().copied().reduce(DVec2::max).unwrap();
        points
            .iter()
            .map(|p| (*p - min) / (max - min) * DVec2::new(W, T))
            .collect()
    })
}

fn angle() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.0),
        Just(45.0),
        Just(-45.0),
        Just(80.0),
        -80.0..=80.0f64
    ]
}

fn any_cuts() -> impl Strategy<Value = Cuts> {
    (angle(), angle(), angle(), angle()).prop_map(|(a, b, c, d)| [(a, b), (c, d)])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn any_profile_and_cuts_make_a_clean_solid(
        points in any_outline(),
        cuts in any_cuts(),
        extra in 1e-4..2.0f64,
    ) {
        prop_assert!(profile_is_good(&points, W, T), "{points:?}");
        let l = need(&points, cuts) + extra;
        let (mut m, s) = model(Some(points));
        let d = add_root(&mut m, &board(s, l, cuts));
        assert_shape(&m, d);
    }

    #[test]
    fn cuts_that_meet_are_refused(
        points in any_outline(),
        cuts in any_cuts(),
        fraction in 0.0..=1.0f64,
    ) {
        let need = need(&points, cuts);
        prop_assume!(need > 1e-3);
        let (m, s) = model(Some(points));
        let l = need * fraction + LINEAR_TOL * 0.5;
        prop_assert_eq!(m.board_size(&board(s, l, cuts)), Err(ModelError::BadBoard));
    }

    #[test]
    fn any_run_of_stock_changes_holds_and_undoes(
        ops in proptest::collection::vec((0usize..10, 0usize..5), 1..16),
    ) {
        let shapes =
            [None, Some(casing()), Some(other_casing()), Some(quarter_round()), Some(rectangle())];
        let (mut m, s) = model(None);
        let mut undo = UndoStack::new();
        let mut states = vec![m.clone()];
        for (op, k) in ops {
            let mut log = ModelEdit::new();
            if op < 5 {
                let p = match k {
                    0 => board(s, 1.0, SQUARE),
                    1 => ripped(s, 1.0, Some(0.05), None),
                    2 => ripped(s, 1.0, None, Some(0.01)),
                    3 => board(s, 0.8, [(45.0, 0.0), (-30.0, 20.0)]),
                    _ => board(s, 1.0 + LINEAR_TOL * 0.5, SQUARE),
                };
                let fits = m.board_size(&p).is_ok();
                let added = m.add_board(BodyId::Root, &p, DMat4::IDENTITY, &mut log);
                prop_assert_eq!(added.is_ok(), fits);
            } else {
                m.set_stock_item(s, item(shapes[k].clone()), &mut log).unwrap();
            }
            let boards: Vec<_> = m.board_definitions().map(|(d, p)| (d, p.clone())).collect();
            for (n, (d, p)) in boards.iter().enumerate() {
                assert_shape(&m, *d);
                prop_assert!(boards[n + 1..].iter().all(|(_, q)| !params_match(p, q)));
            }
            if !log.is_empty() {
                undo.push("Edit", log);
                states.push(m.clone());
            }
        }
        for state in states.iter().rev().skip(1) {
            undo.undo(&mut m).unwrap();
            prop_assert_eq!(&m, state);
        }
        for state in &states[1..] {
            undo.redo(&mut m).unwrap();
            prop_assert_eq!(&m, state);
        }
    }
}
