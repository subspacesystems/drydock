// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Property: any sequence of board and panel edits keeps every board definition's box equal to
//! its values, never leaves two board definitions with matching values, and undoes and redoes
//! exactly (`docs/specs/m14-board-kernel.md`).

use drydock_kernel::board::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec3};
use proptest::prelude::*;

#[derive(Clone, Debug)]
enum Op {
    Add(usize),
    Set(usize, usize),
    Freeform(usize),
    RemoveInstance(usize),
}

/// A small set of values, so that matches and repeats happen often.
fn params(k: usize, b: StockId, s: StockId) -> PartParams {
    let board = |length: f64, rip: Option<f64>, planed: Option<f64>| {
        let mut p = BoardParams::new(b, length);
        p.rip = rip;
        p.planed = planed;
        PartParams::from(p)
    };
    match k % 8 {
        0 => board(0.5, None, None),
        1 => board(1.0, None, None),
        2 => board(1.0 + LINEAR_TOL * 0.5, None, None),
        3 => board(1.0, Some(0.05), None),
        4 => board(1.5, Some(0.05), Some(0.03)),
        5 => board(1.0, None, Some(0.03)),
        6 => PanelParams::new(s, 0.6, 0.4).into(),
        _ => PanelParams::new(s, 1.0, 0.5).into(),
    }
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (0usize..8).prop_map(Op::Add),
        3 => (0usize..16, 0usize..8).prop_map(|(i, k)| Op::Set(i, k)),
        1 => (0usize..16).prop_map(Op::Freeform),
        1 => (0usize..16).prop_map(Op::RemoveInstance),
    ]
}

fn root_instances(m: &Model) -> Vec<InstanceId> {
    m.root().instances().map(|(id, _)| id).collect()
}

fn check(m: &Model) -> Result<(), TestCaseError> {
    prop_assert!(m.validate().is_empty(), "{:?}", m.validate());
    let boards: Vec<(DefinitionId, PartParams)> =
        m.board_definitions().map(|(d, p)| (d, p.clone())).collect();
    for (k, (d, p)) in boards.iter().enumerate() {
        prop_assert_eq!(m.board_params(*d), Some(p));
        prop_assert_eq!(m.made_from(*d), Some(p.stock()));
        let size = m.board_size(p).unwrap();
        let g = m.body(BodyId::Definition(*d)).unwrap().geometry();
        prop_assert_eq!(
            (g.vertex_count(), g.edge_count(), g.face_count()),
            (8, 12, 6)
        );
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for (_, vertex) in g.vertices() {
            lo = lo.min(vertex.position);
            hi = hi.max(vertex.position);
        }
        prop_assert!(lo.abs().max_element() <= 1e-12, "{:?}", lo);
        prop_assert!(
            (hi - size).abs().max_element() <= 1e-12,
            "{:?} vs {:?}",
            hi,
            size
        );
        for (other, q) in &boards[k + 1..] {
            prop_assert!(!params_match(p, q), "{:?} and {:?} match", d, other);
        }
    }
    Ok(())
}

proptest! {
    #[test]
    fn any_board_edit_sequence_holds_and_undoes(ops in proptest::collection::vec(op(), 0..20)) {
        let mut m = Model::new();
        let mut setup = ModelEdit::new();
        let b = m
            .add_stock_item(StockItem::board("2x4", 0.0381, 0.0889), &mut setup)
            .unwrap();
        let s = m
            .add_stock_item(StockItem::sheet("Ply", 0.018, 2.4384, 1.2192), &mut setup)
            .unwrap();
        let start = m.clone();
        let mut undo = UndoStack::new();
        let mut states = vec![m.clone()];
        for (n, op) in ops.iter().enumerate() {
            let mut log = ModelEdit::new();
            let instances = root_instances(&m);
            match *op {
                Op::Add(k) => {
                    let at = DMat4::from_translation(DVec3::new(n as f64, 0.0, 0.0));
                    m.add_board(BodyId::Root, &params(k, b, s), at, &mut log).unwrap();
                }
                Op::Set(i, k) => {
                    if instances.is_empty() {
                        continue;
                    }
                    let id = instances[i % instances.len()];
                    let d = m.root().instance(id).unwrap().definition;
                    let result = m.set_board_params(id, &params(k, b, s), &mut log);
                    if m.is_parametric(d) || result.is_ok() {
                        prop_assert!(result.is_ok(), "{:?}", result);
                    } else {
                        prop_assert_eq!(result, Err(ModelError::NotBoard(d)));
                        prop_assert!(log.is_empty());
                    }
                }
                Op::Freeform(i) => {
                    if instances.is_empty() {
                        continue;
                    }
                    let id = instances[i % instances.len()];
                    let d = m.root().instance(id).unwrap().definition;
                    m.turn_freeform(d, &mut log).unwrap();
                }
                Op::RemoveInstance(i) => {
                    if instances.is_empty() {
                        continue;
                    }
                    let id = instances[i % instances.len()];
                    m.remove_instance(BodyId::Root, id, &mut log).unwrap();
                }
            }
            check(&m)?;
            if !log.is_empty() {
                undo.push("Edit", log);
                states.push(m.clone());
            }
        }
        let end = m.clone();
        // Undo walks back through every state, then redo forward again.
        for state in states.iter().rev().skip(1) {
            undo.undo(&mut m).unwrap();
            prop_assert_eq!(&m, state);
        }
        prop_assert_eq!(&m, &start);
        while undo.redo(&mut m).unwrap().is_some() {}
        prop_assert_eq!(&m, &end);
    }
}
