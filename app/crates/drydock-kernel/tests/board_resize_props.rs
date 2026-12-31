// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Properties of resizing placed parts (`docs/specs/m21-stock-resize-kernel.md`): whatever the
//! part, its place and its stretch, the held end stays, the real size changes by the amount
//! asked for, nothing else changes, every definition keeps the shape its values say, and every
//! step undoes and redoes exactly.

use drydock_kernel::board::*;
use drydock_kernel::board_resize::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DQuat, DVec2, DVec3};
use proptest::prelude::*;

/// Which part to place: 0 and 1 are boards, 2 a board of profiled stock, 3 and 4 panels.
#[derive(Clone, Debug)]
struct Placed {
    kind: usize,
    miters: (f64, f64),
    at: DMat4,
}

#[derive(Clone, Debug)]
struct Step {
    part: usize,
    how: PartResize,
}

fn stock(m: &mut Model) -> [StockId; 3] {
    let mut e = ModelEdit::new();
    let mut trim = StockItem::board("Trim", 0.02, 0.08);
    trim.profile = Some(vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.08, 0.0),
        DVec2::new(0.08, 0.02),
        DVec2::new(0.05, 0.008),
        DVec2::new(0.0, 0.01),
    ]);
    [
        StockItem::board("2x4", 0.0381, 0.0889),
        trim,
        StockItem::sheet("Ply", 0.018, 2.4384, 1.2192),
    ]
    .map(|item| m.add_stock_item(item, &mut e).unwrap())
}

fn params(placed: &Placed, stock: &[StockId; 3]) -> PartParams {
    let board = |stock, length| {
        let mut p = BoardParams::new(stock, length);
        let (a, b) = placed.miters;
        p.ends = [EndCut::new(a, 0.0), EndCut::new(b, 0.0)];
        p.into()
    };
    match placed.kind {
        0 => board(stock[0], 1.0),
        1 => board(stock[0], 1.5),
        2 => board(stock[1], 1.0),
        3 => PanelParams::new(stock[2], 1.0, 0.5).into(),
        _ => PanelParams::new(stock[2], 1.5, 0.5).into(),
    }
}

/// Turned, mirrored or not, stretched differently along each axis or not at all.
fn matrix() -> impl Strategy<Value = DMat4> {
    let stretch = || prop_oneof![2 => Just(1.0), 1 => 0.5f64..2.0];
    (
        (-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0),
        0.0f64..std::f64::consts::TAU,
        (-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0),
        (stretch(), stretch(), stretch()),
        any::<bool>(),
    )
        .prop_map(|((ax, ay, az), angle, (tx, ty, tz), (sx, sy, sz), flip)| {
            let axis = DVec3::new(ax, ay, az + 1.5).normalize();
            let sign = if flip { -1.0 } else { 1.0 };
            DMat4::from_translation(DVec3::new(tx, ty, tz))
                * DMat4::from_quat(DQuat::from_axis_angle(axis, angle))
                * DMat4::from_scale(DVec3::new(sx * sign, sy, sz))
        })
}

fn placed() -> impl Strategy<Value = Placed> {
    let miter = || prop_oneof![Just(0.0), Just(45.0), Just(-45.0)];
    (0usize..5, (miter(), miter()), matrix()).prop_map(|(kind, miters, at)| Placed {
        kind,
        miters,
        at,
    })
}

fn resize() -> impl Strategy<Value = PartResize> {
    (
        prop_oneof![3 => Just(PartAxis::Length), 1 => Just(PartAxis::Width)],
        prop_oneof![Just(Hold::Start), Just(Hold::End), Just(Hold::Center)],
        // Round amounts, so that parts often come to match; the rest anything.
        prop_oneof![
            Just(0.5),
            Just(-0.5),
            Just(0.25),
            Just(-0.25),
            Just(LINEAR_TOL * 0.5),
            -1.5f64..1.5
        ],
    )
        .prop_map(|(axis, hold, change)| PartResize::new(axis, hold, change))
}

fn step() -> impl Strategy<Value = Step> {
    (0usize..8, resize()).prop_map(|(part, how)| Step { part, how })
}

fn build(parts: &[Placed]) -> (Model, Vec<InstanceId>) {
    let mut m = Model::new();
    let stock = stock(&mut m);
    let ids = parts
        .iter()
        .map(|p| {
            m.add_board(
                BodyId::Root,
                &params(p, &stock),
                p.at,
                &mut ModelEdit::new(),
            )
            .unwrap()
        })
        .collect();
    (m, ids)
}

fn part(m: &Model, i: InstanceId) -> (Instance, PartParams) {
    let instance = m.root().instance(i).unwrap().clone();
    let params = m.board_params(instance.definition).unwrap().clone();
    (instance, params)
}

fn corners(m: &Model, i: InstanceId) -> Vec<DVec3> {
    let (instance, _) = part(m, i);
    let g = m
        .body(BodyId::Definition(instance.definition))
        .unwrap()
        .geometry();
    g.vertices()
        .map(|(_, v)| instance.transform.transform_point3(v.position))
        .collect()
}

/// The points of the part's box edge along `axis`: its start, middle and end, in the root.
fn marks(m: &Model, i: InstanceId, axis: PartAxis) -> [DVec3; 3] {
    let (instance, params) = part(m, i);
    let size = m.board_size(&params).unwrap();
    let far = match axis {
        PartAxis::Length => DVec3::new(size.x, 0.0, 0.0),
        PartAxis::Width => DVec3::new(0.0, size.y, 0.0),
    };
    [DVec3::ZERO, far / 2.0, far].map(|p| instance.transform.transform_point3(p))
}

