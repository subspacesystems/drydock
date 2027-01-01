// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Parts that take each other's sizes in one scale or resize
//! (`docs/specs/m21-stock-scale-swap.md`): each keeps its own definition and paint, whatever
//! the order of the selection.

use drydock_kernel::board::*;
use drydock_kernel::board_resize::{Hold, PartAxis, PartResize};
use drydock_kernel::board_scale::scale_selection;
use drydock_kernel::meta::AttrValue;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use drydock_kernel::tape::Guide;
use glam::{DMat4, DVec3};
use proptest::prelude::*;
use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;

const T: f64 = 0.0381;
const W: f64 = 0.0889;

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

fn place(m: &mut Model, p: &PartParams, at: DMat4) -> InstanceId {
    m.add_board(BodyId::Root, p, at, &mut ModelEdit::new())
        .unwrap()
}

/// Which way a part's length runs.
#[derive(Clone, Copy)]
enum Along {
    X,
    Y,
    Z,
}

/// At `x`, with the length along an axis of the model.
fn lay(x: f64, along: Along) -> DMat4 {
    let turn = match along {
        Along::X => DMat4::IDENTITY,
        Along::Y => DMat4::from_rotation_z(FRAC_PI_2),
        Along::Z => DMat4::from_rotation_y(-FRAC_PI_2),
    };
    DMat4::from_translation(DVec3::new(x, 0.0, 0.0)) * turn
}

fn def_of(m: &Model, i: InstanceId) -> DefinitionId {
    m.root().instance(i).unwrap().definition
}

/// The stored length, and a panel's width (0 for a board).
fn stored(m: &Model, i: InstanceId) -> (f64, f64) {
    match m.board_params(def_of(m, i)).unwrap() {
        PartParams::Board(p) => (p.length, 0.0),
        PartParams::Panel(p) => (p.length, p.width),
    }
}

#[track_caller]
fn assert_stored(m: &Model, i: InstanceId, length: f64, width: f64) {
    let (l, w) = stored(m, i);
    assert!(
        (l - length).abs() <= 1e-9 && (w - width).abs() <= 1e-9,
        "got {l} x {w}, want {length} x {width}"
    );
}

/// Give the definition its own paint and name.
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
    let info = DefinitionInfo {
        name: name.into(),
        group: false,
    };
    m.set_definition(d, info, &mut e).unwrap();
    material
}

/// The front material of the first face of the part's definition.
fn painted(m: &Model, i: InstanceId) -> Option<MaterialId> {
    let body = m.body(BodyId::Definition(def_of(m, i))).unwrap();
    let face = body.geometry().faces().next().unwrap().0;
    body.face_materials(face).front
}

/// A line drawn on top of the definition.
fn draw_on(m: &mut Model, d: DefinitionId) {
    m.edit_geometry(BodyId::Definition(d), &mut ModelEdit::new(), |ctx, edit| {
        let p = ctx.insert_vertex(DVec3::new(0.2, 0.02, T), edit);
        let q = ctx.insert_vertex(DVec3::new(0.4, 0.02, T), edit);
        ctx.insert_edge(p, q, edit).unwrap();
    })
    .unwrap();
}

fn vertices(m: &Model, i: InstanceId) -> usize {
    let body = m.body(BodyId::Definition(def_of(m, i))).unwrap();
    body.geometry().vertex_count()
}

/// Every definition has the shape its values say (lines drawn on it aside), and no two match.
#[track_caller]
fn assert_sound(m: &Model) {
    assert!(m.validate().is_empty(), "{:?}", m.validate());
    let all: Vec<_> = m.board_definitions().collect();
    for (k, (d, p)) in all.iter().enumerate() {
        assert!(!m.instances_of(*d).is_empty(), "{d:?} is unused");
        let g = m.body(BodyId::Definition(*d)).unwrap().geometry();
        let want = board_corners(m.board_size(p).unwrap(), &[EndCut::SQUARE; 2]);
        for ((_, vertex), want) in g.vertices().zip(&want) {
            assert!((vertex.position - *want).length() <= 1e-9);
        }
        if g.vertex_count() == want.len() {
            assert!(check_body(m, BodyId::Definition(*d)).unwrap().is_clean());
        }
        for (other, q) in &all[k + 1..] {
            assert!(!params_match(p, q), "{d:?} and {other:?} match");
        }
    }
}

