// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Properties of box scaling with boards and panels selected
//! (`docs/specs/m21-stock-scale-box.md`): whatever the parts, their places and the scales, each
//! part's ends are where the box puts them, its real length (a panel's width too) is in its
//! values, cuts keep their angles, nothing else changes, and every step undoes and redoes.

use drydock_kernel::board::*;
use drydock_kernel::board_scale::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use drydock_kernel::transform::TransformError;
use glam::{DMat4, DQuat, DVec2, DVec3};
use proptest::prelude::*;

/// Which part to place: 0 and 1 are boards, 2 a board of profiled stock, 3 and 4 panels.
#[derive(Clone, Debug)]
struct Placed {
    kind: usize,
    miters: (f64, f64),
    at: DMat4,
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

/// Scale the parts whose bit is set.
#[derive(Clone, Debug)]
struct Step {
    which: u8,
    fixed: DVec3,
    factors: DVec3,
}

fn step() -> impl Strategy<Value = Step> {
    let factor = || {
        prop_oneof![
            3 => Just(1.0),
            // Round ones, so that parts often come to match.
            1 => Just(2.0),
            1 => Just(0.5),
            1 => Just(-1.0),
            2 => 0.4f64..1.8,
            1 => -1.5f64..-0.5,
        ]
    };
    let at = || -3.0f64..3.0;
    (1u8..16, (at(), at(), at()), (factor(), factor(), factor())).prop_map(
        |(which, (x, y, z), (a, b, c))| Step {
            which,
            fixed: DVec3::new(x, y, z),
            factors: DVec3::new(a, b, c),
        },
    )
}

fn columns(t: DMat4) -> [DVec3; 3] {
    [t.x_axis, t.y_axis, t.z_axis].map(|c| c.truncate())
}

/// What a scale by `matrix` must make of one selected part.
fn check_scaled(
    before: &Model,
    m: &Model,
    i: InstanceId,
    matrix: DMat4,
) -> Result<(), TestCaseError> {
    let ((old, p), (new, q)) = (part(before, i), part(m, i));
    let want = matrix * old.transform;
    let (was, boxed, now) = (
        columns(old.transform),
        columns(want),
        columns(new.transform),
    );
    let (from, to) = (before.board_size(&p).unwrap(), m.board_size(&q).unwrap());
    let slack = 1e-8 + 2.0 * LINEAR_TOL * boxed.map(DVec3::length).into_iter().fold(1.0, f64::max);
    // The origin, and the far corner of the box around the part, are where the box puts them.
    prop_assert!((new.transform.w_axis - want.w_axis).length() <= 1e-9);
    for k in 0..3 {
        let axis = [DVec3::X, DVec3::Y, DVec3::Z][k];
        let a = want.transform_vector3(axis * from[k]);
        let b = new.transform.transform_vector3(axis * to[k]);
        prop_assert!((a - b).length() <= slack, "axis {}: {} not {}", k, b, a);
        let sized = k == 0 || k == 1 && matches!(p, PartParams::Panel(_));
        let ratio = boxed[k].length() / was[k].length();
        if sized && (ratio - 1.0).abs() > 1e-6 {
            prop_assert!((now[k].length() - 1.0).abs() <= 1e-8, "still stretched");
        } else if !sized || (ratio - 1.0).abs() < 1e-11 {
            prop_assert!((now[k] - boxed[k]).length() <= 1e-12);
            prop_assert!((from[k] - to[k]).abs() <= 2.0 * LINEAR_TOL);
        }
    }
    if let (PartParams::Board(p), PartParams::Board(q)) = (p, q) {
        for (p, q) in p.ends.iter().zip(&q.ends) {
            prop_assert!((p.miter - q.miter).abs() <= END_ANGLE_TOL);
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn any_run_of_scales_holds_and_undoes(
        parts in proptest::collection::vec(placed(), 1..5),
        steps in proptest::collection::vec(step(), 1..8),
    ) {
        let (mut m, ids) = build(&parts);
        let mut undo = UndoStack::new();
        let mut states = vec![m.clone()];
        for step in &steps {
            let (chosen, others): (Vec<_>, Vec<_>) = ids
                .iter()
                .enumerate()
                .partition(|(k, _)| step.which & (1 << k) != 0);
            let chosen: Vec<InstanceId> = chosen.into_iter().map(|(_, &i)| i).collect();
            if chosen.is_empty() {
                continue;
            }
            let selection: Vec<Entity> = chosen.iter().map(|&i| Entity::Instance(i)).collect();
            let matrix = DMat4::from_translation(step.fixed)
                * DMat4::from_scale(step.factors)
                * DMat4::from_translation(-step.fixed);
            let before = m.clone();
            let previews: Vec<_> = chosen.iter().map(|&i| m.scaled_part(i, matrix)).collect();
            let count = undo.undo_count();
            match scale_selection(&mut m, BodyId::Root, &selection, matrix, &mut undo, "Scale") {
                Ok(()) => {
                    for (&i, preview) in chosen.iter().zip(previews) {
                        let (params, transform) = preview.unwrap();
                        let (instance, now) = part(&m, i);
                        prop_assert!(params_match(&params, &now));
                        prop_assert!(instance.transform.abs_diff_eq(transform, 1e-9));
                        check_scaled(&before, &m, i, matrix)?;
                    }
                    for (_, &i) in others {
                        prop_assert_eq!(part(&before, i), part(&m, i));
                    }
                    sound(&m)?;
                }
                Err(error) => {
                    prop_assert_eq!(error, TransformError::Model(ModelError::BadBoard));
                    prop_assert!(previews.contains(&Err(ModelError::BadBoard)));
                    prop_assert_eq!(&m, &before);
                    prop_assert_eq!(undo.undo_count(), count);
                }
            }
            if undo.undo_count() != count {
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