fn sound(m: &Model) -> Result<(), TestCaseError> {
    prop_assert!(m.validate().is_empty(), "{:?}", m.validate());
    let all: Vec<(DefinitionId, &PartParams)> = m.board_definitions().collect();
    for (k, (d, p)) in all.iter().enumerate() {
        let size = m.board_size(p).unwrap();
        let profile = m.stock_item(p.stock()).unwrap().profile.as_ref();
        let want = match (p, profile) {
            (PartParams::Board(p), Some(points)) => profile_corners(p.length, points, &p.ends),
            (PartParams::Board(p), None) => board_corners(size, &p.ends).to_vec(),
            (PartParams::Panel(_), _) => board_corners(size, &[EndCut::SQUARE; 2]).to_vec(),
        };
        let g = m.body(BodyId::Definition(*d)).unwrap().geometry();
        prop_assert_eq!(g.vertex_count(), want.len());
        for ((_, vertex), want) in g.vertices().zip(&want) {
            let off = (vertex.position - *want).abs().max_element();
            prop_assert!(off <= 1e-12, "{:?} is off its corner by {}", d, off);
        }
        prop_assert!(check_body(m, BodyId::Definition(*d)).unwrap().is_clean());
        prop_assert!(!m.instances_of(*d).is_empty(), "{:?} is unused", d);
        for (other, q) in &all[k + 1..] {
            prop_assert!(!params_match(p, q), "{:?} and {:?} match", d, other);
        }
    }
    Ok(())
}

/// One resize that worked, against the model before it.
fn check_step(
    before: &Model,
    m: &Model,
    ids: &[InstanceId],
    i: InstanceId,
    how: PartResize,
) -> Result<(), TestCaseError> {
    let (old, new) = (before.part_size(i).unwrap(), m.part_size(i).unwrap());
    let mut want = old;
    let k = match how.axis {
        PartAxis::Length => 0,
        PartAxis::Width => 1,
    };
    if how.change.abs() > LINEAR_TOL {
        want[k] += how.change;
    }
    let slack = LINEAR_TOL + 1e-9;
    prop_assert!((new[k] - want[k]).abs() <= slack, "{} not {}", new, want);
    // Another board's definition may differ by the tolerance across the part too.
    prop_assert!((new - want).abs().max_element() <= 2.0 * slack);

    let (a, b) = (marks(before, i, how.axis), marks(m, i, how.axis));
    let held = match how.hold {
        Hold::Start => 0,
        Hold::Center => 1,
        Hold::End => 2,
    };
    let moved = (a[held] - b[held]).length();
    prop_assert!(moved <= 1e-9, "the held point moved by {}", moved);
    // Same direction, same cuts.
    let turn = (a[2] - a[0]).normalize() - (b[2] - b[0]).normalize();
    prop_assert!(turn.length() <= 1e-9);
    if let (PartParams::Board(p), PartParams::Board(q)) = (part(before, i).1, part(m, i).1) {
        for (p, q) in p.ends.iter().zip(&q.ends) {
            prop_assert!((p.miter - q.miter).abs() <= END_ANGLE_TOL);
        }
    }
    for &other in ids.iter().filter(|&&other| other != i) {
        prop_assert_eq!(part(before, other), part(m, other));
        prop_assert_eq!(corners(before, other), corners(m, other));
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn any_run_of_resizes_holds_and_undoes(
        parts in proptest::collection::vec(placed(), 1..5),
        steps in proptest::collection::vec(step(), 1..10),
    ) {
        let (mut m, ids) = build(&parts);
        let mut undo = UndoStack::new();
        let mut states = vec![m.clone()];
        for step in &steps {
            let i = ids[step.part % ids.len()];
            let before = m.clone();
            let mut log = ModelEdit::new();
            let preview = m.resized_part(i, &step.how);
            match m.resize_part(i, &step.how, &mut log) {
                Ok(()) => {
                    let (params, _) = preview.unwrap();
                    prop_assert!(params_match(&params, &part(&m, i).1));
                    check_step(&before, &m, &ids, i, step.how)?;
                    sound(&m)?;
                }
                Err(error) => {
                    prop_assert_eq!(&error, &ModelError::BadBoard);
                    prop_assert_eq!(preview, Err(error));
                    prop_assert!(log.is_empty());
                    prop_assert_eq!(&m, &before);
                }
            }
            if !log.is_empty() {
                undo.push("Resize", log);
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

    #[test]
    fn there_and_back_puts_every_corner_back(
        p in placed(),
        hold in prop_oneof![Just(Hold::Start), Just(Hold::End), Just(Hold::Center)],
        change in 0.001f64..0.5,
    ) {
        let (mut m, ids) = build(std::slice::from_ref(&p));
        // The first resize takes the stretch in, so start from a part that has none.
        let first = PartResize::new(PartAxis::Length, hold, -0.001);
        prop_assume!(m.resize_part(ids[0], &first, &mut ModelEdit::new()).is_ok());
        let before = corners(&m, ids[0]);
        for change in [change, -change] {
            let how = PartResize::new(PartAxis::Length, hold, change);
            // A panel may not outgrow its sheet.
            prop_assume!(m.resize_part(ids[0], &how, &mut ModelEdit::new()).is_ok());
        }
        for (a, b) in before.iter().zip(corners(&m, ids[0])) {
            prop_assert!((*a - b).length() <= 1e-9, "{} went to {}", a, b);
        }
    }
}
