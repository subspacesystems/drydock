// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Ends of several boards and panels that line up, and resizing those parts together
//! (`docs/specs/m21-stock-ends-kernel.md`).

use drydock_kernel::board::*;
use drydock_kernel::board_ends::*;
use drydock_kernel::board_resize::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::meta::AttrValue;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use drydock_kernel::tape::Guide;
use glam::{DMat4, DVec3};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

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
        .add_stock_item(StockItem::board("2x4", T, W), &mut e)
        .unwrap();
    let s = m
        .add_stock_item(StockItem::sheet("Ply", 0.018, 2.4384, 1.2192), &mut e)
        .unwrap();
    (m, b, s)
}

fn board(stock: StockId, length: f64) -> PartParams {
    BoardParams::new(stock, length).into()
}

fn panel(stock: StockId, length: f64, width: f64) -> PartParams {
    PanelParams::new(stock, length, width).into()
}

fn place(m: &mut Model, p: &PartParams, at: DMat4) -> InstanceId {
    m.add_board(BodyId::Root, p, at, &mut ModelEdit::new())
        .unwrap()
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v(x, y, z))
}

/// Turned half round about z, so that the end at 0 is at `x` and the board runs towards -x.
fn turned(x: f64, y: f64) -> DMat4 {
    at(x, y, 0.0) * DMat4::from_rotation_z(PI)
}

fn def_of(m: &Model, i: InstanceId) -> DefinitionId {
    m.root().instance(i).unwrap().definition
}

fn length(m: &Model, i: InstanceId) -> f64 {
    match m.board_params(def_of(m, i)).unwrap() {
        PartParams::Board(p) => p.length,
        PartParams::Panel(p) => p.length,
    }
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-9, "got {got}, want {want}");
}

#[track_caller]
fn near_point(got: DVec3, want: DVec3) {
    assert!((got - want).length() <= 1e-9, "got {got}, want {want}");
}