/// Scale about the origin, check the model, and check the one undo step both ways. Each part
/// must end where its transform says.
#[track_caller]
fn scale(m: &mut Model, parts: &[InstanceId], x: f64, y: f64, z: f64) {
    let matrix = DMat4::from_scale(DVec3::new(x, y, z));
    let selection: Vec<Entity> = parts.iter().map(|&i| Entity::Instance(i)).collect();
    let before = m.clone();
    let want: Vec<_> = parts
        .iter()
        .map(|&i| m.scaled_part(i, matrix).unwrap())
        .collect();
    let mut undo = UndoStack::new();
    scale_selection(m, BodyId::Root, &selection, matrix, &mut undo, "Scale").unwrap();
    assert_sound(m);
    for (&i, (params, transform)) in parts.iter().zip(want) {
        assert!(params_match(m.board_params(def_of(m, i)).unwrap(), &params));
        let got = m.root().instance(i).unwrap().transform;
        assert!(got.abs_diff_eq(transform, 1e-9));
    }
    assert_eq!(undo.undo_count(), 1);
    let after = m.clone();
    undo.undo(m).unwrap();
    assert_eq!(*m, before);
    undo.redo(m).unwrap();
    assert_eq!(*m, after);
}

/// Every order of `0..n`.
fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for shorter in orders(n - 1) {
        for at in 0..n {
            let mut order = shorter.clone();
            order.insert(at, n - 1);
            all.push(order);
        }
    }
    all
}

fn pick(parts: &[InstanceId], order: &[usize]) -> Vec<InstanceId> {
    order.iter().map(|&k| parts[k]).collect()
}

// -- cycles --------------------------------------------------------------------------------

#[test]
fn two_boards_that_swap_lengths_keep_what_is_theirs() {
    for order in orders(2) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(3.0, Along::Y)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        let paints = [0, 1].map(|k| paint(&mut m, definitions[k], ["Rail", "Post"][k]));
        let notes = [0, 1].map(|k| AttrValue::Bool(k == 0));
        let mut e = ModelEdit::new();
        for k in 0..2 {
            m.set_attr(definitions[k], "shop.note", notes[k].clone(), &mut e)
                .unwrap();
        }
        let guide = Guide::Point(DVec3::new(0.5, 0.0, 0.0));
        m.add_guide(BodyId::Definition(definitions[1]), guide, &mut e)
            .unwrap();
        scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 1.0);
        for k in 0..2 {
            let d = definitions[k];
            assert_stored(&m, parts[k], [2.0, 1.0][k], 0.0);
            assert_eq!(def_of(&m, parts[k]), d, "{order:?}");
            assert_eq!(painted(&m, parts[k]), Some(paints[k]), "{order:?}");
            assert_eq!(m.definition(d).unwrap().name, ["Rail", "Post"][k]);
            assert_eq!(m.attr(d, "shop.note"), Some(&notes[k]));
            let guides = m.body(BodyId::Definition(d)).unwrap().guides();
            assert_eq!(guides.is_empty(), k == 0);
        }
    }
}

