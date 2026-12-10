// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Property: any sequence of board and panel edits and stock item size changes keeps every
//! board definition's box equal to its values, vertex by vertex, never leaves two board
//! definitions with matching values, and undoes and redoes exactly
//! (`docs/specs/m14-board-restock.md`).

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
    Restock(usize),
}

/// A small set of values, so that matches, cuts and merges happen often.
fn params(k: usize, b: StockId, s: StockId) -> PartParams {
    let board = |length: f64, rip: Option<f64>, planed: Option<f64>| {
        let mut p = BoardParams::new(b, length);
        p.rip = rip;
        p.planed = planed;
        PartParams::from(p)
    };
    match k % 10 {
        0 => board(0.5, None, None),
        1 => board(1.0, None, None),
        2 => board(1.0 + LINEAR_TOL * 0.5, None, None),
        3 => board(1.0, Some(0.05), None),
        4 => board(1.5, Some(0.05), Some(0.03)),
        5 => board(1.0, None, Some(0.035)),
        6 => PanelParams::new(s, 0.6, 0.4).into(),
        7 => PanelParams::new(s, 1.0, 0.5).into(),
        8 => PanelParams::new(s, 0.8, 0.45).into(),
        _ => {
            let mut p = BoardParams::new(b, 1.0);
            p.ends = [EndCut::new(30.0, 0.0), EndCut::new(0.0, -20.0)];
            p.into()
        }
    }
}

/// The stock item sizes a `Restock` picks from: three for the board item (thickness, width),
/// three for the sheet item (thickness, length, width). Each one fits a mitered board.
fn restocked(k: usize, m: &Model, b: StockId, s: StockId) -> (StockId, StockItem) {
    match k % 6 {
        n @ 0..=2 => {
            let (thickness, width) = [(0.0381, 0.0889), (0.03, 0.04), (0.045, 0.12)][n];
            let mut item = m.stock_item(b).unwrap().clone();
            item.thickness = thickness;
            item.kind = StockKind::Board {
                width,
                lengths: vec![],
            };
            (b, item)
        }
        n => {
            let (thickness, length, width) = [
                (0.018, 2.4384, 1.2192),
                (0.012, 0.8, 0.45),
                (0.025, 3.0, 1.5),
            ][n - 3];
            let mut item = m.stock_item(s).unwrap().clone();
            item.thickness = thickness;
            item.kind = StockKind::Sheet { length, width };
            (s, item)
        }
    }
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (0usize..10).prop_map(Op::Add),
        2 => (0usize..16, 0usize..10).prop_map(|(i, k)| Op::Set(i, k)),
        1 => (0usize..16).prop_map(Op::Freeform),
        1 => (0usize..16).prop_map(Op::RemoveInstance),
        3 => (0usize..6).prop_map(Op::Restock),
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
        prop_assert_eq!(m.made_from(*d), Some(p.stock()));
        let size = m.board_size(p);
        prop_assert!(size.is_ok(), "{:?}: {:?} doesn't fit: {:?}", d, p, size);
        let ends = match p {
            PartParams::Board(board) => board.ends,
            PartParams::Panel(_) => [EndCut::SQUARE; 2],
        };
        let corners = board_corners(size.unwrap(), &ends);
        let g = m.body(BodyId::Definition(*d)).unwrap().geometry();
        prop_assert_eq!(
            (g.vertex_count(), g.edge_count(), g.face_count()),
            (8, 12, 6)
        );
        for ((_, vertex), want) in g.vertices().zip(corners) {
            prop_assert!(
                (vertex.position - want).abs().max_element() <= 1e-12,
                "{:?}: vertex {:?}, want {:?}",
                d,
                vertex.position,
                want
            );
        }
        for (other, q) in &boards[k + 1..] {
            prop_assert!(!params_match(p, q), "{:?} and {:?} match", d, other);
        }
    }
    Ok(())
}

proptest! {
    #[test]
    fn any_edit_and_restock_sequence_holds_and_undoes(
        ops in proptest::collection::vec(op(), 0..24)
    ) {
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
                    let p = params(k, b, s);
                    let fits = m.board_size(&p).is_ok();
                    let at = DMat4::from_translation(DVec3::new(n as f64, 0.0, 0.0));
                    let result = m.add_board(BodyId::Root, &p, at, &mut log);
                    if fits {
                        prop_assert!(result.is_ok(), "{:?}", result);
                    } else {
                        prop_assert_eq!(result, Err(ModelError::BadBoard));
                        prop_assert!(log.is_empty());
                    }
                }
                Op::Set(i, k) => {
                    if instances.is_empty() {
                        continue;
                    }
                    let id = instances[i % instances.len()];
                    let d = m.root().instance(id).unwrap().definition;
                    let p = params(k, b, s);
                    let fits = m.board_size(&p).is_ok();
                    let parametric = m.is_parametric(d);
                    let result = m.set_board_params(id, &p, &mut log);
                    if !parametric {
                        prop_assert_eq!(result, Err(ModelError::NotBoard(d)));
                        prop_assert!(log.is_empty());
                    } else if fits {
                        prop_assert!(result.is_ok(), "{:?}", result);
                    } else {
                        prop_assert_eq!(result, Err(ModelError::BadBoard));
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
                Op::Restock(k) => {
                    let (id, item) = restocked(k, &m, b, s);
                    let count = root_instances(&m).len();
                    let result = m.set_stock_item(id, item.clone(), &mut log);
                    prop_assert!(result.is_ok(), "{:?}", result);
                    prop_assert_eq!(m.stock_item(id), Some(&item));
                    // Merging repoints instances; it never removes one.
                    prop_assert_eq!(root_instances(&m).len(), count);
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