/// Smallest and largest of the instance's corners along `direction`.
fn span(m: &Model, i: InstanceId, direction: DVec3) -> (f64, f64) {
    let placed = m.root().instance(i).unwrap();
    let body = m.body(BodyId::Definition(placed.definition)).unwrap();
    body.geometry()
        .vertices()
        .map(|(_, p)| placed.transform.transform_point3(p.position).dot(direction))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

/// The ends as (part, axis, end that stays).
fn ends(side: &AlignedEnds) -> Vec<(InstanceId, PartAxis, Hold)> {
    side.ends
        .iter()
        .map(|e| (e.instance, e.axis, e.hold))
        .collect()
}

/// Resize together, check the model, and check that the one edit undoes and redoes exactly.
#[track_caller]
fn resize(m: &mut Model, how: &[(InstanceId, PartResize)]) -> ModelEdit {
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.resize_parts(how, &mut log).unwrap();
    assert!(m.validate().is_empty(), "{:?}", m.validate());
    let all: Vec<_> = m.board_definitions().collect();
    for (k, (d, p)) in all.iter().enumerate() {
        assert!(!m.instances_of(*d).is_empty(), "{d:?} is unused");
        for (other, q) in &all[k + 1..] {
            assert!(!params_match(p, q), "{d:?} and {other:?} match");
        }
    }
    let mut copy = m.clone();
    copy.apply_edit(&log.inverse()).unwrap();
    assert_eq!(copy, before);
    copy.apply_edit(&log).unwrap();
    assert_eq!(&copy, m);
    log
}

fn along(hold: Hold, change: f64) -> PartResize {
    PartResize::new(PartAxis::Length, hold, change)
}

fn paint(m: &mut Model, d: DefinitionId, name: &str) -> MaterialId {
    let mut e = ModelEdit::new();
    let material = m.add_material(Material::new(name, [0.6, 0.5, 0.3, 1.0]), &mut e);
    let body = BodyId::Definition(d);
    let face = m.body(body).unwrap().geometry().faces().next().unwrap().0;
    let materials = FaceMaterials {
        front: Some(material),
        ..FaceMaterials::default()
    };
    m.set_face_materials(body, face, materials, &mut e).unwrap();
    material
}

/// The front material of the first face of the part's definition.
fn painted(m: &Model, i: InstanceId) -> Option<MaterialId> {
    let body = m.body(BodyId::Definition(def_of(m, i))).unwrap();
    let face = body.geometry().faces().next().unwrap().0;
    body.face_materials(face).front
}

// Which ends line up

#[test]
fn boards_of_different_lengths_line_up_at_one_side() {
    let (mut m, b, _) = setup();
    // Both end at x = 2; the second is the other way round.
    let p = place(&mut m, &board(b, 1.0), at(1.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.5), turned(2.0, 0.5));
    let got = m.aligned_ends(&[p, q]);
    assert_eq!(got.len(), 1, "{got:?}");
    near_point(got[0].out, DVec3::X);
    assert_eq!(
        ends(&got[0]),
        [
            (p, PartAxis::Length, Hold::Start),
            (q, PartAxis::Length, Hold::End)
        ]
    );
    // Around y 0..W and 0.5-W..0.5, z 0..T.
    near_point(got[0].center, v(2.0, 0.25, T / 2.0));
    // The parts in the other order: the same side, listed in that order.
    let other = m.aligned_ends(&[q, p]);
    assert_eq!(other.len(), 1);
    near_point(other[0].out, DVec3::X);
    near_point(other[0].center, got[0].center);
    assert_eq!(other[0].ends, [got[0].ends[1], got[0].ends[0]]);
}

#[test]
fn boards_of_one_length_side_by_side_line_up_at_both_sides() {
    let (mut m, b, _) = setup();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    // On edge and higher up: only the plane across the length matters.
    let turn = DMat4::from_rotation_x(FRAC_PI_2);
    let q = place(&mut m, &board(b, 1.0), at(0.0, 3.0, 2.0) * turn);
    let got = m.aligned_ends(&[p, q]);
    assert_eq!(got.len(), 2);
    near_point(got[0].out, DVec3::X);
    near_point(got[1].out, DVec3::NEG_X);
    near(got[0].center.x, 1.0);
    near(got[1].center.x, 0.0);
    assert!(got[0].ends.iter().all(|e| e.hold == Hold::Start));
    assert!(got[1].ends.iter().all(|e| e.hold == Hold::End));
}

#[test]
fn a_side_counts_only_when_every_part_lines_up_there() {
    let (mut m, b, _) = setup();
    let mut parts: Vec<InstanceId> = (0..3)
        .map(|k| {
            let p = board(b, 1.0 + f64::from(k) * 0.25);
            place(&mut m, &p, at(0.0, f64::from(k), 0.0))
        })
        .collect();
    assert_eq!(m.aligned_ends(&parts).len(), 1);
    // The fourth starts 1 mm further on.
    parts.push(place(&mut m, &board(b, 2.0), at(0.001, 3.0, 0.0)));
    assert!(m.aligned_ends(&parts).is_empty());
    assert_eq!(m.aligned_ends(&parts[..3]).len(), 1);
}

#[test]
fn ends_that_meet_do_not_line_up() {
    let (mut m, b, _) = setup();
    // One runs from 0 to 1, the other from 1 to 2: they share a plane, on opposite sides of it.
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.0), at(1.0, 0.0, 0.0));
    assert!(m.aligned_ends(&[p, q]).is_empty());
}

#[test]
fn boards_that_are_not_parallel_do_not_line_up() {
    let (mut m, b, _) = setup();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let slant = DMat4::from_rotation_z(0.001);
    let q = place(&mut m, &board(b, 1.0), at(0.0, 0.5, 0.0) * slant);
    let across = DMat4::from_rotation_z(FRAC_PI_2);
    let r = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0) * across);
    assert!(m.aligned_ends(&[p, q]).is_empty());
    assert!(m.aligned_ends(&[p, r]).is_empty());
}

#[test]
fn cut_ends_line_up_by_their_long_points() {
    let (mut m, b, _) = setup();
    let mut cut = BoardParams::new(b, 1.0);
    cut.ends = [EndCut::new(45.0, 0.0), EndCut::new(-30.0, 10.0)];
    let p = place(&mut m, &cut.into(), at(0.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.0), at(0.0, 0.5, 0.0));
    let got = m.aligned_ends(&[p, q]);
    assert_eq!(got.len(), 2);
    near(got[0].center.x, 1.0);
    near(got[1].center.x, 0.0);
}