#[test]
fn two_panels_that_swap_sizes_keep_what_is_theirs() {
    for order in orders(2) {
        let (mut m, _, s) = setup();
        let sheet = |l, w| PartParams::from(PanelParams::new(s, l, w));
        let parts = [
            place(&mut m, &sheet(0.5, 1.0), lay(0.0, Along::X)),
            place(&mut m, &sheet(1.0, 0.5), lay(3.0, Along::Y)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        let paints = [0, 1].map(|k| paint(&mut m, definitions[k], ["Top", "Side"][k]));
        scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 1.0);
        assert_stored(&m, parts[0], 1.0, 0.5);
        assert_stored(&m, parts[1], 0.5, 1.0);
        for k in 0..2 {
            assert_eq!(def_of(&m, parts[k]), definitions[k], "{order:?}");
            assert_eq!(painted(&m, parts[k]), Some(paints[k]), "{order:?}");
        }
    }
}

/// 1 m becomes 2 m, 2 m becomes 4 m and 4 m becomes 1 m.
#[test]
fn three_boards_in_a_ring_keep_what_is_theirs() {
    for order in orders(3) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(3.0, Along::Z)),
            place(&mut m, &board(b, 4.0), lay(5.0, Along::Y)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        let paints = [0, 1, 2].map(|k| paint(&mut m, definitions[k], ["R", "G", "B"][k]));
        scale(&mut m, &pick(&parts, &order), 2.0, 0.25, 2.0);
        for k in 0..3 {
            assert_stored(&m, parts[k], [2.0, 4.0, 1.0][k], 0.0);
            assert_eq!(def_of(&m, parts[k]), definitions[k], "{order:?}");
            assert_eq!(painted(&m, parts[k]), Some(paints[k]), "{order:?}");
        }
    }
}

// -- copies --------------------------------------------------------------------------------

#[test]
fn copies_that_swap_together_stay_copies() {
    for order in orders(4) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 1.0), lay(2.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(4.0, Along::Y)),
            place(&mut m, &board(b, 2.0), lay(6.0, Along::Y)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        let red = paint(&mut m, definitions[0], "R");
        let blue = paint(&mut m, definitions[2], "B");
        scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 1.0);
        assert_eq!(parts.map(|i| def_of(&m, i)), definitions, "{order:?}");
        assert_eq!(painted(&m, parts[1]), Some(red));
        assert_eq!(painted(&m, parts[3]), Some(blue));
    }
}

/// One copy takes part in the swap, the other goes to a size of its own.
#[test]
fn a_copy_scaled_another_way_leaves_the_swap_alone() {
    for order in orders(3) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(4.0, Along::Y)),
            place(&mut m, &board(b, 1.0), lay(2.0, Along::Z)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        let red = paint(&mut m, definitions[0], "R");
        let blue = paint(&mut m, definitions[1], "B");
        scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 3.0);
        assert_stored(&m, parts[2], 3.0, 0.0);
        assert_eq!(def_of(&m, parts[0]), definitions[0], "{order:?}");
        assert_eq!(def_of(&m, parts[1]), definitions[1], "{order:?}");
        let paints = parts.map(|i| painted(&m, i));
        assert_eq!(paints, [Some(red), Some(blue), Some(red)], "{order:?}");
    }
}

/// The 2 m definition stays in use, so it is the one for 2 m: the 1 m board joins it, and the
/// 2 m board gets a definition of its own with its own paint. A selected copy that the scale
/// doesn't change counts the same as one that isn't selected.
#[test]
fn a_copy_that_stays_keeps_its_definition_for_that_size() {
    for selected in [false, true] {
        for order in orders(if selected { 3 } else { 2 }) {
            let (mut m, b, _) = setup();
            let parts = [
                place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
                place(&mut m, &board(b, 2.0), lay(4.0, Along::Y)),
                place(&mut m, &board(b, 2.0), lay(6.0, Along::Z)),
            ];
            let definitions = parts.map(|i| def_of(&m, i));
            paint(&mut m, definitions[0], "R");
            let blue = paint(&mut m, definitions[1], "B");
            scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 1.0);
            assert_eq!(def_of(&m, parts[2]), definitions[2], "{order:?}");
            assert_eq!(def_of(&m, parts[0]), definitions[2], "{order:?}");
            assert_stored(&m, parts[1], 1.0, 0.0);
            assert_eq!(painted(&m, parts[1]), Some(blue), "{order:?}");
            assert!(m.definition(definitions[0]).is_none());
        }
    }
}

