// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Properties of ends that line up (`docs/specs/m21-stock-ends-kernel.md`): parts built with
//! an end each on one plane are found there whatever their turn, mirroring, stretch, cuts and
//! order; one that is off hides the side; and moving the ends moves each by the same distance,
//! keeps the opposite ends, changes nothing else and undoes exactly.

use drydock_kernel::board::*;
use drydock_kernel::board_ends::*;
use drydock_kernel::board_resize::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DQuat, DVec3};
use proptest::prelude::*;

/// A part with one end on the plane x = 0 of the common frame, running towards -x.
#[derive(Clone, Debug)]
struct Part {
    /// 0 to 2 a board, 3 a panel by its length, 4 a panel by its width.
    kind: usize,
    /// Which stored length; few of them, so that parts often share a definition or come to.
    size: usize,
    miters: (f64, f64),
    /// Which of its two ends is on the plane: the one at the full size, or the one at 0.
    far: bool,
    mirrored: bool,
    /// Turn about x.
    roll: f64,
    /// Where it is along the plane.
    aside: (f64, f64),
    stretch: DVec3,
}

fn part() -> impl Strategy<Value = Part> {
    let miter = || prop_oneof![2 => Just(0.0), 1 => Just(45.0), 1 => Just(-45.0)];
    let stretch = || prop_oneof![4 => Just(1.0), 1 => 0.5f64..1.2];
    (
        (0usize..5, 0usize..3),
        (miter(), miter()),
        (any::<bool>(), any::<bool>()),
        0.0f64..std::f64::consts::TAU,
        (-3.0f64..3.0, -3.0f64..3.0),
        (stretch(), stretch(), stretch()),
    )
        .prop_map(
            |((kind, size), miters, (far, mirrored), roll, aside, (sx, sy, sz))| Part {
                kind,
                size,
                miters,
                far,
                mirrored,
                roll,
                aside,
                stretch: DVec3::new(sx, sy, sz),
            },
        )
}

/// The common frame, anywhere and turned any way.
fn frame() -> impl Strategy<Value = DMat4> {
    (
        (-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0),
        0.0f64..std::f64::consts::TAU,
        (-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0),
    )
        .prop_map(|((ax, ay, az), angle, (tx, ty, tz))| {
            let axis = DVec3::new(ax, ay, az + 1.5).normalize();
            DMat4::from_translation(DVec3::new(tx, ty, tz))
                * DMat4::from_quat(DQuat::from_axis_angle(axis, angle))
        })
}

fn axis(p: &Part) -> PartAxis {
    if p.kind == 4 {
        PartAxis::Width
    } else {
        PartAxis::Length
    }
}

fn params(p: &Part, board: StockId, sheet: StockId) -> PartParams {
    let long = [0.6, 0.8, 1.0][p.size];
    match p.kind {
        3 => PanelParams::new(sheet, long, 0.5).into(),
        4 => PanelParams::new(sheet, 0.5, long).into(),
        _ => {
            let mut b = BoardParams::new(board, long);
            b.ends = [EndCut::new(p.miters.0, 0.0), EndCut::new(p.miters.1, 0.0)];
            b.into()
        }
    }
}

/// The part's transform in the common frame, `off` beyond the plane.
fn transform(p: &Part, size: DVec3, off: f64) -> DMat4 {
    // The part's box with the resized axis along x: a panel by its width is turned a quarter.
    let (long, quarter) = match axis(p) {
        PartAxis::Length => (size.x * p.stretch.x, DMat4::IDENTITY),
        PartAxis::Width => (
            size.y * p.stretch.y,
            DMat4::from_rotation_z(-std::f64::consts::FRAC_PI_2),
        ),
    };
    let mirror = DVec3::new(1.0, 1.0, if p.mirrored { -1.0 } else { 1.0 });
    let shape = quarter * DMat4::from_scale(p.stretch);
    let run = if p.far {
        DMat4::from_translation(DVec3::new(-long, 0.0, 0.0))
    } else {
        DMat4::from_rotation_z(std::f64::consts::PI)
    };
    DMat4::from_translation(DVec3::new(off, p.aside.0, p.aside.1))
        * DMat4::from_rotation_x(p.roll)
        * DMat4::from_scale(mirror)
        * run
        * shape
}

fn build(parts: &[Part], frame: DMat4, off: &[f64]) -> (Model, Vec<InstanceId>) {
    let mut m = Model::new();
    let mut e = ModelEdit::new();
    let board = StockItem::board("2x4", 0.0381, 0.0889);
    let sheet = StockItem::sheet("Ply", 0.018, 2.4384, 1.2192);
    let board = m.add_stock_item(board, &mut e).unwrap();
    let sheet = m.add_stock_item(sheet, &mut e).unwrap();
    let ids = parts
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let values = params(p, board, sheet);
            let size = m.board_size(&values).unwrap();
            let at = frame * transform(p, size, off.get(k).copied().unwrap_or(0.0));
            m.add_board(BodyId::Root, &values, at, &mut e).unwrap()
        })
        .collect();
    (m, ids)
}

/// Smallest and largest of the part's corners along `direction`.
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