#[test]
fn a_panel_lines_up_by_its_length_or_its_width() {
    let (mut m, b, s) = setup();
    // Two panels, the second turned a quarter: its width runs along -x, its length along y.
    let p = place(&mut m, &panel(s, 1.0, 0.5), at(0.0, 0.0, 0.0));
    let quarter = DMat4::from_rotation_z(FRAC_PI_2);
    let q = place(&mut m, &panel(s, 0.5, 0.7), at(1.0, 0.0, 0.3) * quarter);
    let got = m.aligned_ends(&[p, q]);
    let all: Vec<_> = got.iter().map(ends).collect();
    use {Hold::*, PartAxis::*};
    assert_eq!(
        all,
        [
            vec![(p, Length, Start), (q, Width, End)],
            vec![(p, Width, Start), (q, Length, Start)],
            vec![(p, Width, End), (q, Length, End)],
        ]
    );
    near_point(got[0].out, DVec3::X);
    near_point(got[1].out, DVec3::Y);
    near_point(got[2].out, DVec3::NEG_Y);
    // y 0..0.5 for both, z from 0 to 0.318.
    near_point(got[0].center, v(1.0, 0.25, 0.159));
    // A board among them leaves only the sides across its length.
    let r = place(&mut m, &board(b, 0.4), at(0.6, 2.0, 1.0));
    let got = m.aligned_ends(&[p, q, r]);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].ends[2].hold, Start);
    assert_eq!(got[0].ends[2].axis, Length);
}

#[test]
fn one_part_has_all_its_ends() {
    let (mut m, b, s) = setup();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let q = place(&mut m, &panel(s, 1.0, 0.5), at(0.0, 0.0, 0.0));
    let outs = |i| -> Vec<DVec3> { m.aligned_ends(&[i]).iter().map(|s| s.out).collect() };
    assert_eq!(outs(p), [DVec3::X, DVec3::NEG_X]);
    assert_eq!(outs(q), [DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::NEG_Y]);
    // Listed twice it still counts once.
    assert_eq!(m.aligned_ends(&[p, p]), m.aligned_ends(&[p]));
    assert_eq!(m.aligned_ends(&[p, p])[0].ends.len(), 1);
}

#[test]
fn the_real_size_of_a_stretched_part_counts() {
    let (mut m, b, _) = setup();
    let p = place(&mut m, &board(b, 1.5), at(0.0, 0.0, 0.0));
    let double = DMat4::from_scale(v(1.5, 2.0, 1.0));
    let q = place(&mut m, &board(b, 1.0), at(0.0, 0.5, 0.0) * double);
    let got = m.aligned_ends(&[p, q]);
    assert_eq!(got.len(), 2);
    near_point(got[0].center, v(1.5, (0.5 + 2.0 * W) / 2.0, T / 2.0));
}

#[test]
fn a_mirrored_part_lines_up() {
    let (mut m, b, _) = setup();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let mirror = DMat4::from_scale(v(-1.0, 1.0, 1.0));
    let q = place(&mut m, &board(b, 1.0), at(1.0, 0.5, 0.0) * mirror);
    let got = m.aligned_ends(&[p, q]);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].ends[1].hold, Hold::End);
    assert_eq!(got[1].ends[1].hold, Hold::Start);
}

#[test]
fn a_skewed_part_has_no_ends() {
    let (mut m, b, _) = setup();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    // A board at 45 degrees, stretched along x only.
    let skew = DMat4::from_scale(v(2.0, 1.0, 1.0)) * DMat4::from_rotation_z(FRAC_PI_4);
    let q = place(&mut m, &board(b, 1.0), skew);
    assert!(m.aligned_ends(&[q]).is_empty());
    assert!(m.aligned_ends(&[p, q]).is_empty());
    assert!(m.aligned_ends(&[q, p]).is_empty());
}

#[test]
fn ends_may_be_a_tenth_of_a_millimetre_apart() {
    assert_eq!(ALIGN_TOL, 1e-4);
    let (mut m, b, _) = setup();
    let first = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let near = place(&mut m, &board(b, 1.5), at(0.00008, 0.5, 0.0));
    let other = place(&mut m, &board(b, 2.0), at(-0.00008, 1.0, 0.0));
    assert_eq!(m.aligned_ends(&[first, near]).len(), 1);
    assert_eq!(m.aligned_ends(&[first, other]).len(), 1);
    // Between the farthest two, not from the first.
    assert!(m.aligned_ends(&[first, near, other]).is_empty());
    assert!(m.aligned_ends(&[near, first, other]).is_empty());
}