#[test]
fn when_both_sizes_stay_in_use_each_part_joins_the_other_definition() {
    for order in orders(2) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(4.0, Along::Y)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        for (k, length) in [1.0, 2.0].into_iter().enumerate() {
            paint(&mut m, definitions[k], ["R", "B"][k]);
            place(&mut m, &board(b, length), lay(8.0, Along::Z));
        }
        scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 1.0);
        assert_eq!(def_of(&m, parts[0]), definitions[1], "{order:?}");
        assert_eq!(def_of(&m, parts[1]), definitions[0], "{order:?}");
        assert_eq!(m.board_definitions().count(), 2);
    }
}

/// A third board comes to 2 m from outside the swap: the swapping ones keep theirs, it joins.
#[test]
fn a_part_from_outside_the_ring_joins_it() {
    for order in orders(3) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(4.0, Along::Y)),
            place(&mut m, &board(b, 4.0), lay(6.0, Along::Z)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        for (k, &d) in definitions.iter().enumerate() {
            paint(&mut m, d, ["R", "G", "B"][k]);
        }
        scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 0.5);
        assert_eq!(def_of(&m, parts[0]), definitions[0], "{order:?}");
        assert_eq!(def_of(&m, parts[1]), definitions[1], "{order:?}");
        assert_eq!(def_of(&m, parts[2]), definitions[0], "{order:?}");
        assert!(m.definition(definitions[2]).is_none());
    }
}

// -- lines drawn on a part -------------------------------------------------------------------

/// A board with lines on it gets a clean definition, as with any new length; the other one
/// keeps what is its own.
#[test]
fn a_board_with_lines_on_it_gets_a_clean_definition() {
    for order in orders(2) {
        for lined in [vec![0], vec![1], vec![0, 1]] {
            let (mut m, b, _) = setup();
            let parts = [
                place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
                place(&mut m, &board(b, 2.0), lay(4.0, Along::Y)),
            ];
            let definitions = parts.map(|i| def_of(&m, i));
            let paints = [0, 1].map(|k| paint(&mut m, definitions[k], ["R", "B"][k]));
            for &k in &lined {
                draw_on(&mut m, definitions[k]);
            }
            scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 1.0);
            for k in 0..2 {
                assert_stored(&m, parts[k], [2.0, 1.0][k], 0.0);
                assert_eq!(vertices(&m, parts[k]), 8);
                if lined.contains(&k) {
                    assert!(m.definition(definitions[k]).is_none());
                    assert!(!definitions.contains(&def_of(&m, parts[k])));
                    assert_eq!(painted(&m, parts[k]), None, "{order:?} {lined:?}");
                } else {
                    assert_eq!(def_of(&m, parts[k]), definitions[k]);
                    assert_eq!(painted(&m, parts[k]), Some(paints[k]));
                }
            }
        }
    }
}

/// A definition that holds a guide can't be removed. It loses its values instead, so that no
/// two definitions have the same ones.
#[test]
fn a_definition_left_behind_with_a_guide_turns_freeform() {
    for order in orders(2) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(4.0, Along::Y)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        let red = paint(&mut m, definitions[0], "R");
        draw_on(&mut m, definitions[1]);
        let guide = Guide::Point(DVec3::new(0.5, 0.0, 0.0));
        let body = BodyId::Definition(definitions[1]);
        m.add_guide(body, guide, &mut ModelEdit::new()).unwrap();
        scale(&mut m, &pick(&parts, &order), 2.0, 0.5, 1.0);
        assert_eq!(def_of(&m, parts[0]), definitions[0], "{order:?}");
        assert_eq!(painted(&m, parts[0]), Some(red));
        assert_eq!(vertices(&m, parts[1]), 8);
        assert!(m.definition(definitions[1]).is_some());
        assert_eq!(m.board_params(definitions[1]), None);
        assert!(m.instances_of(definitions[1]).is_empty());
    }
}