/// The side on the plane the parts were built on.
fn built_side(m: &Model, ids: &[InstanceId], out: DVec3) -> Option<AlignedEnds> {
    m.aligned_ends(ids)
        .into_iter()
        .find(|side| (side.out - out).length() <= 1e-6)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn ends_on_one_plane_are_found(
        parts in proptest::collection::vec(part(), 1..6),
        frame in frame(),
        turn in 0usize..6,
    ) {
        let (m, ids) = build(&parts, frame, &[]);
        let out = frame.transform_vector3(DVec3::X);
        let plane = frame.w_axis.truncate().dot(out);
        let side = built_side(&m, &ids, out);
        prop_assert!(side.is_some(), "{:?}", m.aligned_ends(&ids));
        let side = side.unwrap();
        prop_assert!((side.center.dot(out) - plane).abs() <= 1e-9);
        prop_assert_eq!(side.ends.len(), ids.len());
        for ((end, &i), p) in side.ends.iter().zip(&ids).zip(&parts) {
            let hold = if p.far { Hold::Start } else { Hold::End };
            prop_assert_eq!(*end, PartEnd { instance: i, axis: axis(p), hold });
        }
        // Every side found is one: all the parts reach it and none passes it.
        for side in m.aligned_ends(&ids) {
            let at = side.center.dot(side.out);
            for &i in &ids {
                prop_assert!((span(&m, i, side.out).1 - at).abs() <= ALIGN_TOL);
            }
        }
        // In another order the same sides, with the ends in that order.
        let mut other = ids.clone();
        other.rotate_left(turn % ids.len());
        prop_assert_eq!(m.aligned_ends(&other).len(), m.aligned_ends(&ids).len());
        let mut turned = built_side(&m, &other, out).unwrap().ends;
        turned.rotate_right(turn % ids.len());
        prop_assert_eq!(turned, side.ends);
    }

    #[test]
    fn one_end_off_the_plane_hides_the_side(
        parts in proptest::collection::vec(part(), 2..6),
        frame in frame(),
        which in 0usize..6,
        off in prop_oneof![0.0002f64..0.5, -0.5f64..-0.0002],
    ) {
        let mut offs = vec![0.0; parts.len()];
        offs[which % parts.len()] = off;
        let (m, ids) = build(&parts, frame, &offs);
        let out = frame.transform_vector3(DVec3::X);
        prop_assert!(built_side(&m, &ids, out).is_none());
    }

    #[test]
    fn the_ends_move_together_and_undo_as_one(
        parts in proptest::collection::vec(part(), 1..6),
        extra in part(),
        frame in frame(),
        // Round amounts, so that a part often comes to match another one.
        change in prop_oneof![Just(0.2), Just(-0.2), Just(0.4), -0.6f64..0.6],
    ) {
        // The last one lines up too, but isn't asked for.
        let mut all = parts.clone();
        all.push(extra);
        let (mut m, ids) = build(&all, frame, &[]);
        let (left, asked) = ids.split_last().unwrap();
        let out = frame.transform_vector3(DVec3::X);
        let side = built_side(&m, asked, out).unwrap();
        let how = side.resizes(change, false);
        let before = m.clone();
        let mut log = ModelEdit::new();
        let possible = how.iter().all(|(i, how)| m.resized_part(*i, how).is_ok());
        let result = m.resize_parts(&how, &mut log);
        prop_assert_eq!(result.is_ok(), possible);
        if !possible {
            prop_assert!(log.is_empty());
            prop_assert_eq!(&m, &before);
            return Ok(());
        }
        // A part may share a definition that differs by the tolerance.
        let slack = LINEAR_TOL + 1e-9;
        for (&i, p) in asked.iter().zip(&parts) {
            let (a, b) = (span(&before, i, out), span(&m, i, out));
            prop_assert!((a.0 - b.0).abs() <= 1e-9, "the other end moved: {:?} {:?}", a, b);
            prop_assert!((a.1 + change - b.1).abs() <= slack, "{:?} {:?}", a, b);
            let (old, new) = (before.part_size(i).unwrap(), m.part_size(i).unwrap());
            let k = usize::from(axis(p) == PartAxis::Width);
            prop_assert!((old[k] + change - new[k]).abs() <= slack);
            let (old, new) = (before.root().instance(i).unwrap(), m.root().instance(i).unwrap());
            prop_assert_eq!((&old.name, old.material), (&new.name, new.material));
        }
        prop_assert_eq!(before.root().instance(*left), m.root().instance(*left));
        prop_assert_eq!(span(&before, *left, out), span(&m, *left, out));
        prop_assert!(built_side(&m, asked, out).is_some(), "still lined up");

        prop_assert!(m.validate().is_empty());
        let definitions: Vec<_> = m.board_definitions().collect();
        for (k, (d, p)) in definitions.iter().enumerate() {
            prop_assert!(!m.instances_of(*d).is_empty(), "{:?} is unused", d);
            prop_assert!(check_body(&m, BodyId::Definition(*d)).unwrap().is_clean());
            for (other, q) in &definitions[k + 1..] {
                prop_assert!(!params_match(p, q), "{:?} and {:?} match", d, other);
            }
        }

        let after = m.clone();
        m.apply_edit(&log.inverse()).unwrap();
        prop_assert_eq!(&m, &before);
        m.apply_edit(&log).unwrap();
        prop_assert_eq!(&m, &after);
    }
}