#[test]
fn only_boards_and_panels_in_one_body_line_up() {
    let (mut m, b, _) = setup();
    let mut e = ModelEdit::new();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.0), at(0.0, 0.5, 0.0));
    let info = DefinitionInfo {
        name: "Frame".into(),
        group: true,
    };
    let frame = m.add_definition(info, &mut e);
    let placed = |definition| Instance {
        definition,
        transform: DMat4::IDENTITY,
        name: String::new(),
        material: None,
    };
    let frame_part = m.add_instance(BodyId::Root, placed(frame), &mut e).unwrap();
    let inside: Vec<InstanceId> = [0.0, 0.5]
        .map(|y| {
            m.add_board(
                BodyId::Definition(frame),
                &board(b, 1.0),
                at(0.0, y, 0.0),
                &mut e,
            )
            .unwrap()
        })
        .to_vec();
    assert_eq!(m.aligned_ends(&[p, q]).len(), 2);
    assert_eq!(m.aligned_ends(&inside).len(), 2);
    assert!(m.aligned_ends(&[p, inside[1]]).is_empty());
    assert!(m.aligned_ends(&[p, frame_part]).is_empty());
    assert!(m.aligned_ends(&[p, InstanceId(9999)]).is_empty());
    assert!(m.aligned_ends(&[]).is_empty());
    m.turn_freeform(def_of(&m, p), &mut e).unwrap();
    assert!(m.aligned_ends(&[p, q]).is_empty());
}

// Resizing them together

#[test]
fn the_resizes_hold_the_opposite_ends_or_the_middles() {
    let (mut m, b, _) = setup();
    let p = place(&mut m, &board(b, 1.0), at(1.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.5), turned(2.0, 0.5));
    let side = m.aligned_ends(&[p, q]).remove(0);
    assert_eq!(
        side.resizes(0.25, false),
        [(p, along(Hold::Start, 0.25)), (q, along(Hold::End, 0.25))]
    );
    assert_eq!(
        side.resizes(-0.25, true),
        [
            (p, along(Hold::Center, -0.25)),
            (q, along(Hold::Center, -0.25))
        ]
    );
}

#[test]
fn lined_up_ends_move_together_and_the_others_stay() {
    let (mut m, b, s) = setup();
    let p = place(&mut m, &board(b, 1.0), at(1.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.5), turned(2.0, 0.5));
    let quarter = DMat4::from_rotation_z(FRAC_PI_2);
    let r = place(&mut m, &panel(s, 0.5, 0.7), at(2.0, 1.0, 0.0) * quarter);
    // Lined up with the others but not named: it must not change.
    let left = place(&mut m, &board(b, 1.0), at(1.0, 3.0, 0.0));
    let parts = [p, q, r];
    for change in [0.0381, -0.2] {
        let before: Vec<_> = parts.iter().map(|&i| span(&m, i, DVec3::X)).collect();
        let sides = m.aligned_ends(&parts);
        assert_eq!(sides.len(), 1);
        resize(&mut m, &sides[0].resizes(change, false));
        for (&i, (lo, hi)) in parts.iter().zip(before) {
            let now = span(&m, i, DVec3::X);
            near(now.0, lo);
            near(now.1, hi + change);
        }
        assert_eq!(span(&m, left, DVec3::X), (1.0, 2.0));
    }
    near(length(&m, p), 1.0 + 0.0381 - 0.2);
    near(length(&m, q), 1.5 + 0.0381 - 0.2);
    // The panel's width runs along x; its length stays.
    let size = m.part_size(r).unwrap();
    near(size.x, 0.5);
    near(size.y, 0.7 + 0.0381 - 0.2);
}

#[test]
fn copies_resized_alike_keep_their_definition() {
    let (mut m, b, _) = setup();
    let mut e = ModelEdit::new();
    // Three legs of one definition, one of them upside down.
    let legs = [
        place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0)),
        place(&mut m, &board(b, 1.0), at(0.0, 0.5, 0.0)),
        place(&mut m, &board(b, 1.0), turned(1.0, 1.0)),
    ];
    let leg = def_of(&m, legs[0]);
    let info = DefinitionInfo {
        name: "Leg".into(),
        group: false,
    };
    m.set_definition(leg, info, &mut e).unwrap();
    let note = AttrValue::Bool(true);
    m.set_attr(leg, "shop.note", note.clone(), &mut e).unwrap();
    let guide = Guide::Point(v(0.1, 0.0, 0.0));
    m.add_guide(BodyId::Definition(leg), guide, &mut e).unwrap();
    let oak = paint(&mut m, leg, "Oak");

    let sides = m.aligned_ends(&legs);
    assert_eq!(sides.len(), 2);
    resize(&mut m, &sides[0].resizes(0.5, false));
    for &i in &legs {
        assert_eq!(def_of(&m, i), leg);
        let (lo, hi) = span(&m, i, DVec3::X);
        near(lo, 0.0);
        near(hi, 1.5);
    }
    near(length(&m, legs[0]), 1.5);
    assert_eq!(m.board_definitions().count(), 1);
    assert_eq!(m.definition(leg).unwrap().name, "Leg");
    assert_eq!(m.attr(leg, "shop.note"), Some(&note));
    assert_eq!(painted(&m, legs[0]), Some(oak));
    assert_eq!(
        m.body(BodyId::Definition(leg))
            .unwrap()
            .guides()
            .iter()
            .count(),
        1
    );
}