/// The same without a ring: the board that comes to that size doesn't join what was left behind.
#[test]
fn a_part_never_joins_a_definition_that_was_left_behind() {
    for order in orders(2) {
        let (mut m, b, _) = setup();
        let parts = [
            place(&mut m, &board(b, 1.0), lay(0.0, Along::X)),
            place(&mut m, &board(b, 2.0), lay(4.0, Along::X)),
        ];
        let definitions = parts.map(|i| def_of(&m, i));
        let red = paint(&mut m, definitions[0], "R");
        draw_on(&mut m, definitions[1]);
        let guide = Guide::Point(DVec3::new(0.5, 0.0, 0.0));
        let body = BodyId::Definition(definitions[1]);
        m.add_guide(body, guide, &mut ModelEdit::new()).unwrap();
        scale(&mut m, &pick(&parts, &order), 2.0, 1.0, 1.0);
        assert_eq!(def_of(&m, parts[0]), definitions[0], "{order:?}");
        assert_eq!(painted(&m, parts[0]), Some(red));
        assert_eq!(m.board_params(definitions[1]), None);
    }
}

// -- any mix of sizes ------------------------------------------------------------------------

const LENGTHS: [f64; 4] = [1.0, 1.5, 2.0, 3.0];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Boards of a few lengths, each resized to one of the same lengths, in any order.
    #[test]
    fn any_exchange_of_lengths_keeps_paint_and_definitions(
        boards in proptest::collection::vec((0usize..4, 0usize..4), 2..8),
        keys in proptest::collection::vec(any::<u32>(), 8),
        lined in proptest::collection::vec(prop::bool::weighted(0.2), 4),
    ) {
        let (mut m, b, _) = setup();
        let parts: Vec<InstanceId> = boards
            .iter()
            .enumerate()
            .map(|(k, &(from, _))| {
                place(&mut m, &board(b, LENGTHS[from]), lay(k as f64, Along::Y))
            })
            .collect();
        let old: Vec<DefinitionId> = parts.iter().map(|&i| def_of(&m, i)).collect();
        let used: BTreeSet<usize> = boards.iter().map(|&(from, _)| from).collect();
        for &from in &used {
            let d = old[boards.iter().position(|b| b.0 == from).unwrap()];
            paint(&mut m, d, &format!("P{from}"));
            if lined[from] {
                draw_on(&mut m, d);
            }
        }
        // What a part carries to its new size: its paint, unless lines were drawn on it.
        let carried: Vec<Option<MaterialId>> = boards
            .iter()
            .zip(&parts)
            .map(|(&(from, _), &i)| painted(&m, i).filter(|_| !lined[from]))
            .collect();

        let mut order: Vec<usize> = (0..parts.len()).collect();
        order.sort_by_key(|&k| keys[k]);
        let resizes: Vec<(InstanceId, PartResize)> = order
            .iter()
            .map(|&k| {
                let change = LENGTHS[boards[k].1] - LENGTHS[boards[k].0];
                (parts[k], PartResize::new(PartAxis::Length, Hold::Start, change))
            })
            .collect();
        let before = m.clone();
        let mut log = ModelEdit::new();
        m.resize_parts(&resizes, &mut log).unwrap();
        assert_sound(&m);

        for (k, &(from, to)) in boards.iter().enumerate() {
            let now = def_of(&m, parts[k]);
            prop_assert!((stored(&m, parts[k]).0 - LENGTHS[to]).abs() <= 1e-9);
            if let Some(stays) = boards.iter().position(|&(f, t)| f == to && t == to) {
                // A part that isn't resized keeps the definition for its length.
                prop_assert_eq!(now, old[stays]);
                continue;
            }
            let sources: Vec<usize> = (0..boards.len()).filter(|&j| boards[j].1 == to).collect();
            prop_assert!(sources.iter().any(|&j| carried[j] == painted(&m, parts[k])));
            prop_assert_eq!(vertices(&m, parts[k]), 8);
            let alone = sources.iter().all(|&j| boards[j].0 == from);
            let together = boards.iter().all(|&(f, t)| f != from || t == to);
            if alone && together && !lined[from] {
                prop_assert_eq!(now, old[k]);
            }
        }

        let after = m.clone();
        m.apply_edit(&log.inverse()).unwrap();
        prop_assert_eq!(&m, &before);
        m.apply_edit(&log).unwrap();
        prop_assert_eq!(&m, &after);
    }
}