#[test]
fn copies_with_lines_drawn_on_them_become_clean_ones() {
    let (mut m, b, _) = setup();
    let parts = [0.0, 0.5].map(|y| place(&mut m, &board(b, 1.0), at(0.0, y, 0.0)));
    let body = BodyId::Definition(def_of(&m, parts[0]));
    m.edit_geometry(body, &mut ModelEdit::new(), |ctx, edit| {
        let p = ctx.insert_vertex(v(0.2, 0.02, T), edit);
        let q = ctx.insert_vertex(v(0.4, 0.02, T), edit);
        ctx.insert_edge(p, q, edit).unwrap();
    })
    .unwrap();
    let sides = m.aligned_ends(&parts);
    resize(&mut m, &sides[0].resizes(0.5, false));
    assert_eq!(def_of(&m, parts[0]), def_of(&m, parts[1]));
    let shape = m.body(BodyId::Definition(def_of(&m, parts[0]))).unwrap();
    assert_eq!(shape.geometry().vertex_count(), 8);
    for i in parts {
        near(span(&m, i, DVec3::X).1, 1.5);
    }
}

#[test]
fn a_copy_that_is_left_out_keeps_the_old_definition() {
    let (mut m, b, _) = setup();
    let parts: Vec<InstanceId> = (0..3)
        .map(|k| place(&mut m, &board(b, 1.0), at(0.0, f64::from(k), 0.0)))
        .collect();
    let old = def_of(&m, parts[0]);
    let oak = paint(&mut m, old, "Oak");
    let sides = m.aligned_ends(&parts[..2]);
    resize(&mut m, &sides[0].resizes(0.5, false));
    assert_eq!(def_of(&m, parts[2]), old);
    near(length(&m, parts[2]), 1.0);
    let new = def_of(&m, parts[0]);
    assert_ne!(new, old);
    assert_eq!(def_of(&m, parts[1]), new);
    near(length(&m, parts[1]), 1.5);
    assert_eq!(painted(&m, parts[0]), Some(oak));
}

/// One part grows to the size another had, which grows too: each keeps its own definition and
/// paint, in whichever order they are given and whichever way they go.
#[test]
fn parts_that_take_each_others_old_sizes_keep_their_own_paint() {
    for change in [0.5, -0.5] {
        for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
            let (mut m, b, _) = setup();
            let parts: Vec<InstanceId> = [1.0, 1.5, 2.0]
                .iter()
                .enumerate()
                .map(|(k, &long)| place(&mut m, &board(b, long), at(0.0, k as f64, 0.0)))
                .collect();
            let definitions: Vec<_> = parts.iter().map(|&i| def_of(&m, i)).collect();
            let paints: Vec<_> = definitions
                .iter()
                .zip(["Red", "Green", "Blue"])
                .map(|(&d, name)| Some(paint(&mut m, d, name)))
                .collect();
            let given = order.map(|k| parts[k]);
            let sides = m.aligned_ends(&given);
            assert_eq!(sides.len(), 1);
            resize(&mut m, &sides[0].resizes(change, false));
            for (k, long) in [1.0, 1.5, 2.0].into_iter().enumerate() {
                near(length(&m, parts[k]), long + change);
                assert_eq!(def_of(&m, parts[k]), definitions[k], "{order:?}");
                assert_eq!(painted(&m, parts[k]), paints[k], "{order:?}");
            }
        }
    }
}

#[test]
fn copies_stretched_differently_get_their_own_sizes() {
    let (mut m, b, _) = setup();
    let double = DMat4::from_scale(v(2.0, 1.0, 1.0));
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.0), at(0.0, 0.5, 0.0) * double);
    let old = def_of(&m, p);
    let sides = m.aligned_ends(&[p, q]);
    assert_eq!(sides.len(), 1);
    // The ends at 0 line up, so the ends at 1 and 2 stay.
    resize(&mut m, &sides[0].resizes(0.25, false));
    near(length(&m, p), 1.25);
    near(length(&m, q), 2.25);
    near(span(&m, p, DVec3::X).0, -0.25);
    near(span(&m, p, DVec3::X).1, 1.0);
    near(span(&m, q, DVec3::X).0, -0.25);
    near(span(&m, q, DVec3::X).1, 2.0);
    // The last to leave the shared definition takes it along.
    assert_eq!([p, q].iter().filter(|&&i| def_of(&m, i) == old).count(), 1);
}

#[test]
fn parts_that_would_swap_sizes_still_get_the_right_ones() {
    // Only stretched parts can do this: each one's new size is the other's stored one.
    let (mut m, b, _) = setup();
    let scale = |x| DMat4::from_scale(v(x, 1.0, 1.0));
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0) * scale(2.0));
    let q = place(&mut m, &board(b, 2.5), at(0.0, 0.5, 0.0) * scale(0.2));
    resize(
        &mut m,
        &[(p, along(Hold::Start, 0.5)), (q, along(Hold::Start, 0.5))],
    );
    near(length(&m, p), 2.5);
    near(length(&m, q), 1.0);
    near(m.part_size(p).unwrap().x, 2.5);
    near(m.part_size(q).unwrap().x, 1.0);
}

#[test]
fn one_part_that_can_not_be_resized_stops_them_all() {
    let (mut m, b, s) = setup();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 0.25), at(0.0, 0.5, 0.0));
    let wide = place(&mut m, &panel(s, 2.4, 0.5), at(0.0, 1.0, 0.0));
    let before = m.clone();
    let mut refuse = |how: &[(InstanceId, PartResize)], error: ModelError| {
        let mut log = ModelEdit::new();
        assert_eq!(m.resize_parts(how, &mut log), Err(error));
        assert!(log.is_empty());
        assert_eq!(m, before);
    };
    let by = |i, change| (i, along(Hold::Start, change));
    refuse(&[by(p, -0.5), by(q, -0.5)], ModelError::BadBoard);
    refuse(&[by(p, 0.1), by(wide, 0.1)], ModelError::BadBoard);
    // The same part twice, even with changes that do nothing.
    refuse(&[by(p, 0.1), by(q, 0.1), by(p, 0.1)], ModelError::BadBoard);
    refuse(&[by(p, 0.0), by(p, 0.0)], ModelError::BadBoard);
    // The first error in the order given.
    let nobody = InstanceId(9999);
    refuse(
        &[by(p, 0.1), by(nobody, 0.1), by(q, -0.5)],
        ModelError::UnknownInstance(nobody),
    );
    refuse(&[by(q, -0.5), by(nobody, 0.1)], ModelError::BadBoard);
}

#[test]
fn changes_within_the_tolerance_are_left_out() {
    let (mut m, b, _) = setup();
    let p = place(&mut m, &board(b, 1.0), at(0.0, 0.0, 0.0));
    let q = place(&mut m, &board(b, 1.0), at(0.0, 0.5, 0.0));
    let before = m.clone();
    let still = along(Hold::Start, LINEAR_TOL);
    assert!(resize(&mut m, &[(p, still), (q, still)]).is_empty());
    assert!(resize(&mut m, &[]).is_empty());
    assert_eq!(m, before);
    resize(&mut m, &[(p, still), (q, along(Hold::Start, 0.5))]);
    near(length(&m, p), 1.0);
    near(length(&m, q), 1.5);
}

#[test]
fn an_earlier_record_in_the_log_stays() {
    let (mut m, b, _) = setup();
    let mut log = ModelEdit::new();
    let start = m.clone();
    let p = m
        .add_board(BodyId::Root, &board(b, 1.0), at(0.0, 0.0, 0.0), &mut log)
        .unwrap();
    let count = log.records.len();
    let how = [(p, along(Hold::Start, 0.5))];
    m.resize_parts(&how, &mut log).unwrap();
    assert!(log.records.len() > count);
    m.apply_edit(&log.inverse()).unwrap();
    assert_eq!(m, start);
}
