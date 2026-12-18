// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Boards and panels follow a change to their stock item's sizes
//! (`docs/specs/m14-board-restock.md`): values cut down to fit, boxes regenerated in place,
//! definitions that come to match merged, freeform parts untouched, one undo step.

mod cutlist_common;

use drydock_kernel::board::*;
use drydock_kernel::cutlist::{CutRow, Scope, cut_list};
use drydock_kernel::format::{from_text, to_text};
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use drydock_kernel::topology::{EdgeId, FaceId, Record, VertexId};
use glam::{DMat4, DVec3};

const T: f64 = 0.0381;
const W: f64 = 0.0889;
const PLY_T: f64 = 0.018;
const SHEET_L: f64 = 2.4384;
const SHEET_W: f64 = 1.2192;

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
        .add_stock_item(
            StockItem::sheet("Birch ply", PLY_T, SHEET_L, SHEET_W),
            &mut e,
        )
        .unwrap();
    (m, b, s)
}

fn board(stock: StockId, length: f64) -> PartParams {
    BoardParams::new(stock, length).into()
}

fn ripped(stock: StockId, length: f64, rip: Option<f64>, planed: Option<f64>) -> PartParams {
    let mut p = BoardParams::new(stock, length);
    p.rip = rip;
    p.planed = planed;
    p.into()
}

fn panel(stock: StockId, length: f64, width: f64) -> PartParams {
    PanelParams::new(stock, length, width).into()
}

fn add_root(m: &mut Model, p: &PartParams) -> InstanceId {
    m.add_board(BodyId::Root, p, DMat4::IDENTITY, &mut ModelEdit::new())
        .unwrap()
}

fn def_of(m: &Model, i: InstanceId) -> DefinitionId {
    m.root().instance(i).unwrap().definition
}

/// The board item with a new thickness and width (no listed lengths).
fn board_item(m: &Model, b: StockId, thickness: f64, width: f64) -> StockItem {
    let mut item = m.stock_item(b).unwrap().clone();
    item.thickness = thickness;
    item.kind = StockKind::Board {
        width,
        lengths: vec![],
    };
    item
}

/// The sheet item with a new thickness, length and width.
fn sheet_item(m: &Model, s: StockId, thickness: f64, length: f64, width: f64) -> StockItem {
    let mut item = m.stock_item(s).unwrap().clone();
    item.thickness = thickness;
    item.kind = StockKind::Sheet { length, width };
    item
}

fn restock(m: &mut Model, id: StockId, item: &StockItem) -> ModelEdit {
    let mut log = ModelEdit::new();
    m.set_stock_item(id, item.clone(), &mut log).unwrap();
    assert_eq!(m.stock_item(id), Some(item));
    log
}

/// The definition's vertices, ascending id.
fn vertices(m: &Model, d: DefinitionId) -> Vec<(VertexId, DVec3)> {
    m.body(BodyId::Definition(d))
        .unwrap()
        .geometry()
        .vertices()
        .map(|(id, vertex)| (id, vertex.position))
        .collect()
}

fn ids(m: &Model, d: DefinitionId) -> (Vec<VertexId>, Vec<EdgeId>, Vec<FaceId>) {
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    (
        g.vertices().map(|(id, _)| id).collect(),
        g.edges().map(|(id, _)| id).collect(),
        g.faces().map(|(id, _)| id).collect(),
    )
}

/// The definition holds its values' box: 8 vertices whose positions, in ascending id, are
/// `board_corners` of the values, 12 edges, 6 faces, a clean solid; and `size` is the box.
fn assert_box(m: &Model, d: DefinitionId, size: DVec3) {
    let params = m.board_params(d).expect("a board definition").clone();
    let got = m.board_size(&params).unwrap();
    assert!(
        (got - size).abs().max_element() <= 1e-12,
        "size {got:?}, want {size:?}"
    );
    let ends = match &params {
        PartParams::Board(p) => p.ends,
        PartParams::Panel(_) => [EndCut::SQUARE; 2],
    };
    let corners = board_corners(size, &ends);
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    assert_eq!(
        (g.vertex_count(), g.edge_count(), g.face_count()),
        (8, 12, 6)
    );
    for ((_, p), want) in vertices(m, d).iter().zip(corners) {
        assert!(
            (*p - want).abs().max_element() <= 1e-12,
            "vertex {p:?}, want {want:?}"
        );
    }
    let report = check_body(m, BodyId::Definition(d)).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert!(report.volume.unwrap() > 0.0);
    assert!(m.validate().is_empty(), "{:?}", m.validate());
}

/// No two board definitions have matching values.
fn assert_no_matches(m: &Model) {
    let boards: Vec<(DefinitionId, PartParams)> =
        m.board_definitions().map(|(d, p)| (d, p.clone())).collect();
    for (k, (d, p)) in boards.iter().enumerate() {
        for (e, q) in &boards[k + 1..] {
            assert!(!params_match(p, q), "{d:?} and {e:?} match");
        }
    }
}

fn row(rows: &[CutRow], size: DVec3) -> &CutRow {
    rows.iter()
        .find(|row| (row.size - size).abs().max_element() < 1e-9)
        .unwrap_or_else(|| panic!("no row of {size:?} in {rows:?}"))
}

/// Records of the log that touch the definition: its geometry or its stock records.
fn touches(log: &ModelEdit, d: DefinitionId) -> bool {
    log.records.iter().any(|r| match r {
        ModelRecord::Geometry(body, _) => *body == BodyId::Definition(d),
        ModelRecord::Stock(StockRecord::SetBoard { definition, .. })
        | ModelRecord::Stock(StockRecord::SetMadeFrom { definition, .. }) => *definition == d,
        _ => false,
    })
}

// ---- restock_params ----

#[test]
fn restock_params_drops_rip_and_planed_values_that_no_longer_fit() {
    let b = StockId(0);
    let narrow = StockItem::board("2x4", 0.03, 0.07);
    assert_eq!(
        restock_params(&ripped(b, 1.0, Some(0.08), Some(0.035)), &narrow),
        ripped(b, 1.0, None, None)
    );
    assert_eq!(
        restock_params(&ripped(b, 1.0, Some(0.08), Some(0.025)), &narrow),
        ripped(b, 1.0, None, Some(0.025))
    );
    assert_eq!(
        restock_params(&ripped(b, 1.0, Some(0.06), Some(0.035)), &narrow),
        ripped(b, 1.0, Some(0.06), None)
    );
    // Values that still fit, or fit within the tolerance, stay exactly as given.
    for p in [
        ripped(b, 1.0, Some(0.06), Some(0.025)),
        ripped(b, 1.0, Some(0.07), Some(0.03)),
        ripped(
            b,
            1.0,
            Some(0.07 + LINEAR_TOL * 0.5),
            Some(0.03 + LINEAR_TOL * 0.5),
        ),
        board(b, 9.0),
    ] {
        assert_eq!(restock_params(&p, &narrow), p);
    }
    // Over the tolerance is cut.
    assert_eq!(
        restock_params(
            &ripped(b, 1.0, Some(0.07 + LINEAR_TOL * 2.0), None),
            &narrow
        ),
        board(b, 1.0)
    );
    // The length and the end cuts never change.
    let mut q = BoardParams::new(b, 0.5);
    q.rip = Some(0.08);
    q.ends = [EndCut::new(30.0, 0.0), EndCut::new(0.0, -15.0)];
    let mut want = q.clone();
    want.rip = None;
    assert_eq!(restock_params(&q.into(), &narrow), PartParams::from(want));
    // Values of the wrong kind come back unchanged.
    let sheet = StockItem::sheet("Ply", 0.01, 0.05, 0.05);
    let p = ripped(b, 1.0, Some(0.08), Some(0.035));
    assert_eq!(restock_params(&p, &sheet), p);
}

#[test]
fn restock_params_cuts_panels_down_to_the_sheet() {
    let s = StockId(1);
    let small = StockItem::sheet("Ply", 0.012, 1.8, 1.0);
    assert_eq!(
        restock_params(&panel(s, 2.0, 0.5), &small),
        panel(s, 1.8, 0.5)
    );
    assert_eq!(
        restock_params(&panel(s, 2.0, 1.2), &small),
        panel(s, 1.8, 1.0)
    );
    // Never swapped, even when swapping would fit.
    assert_eq!(
        restock_params(&panel(s, 0.9, 1.2), &small),
        panel(s, 0.9, 1.0)
    );
    for p in [
        panel(s, 0.6, 0.4),
        panel(s, 1.8, 1.0),
        panel(s, 1.8 + LINEAR_TOL * 0.5, 1.0 + LINEAR_TOL * 0.5),
    ] {
        assert_eq!(restock_params(&p, &small), p);
    }
    let lumber = StockItem::board("2x4", 0.01, 0.01);
    assert_eq!(
        restock_params(&panel(s, 2.0, 1.2), &lumber),
        panel(s, 2.0, 1.2)
    );
}

// ---- following the stock ----

#[test]
fn boards_follow_a_thicker_and_wider_board_item() {
    let (mut m, b, s) = setup();
    let i1 = add_root(&mut m, &board(b, 1.2));
    let i2 = add_root(&mut m, &board(b, 1.2));
    let i3 = add_root(&mut m, &ripped(b, 0.8, Some(0.05), None));
    let i4 = add_root(&mut m, &ripped(b, 1.0, None, Some(0.03)));
    let ip = add_root(&mut m, &panel(s, 0.6, 0.4));
    let shared = def_of(&m, i1);
    assert_eq!(def_of(&m, i2), shared);
    let (d3, d4, dp) = (def_of(&m, i3), def_of(&m, i4), def_of(&m, ip));
    // The shared board also sits inside another definition.
    let outer = cutlist_common::definition(&mut m, "Frame", false);
    let nested = cutlist_common::place(
        &mut m,
        BodyId::Definition(outer),
        shared,
        DMat4::IDENTITY,
        "rail",
        None,
    );
    let root_before: Vec<(InstanceId, Instance)> = m
        .root()
        .instances()
        .map(|(id, i)| (id, i.clone()))
        .collect();
    let panel_before = vertices(&m, dp);

    let mut item = board_item(&m, b, 0.045, 0.1);
    item.kind = StockKind::Board {
        width: 0.1,
        lengths: vec![2.4384],
    };
    let log = restock(&mut m, b, &item);

    // The same definitions, instances and values; the boxes follow.
    let root_after: Vec<(InstanceId, Instance)> = m
        .root()
        .instances()
        .map(|(id, i)| (id, i.clone()))
        .collect();
    assert_eq!(root_after, root_before);
    assert_eq!(
        m.body(BodyId::Definition(outer))
            .unwrap()
            .instance(nested)
            .unwrap()
            .definition,
        shared
    );
    assert_eq!(m.board_params(shared), Some(&board(b, 1.2)));
    assert_eq!(m.board_params(d3), Some(&ripped(b, 0.8, Some(0.05), None)));
    assert_eq!(m.board_params(d4), Some(&ripped(b, 1.0, None, Some(0.03))));
    assert_box(&m, shared, v(1.2, 0.1, 0.045));
    assert_box(&m, d3, v(0.8, 0.05, 0.045));
    assert_box(&m, d4, v(1.0, 0.1, 0.03));
    assert_eq!(m.board_definitions().count(), 4);
    // The panel's item didn't change: nothing touched it.
    assert_eq!(vertices(&m, dp), panel_before);
    assert!(!touches(&log, dp));

    let rows = cut_list(&m, &Scope::Model);
    for size in [v(1.2, 0.1, 0.045), v(0.8, 0.05, 0.045), v(1.0, 0.1, 0.03)] {
        let r = row(&rows, size);
        assert_eq!((r.stock, r.oversize), (Some(b), false), "{r:?}");
    }
}

#[test]
fn a_regenerated_box_keeps_its_ids_and_face_paint() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    let body = BodyId::Definition(d);
    let top = ids(&m, d).2[1];
    let oak = cutlist_common::material(&mut m, "Oak");
    cutlist_common::paint_front(&mut m, body, top, Some(oak));
    let before = ids(&m, d);
    let item = board_item(&m, b, 0.05, W);
    restock(&mut m, b, &item);
    assert_eq!(ids(&m, d), before);
    assert_eq!(m.body(body).unwrap().face_materials(top).front, Some(oak));
    assert_box(&m, d, v(1.0, W, 0.05));
}

#[test]
fn only_vertices_that_move_get_records() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let j = add_root(&mut m, &ripped(b, 0.5, Some(0.05), Some(0.03)));
    let (d, e) = (def_of(&m, i), def_of(&m, j));
    let old = m.stock_item(b).unwrap().clone();
    let item = board_item(&m, b, 0.05, W);
    let log = restock(&mut m, b, &item);
    // The item first, then the four top corners of the full board, ascending id. The ripped
    // and planed board doesn't change.
    assert_eq!(
        log.records[0],
        ModelRecord::Stock(StockRecord::SetStock {
            id: b,
            from: old,
            to: item.clone()
        })
    );
    let top: Vec<VertexId> = vertices(&m, d)[4..].iter().map(|(id, _)| *id).collect();
    let moves: Vec<(VertexId, DVec3, DVec3)> = log.records[1..]
        .iter()
        .map(|r| match r {
            ModelRecord::Geometry(body, Record::MoveVertex { id, from, to }) => {
                assert_eq!(*body, BodyId::Definition(d));
                (*id, *from, *to)
            }
            other => panic!("unexpected record {other:?}"),
        })
        .collect();
    assert_eq!(moves.iter().map(|m| m.0).collect::<Vec<_>>(), top);
    for (_, from, to) in &moves {
        assert_eq!((from.x, from.y, from.z), (to.x, to.y, T));
        assert_eq!(to.z, 0.05);
    }
    assert!(!touches(&log, e));
    assert_box(&m, e, v(0.5, 0.05, 0.03));

    // A change no box follows is the one `SetStock`.
    let (mut m, b, _) = setup();
    add_root(&mut m, &ripped(b, 0.5, Some(0.05), Some(0.03)));
    let item = board_item(&m, b, 0.05, 0.1);
    let log = restock(&mut m, b, &item);
    assert_eq!(log.records.len(), 1);
    assert!(matches!(
        log.records[0],
        ModelRecord::Stock(StockRecord::SetStock { .. })
    ));
}

#[test]
fn a_cut_down_board_goes_through_no_values_around_the_item() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &ripped(b, 1.0, Some(0.08), None));
    let d = def_of(&m, i);
    let old = m.stock_item(b).unwrap().clone();
    let item = board_item(&m, b, T, 0.07);
    let log = restock(&mut m, b, &item);
    let first: Vec<ModelRecord> = log.records[..3].to_vec();
    assert_eq!(
        first,
        vec![
            ModelRecord::Stock(StockRecord::SetBoard {
                definition: d,
                from: Some(ripped(b, 1.0, Some(0.08), None)),
                to: None,
            }),
            ModelRecord::Stock(StockRecord::SetStock {
                id: b,
                from: old,
                to: item.clone(),
            }),
            ModelRecord::Stock(StockRecord::SetBoard {
                definition: d,
                from: None,
                to: Some(board(b, 1.0)),
            }),
        ]
    );
    // Then only the box's corners move.
    assert!(log.records[3..].iter().all(|r| matches!(
        r,
        ModelRecord::Geometry(body, Record::MoveVertex { .. }) if *body == BodyId::Definition(d)
    )));
    assert_eq!(log.records.len(), 3 + 4);
    assert_eq!(def_of(&m, i), d);
    assert_eq!(m.board_params(d), Some(&board(b, 1.0)));
    assert_box(&m, d, v(1.0, 0.07, T));
}

#[test]
fn panels_follow_the_sheet_thickness_and_are_cut_to_a_smaller_sheet() {
    let (mut m, _, s) = setup();
    let big = add_root(&mut m, &panel(s, 2.0, 1.0));
    let small = add_root(&mut m, &panel(s, 0.6, 0.4));
    let (db, ds) = (def_of(&m, big), def_of(&m, small));
    let item = sheet_item(&m, s, 0.012, 1.8, SHEET_W);
    restock(&mut m, s, &item);
    assert_eq!((def_of(&m, big), def_of(&m, small)), (db, ds));
    assert_eq!(m.board_params(db), Some(&panel(s, 1.8, 1.0)));
    assert_eq!(m.board_params(ds), Some(&panel(s, 0.6, 0.4)));
    assert_box(&m, db, v(1.8, 1.0, 0.012));
    assert_box(&m, ds, v(0.6, 0.4, 0.012));
    let rows = cut_list(&m, &Scope::Model);
    for size in [v(1.8, 1.0, 0.012), v(0.6, 0.4, 0.012)] {
        let r = row(&rows, size);
        assert_eq!((r.stock, r.oversize), (Some(s), false), "{r:?}");
    }

    // A bigger, thicker sheet: the values stay, the thickness follows.
    let item = sheet_item(&m, s, 0.025, 3.0, 1.5);
    restock(&mut m, s, &item);
    assert_eq!(m.board_params(db), Some(&panel(s, 1.8, 1.0)));
    assert_box(&m, db, v(1.8, 1.0, 0.025));
    assert_box(&m, ds, v(0.6, 0.4, 0.025));
}

// ---- merging ----

#[test]
fn definitions_that_come_to_match_are_merged_into_the_lowest_id() {
    let (mut m, b, _) = setup();
    let full = add_root(&mut m, &board(b, 1.0));
    let at = DMat4::from_translation(v(0.0, 1.0, 0.0));
    let r1 = m
        .add_board(
            BodyId::Root,
            &ripped(b, 1.0, Some(0.08), None),
            at,
            &mut ModelEdit::new(),
        )
        .unwrap();
    let (d1, d2) = (def_of(&m, full), def_of(&m, r1));
    assert!(d1 < d2);
    let oak = cutlist_common::material(&mut m, "Oak");
    let at2 = DMat4::from_translation(v(0.0, 2.0, 0.0));
    let r2 = cutlist_common::place(&mut m, BodyId::Root, d2, at2, "rail", Some(oak));
    let outer = cutlist_common::definition(&mut m, "Frame", false);
    let r3 = cutlist_common::place(
        &mut m,
        BodyId::Definition(outer),
        d2,
        DMat4::IDENTITY,
        "",
        None,
    );
    // Cut down too, but it matches nothing.
    let long = add_root(&mut m, &ripped(b, 2.0, Some(0.08), None));
    let d3 = def_of(&m, long);

    let item = board_item(&m, b, T, 0.07);
    restock(&mut m, b, &item);

    // d2 is gone; its instances point at d1 and keep the rest.
    assert!(m.definition(d2).is_none());
    assert!(m.board_params(d2).is_none());
    assert_eq!(m.made_from(d2), None);
    let i = m.root().instance(r1).unwrap();
    assert_eq!((i.definition, i.transform), (d1, at));
    let i = m.root().instance(r2).unwrap();
    assert_eq!(
        (i.definition, i.transform, i.name.as_str(), i.material),
        (d1, at2, "rail", Some(oak))
    );
    assert_eq!(
        m.body(BodyId::Definition(outer))
            .unwrap()
            .instance(r3)
            .unwrap()
            .definition,
        d1
    );
    assert_eq!(m.instances_of(d1).len(), 4);
    assert_eq!(m.board_params(d1), Some(&board(b, 1.0)));
    assert_eq!(m.board_params(d3), Some(&board(b, 2.0)));
    assert_box(&m, d1, v(1.0, 0.07, T));
    assert_box(&m, d3, v(2.0, 0.07, T));
    assert_eq!(m.board_definitions().count(), 2);
    assert_no_matches(&m);
    // The three in the root body count as the one board (the named one has its own row).
    let rows = cut_list(&m, &Scope::Model);
    let count: usize = rows
        .iter()
        .filter(|row| (row.size - v(1.0, 0.07, T)).abs().max_element() < 1e-9)
        .map(|row| row.quantity)
        .sum();
    assert_eq!(count, 3);
}

#[test]
fn the_lowest_id_stays_even_when_it_was_cut_down() {
    let (mut m, b, s) = setup();
    let r = add_root(&mut m, &ripped(b, 1.0, Some(0.08), None));
    let f = add_root(&mut m, &board(b, 1.0));
    let (d1, d2) = (def_of(&m, r), def_of(&m, f));
    assert!(d1 < d2);
    // Two panels that come to match.
    let p1 = add_root(&mut m, &panel(s, 2.0, 1.0));
    let p2 = add_root(&mut m, &panel(s, 1.8, 1.0));
    let (e1, e2) = (def_of(&m, p1), def_of(&m, p2));

    let item = board_item(&m, b, T, 0.07);
    restock(&mut m, b, &item);
    assert_eq!((def_of(&m, r), def_of(&m, f)), (d1, d1));
    assert!(m.definition(d2).is_none());
    assert_eq!(m.board_params(d1), Some(&board(b, 1.0)));
    assert_box(&m, d1, v(1.0, 0.07, T));

    let item = sheet_item(&m, s, PLY_T, 1.8, SHEET_W);
    restock(&mut m, s, &item);
    assert_eq!((def_of(&m, p1), def_of(&m, p2)), (e1, e1));
    assert!(m.definition(e2).is_none());
    assert_eq!(m.board_params(e1), Some(&panel(s, 1.8, 1.0)));
    assert_box(&m, e1, v(1.8, 1.0, PLY_T));
    assert_no_matches(&m);
}

#[test]
fn a_merged_definition_that_holds_guides_turns_freeform_instead() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let j = add_root(&mut m, &ripped(b, 1.0, Some(0.08), None));
    let (d1, d2) = (def_of(&m, i), def_of(&m, j));
    cutlist_common::guide_point_in(&mut m, BodyId::Definition(d2), v(0.5, 0.0, 0.0));
    let old_box = vertices(&m, d2);
    let item = board_item(&m, b, T, 0.07);
    restock(&mut m, b, &item);
    assert_eq!(def_of(&m, j), d1);
    assert!(m.definition(d2).is_some());
    assert!(!m.is_parametric(d2));
    assert_eq!(m.made_from(d2), Some(b));
    // Not regenerated: it keeps the box it had.
    assert_eq!(vertices(&m, d2), old_box);
    assert_box(&m, d1, v(1.0, 0.07, T));
    assert_no_matches(&m);
}

// ---- undo ----

#[test]
fn restocking_is_one_undo_step() {
    let (mut m, b, s) = setup();
    add_root(&mut m, &board(b, 1.2));
    add_root(&mut m, &board(b, 1.2));
    add_root(&mut m, &ripped(b, 0.8, Some(0.08), None));
    add_root(&mut m, &ripped(b, 0.8, None, None));
    add_root(&mut m, &panel(s, 2.0, 1.0));
    let loose = add_root(&mut m, &board(b, 0.5));
    let d = def_of(&m, loose);
    m.turn_freeform(d, &mut ModelEdit::new()).unwrap();
    let before = m.clone();
    let mut undo = UndoStack::new();

    // Thinner and narrower: the 0.08 rip is cut down and merges with the full 0.8 board.
    let item = board_item(&m, b, 0.03, 0.07);
    let log = restock(&mut m, b, &item);
    undo.push("Edit Stock", log);
    let after_board = m.clone();
    let item = sheet_item(&m, s, 0.012, 1.8, SHEET_W);
    let log = restock(&mut m, s, &item);
    undo.push("Edit Stock", log);
    let after_sheet = m.clone();

    undo.undo(&mut m).unwrap();
    assert_eq!(m, after_board);
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
    undo.redo(&mut m).unwrap();
    assert_eq!(m, after_board);
    undo.redo(&mut m).unwrap();
    assert_eq!(m, after_sheet);
}

#[test]
fn undo_restores_a_cut_down_mitered_board() {
    // With the old 0.14 width and no rip, this board's 45° cut would run past its other end:
    // undo must put the old item back before the old values.
    let (mut m, b, _) = setup();
    let item = board_item(&m, b, T, 0.14);
    restock(&mut m, b, &item);
    let mut p = BoardParams::new(b, 0.12);
    p.rip = Some(0.10);
    p.ends[1] = EndCut::new(45.0, 0.0);
    let i = add_root(&mut m, &p.clone().into());
    let d = def_of(&m, i);
    let before = m.clone();

    let narrow = board_item(&m, b, T, 0.08);
    let log = restock(&mut m, b, &narrow);
    let mut want = p.clone();
    want.rip = None;
    assert_eq!(m.board_params(d), Some(&PartParams::from(want)));
    assert_box(&m, d, v(0.12, 0.08, T));
    let after = m.clone();

    let mut undo = UndoStack::new();
    undo.push("Edit Stock", log);
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
    undo.redo(&mut m).unwrap();
    assert_eq!(m, after);
}

// ---- refusals ----

#[test]
fn end_cuts_that_would_meet_refuse_the_change() {
    let (mut m, b, _) = setup();
    let mut p = BoardParams::new(b, 0.1);
    p.ends[0] = EndCut::new(45.0, 0.0);
    add_root(&mut m, &p.into());
    let mut q = BoardParams::new(b, 0.05);
    q.ends[1] = EndCut::new(0.0, 45.0);
    add_root(&mut m, &q.into());
    let before = m.clone();
    for item in [board_item(&m, b, T, 0.12), board_item(&m, b, 0.06, W)] {
        let mut log = ModelEdit::new();
        assert_eq!(
            m.set_stock_item(b, item.clone(), &mut log),
            Err(ModelError::BadBoard),
            "{item:?}"
        );
        assert_eq!(m, before);
        assert!(log.is_empty());
    }

    // A rip keeps a mitered board narrow enough.
    let (mut m, b, _) = setup();
    let mut p = BoardParams::new(b, 0.1);
    p.rip = Some(0.05);
    p.ends[0] = EndCut::new(45.0, 0.0);
    let i = add_root(&mut m, &p.into());
    let item = board_item(&m, b, T, 0.12);
    restock(&mut m, b, &item);
    assert_box(&m, def_of(&m, i), v(0.1, 0.05, T));
}

#[test]
fn bad_items_and_kind_changes_are_refused_first() {
    let (mut m, b, s) = setup();
    add_root(&mut m, &board(b, 1.0));
    add_root(&mut m, &panel(s, 1.0, 0.5));
    let before = m.clone();
    let mut bad = sheet_item(&m, s, 0.012, 1.0, 1.0);
    bad.kind = StockKind::Board {
        width: -1.0,
        lengths: vec![],
    };
    let mut as_board = sheet_item(&m, s, 0.012, 1.0, 1.0);
    as_board.kind = StockKind::Board {
        width: 0.1,
        lengths: vec![],
    };
    for (id, item, error) in [
        (
            StockId(9),
            board_item(&m, b, T, 0.1),
            ModelError::MissingStock(StockId(9)),
        ),
        (s, bad, ModelError::BadStockItem),
        (s, as_board, ModelError::StockInUse(s)),
    ] {
        let mut log = ModelEdit::new();
        assert_eq!(m.set_stock_item(id, item, &mut log), Err(error));
        assert_eq!(m, before);
        assert!(log.is_empty());
    }
    // Unchanged: nothing at all.
    let mut log = ModelEdit::new();
    let same = m.stock_item(b).unwrap().clone();
    m.set_stock_item(b, same, &mut log).unwrap();
    assert!(log.is_empty());
    assert_eq!(m, before);
}

#[test]
fn the_set_stock_record_checks_the_boards_but_not_the_geometry() {
    let (mut m, b, s) = setup();
    let mut p = BoardParams::new(b, 0.1);
    p.ends[0] = EndCut::new(45.0, 0.0);
    let i = add_root(&mut m, &p.into());
    let d = def_of(&m, i);
    add_root(&mut m, &panel(s, 2.0, 1.0));
    let old = m.stock_item(b).unwrap().clone();
    let old_sheet = m.stock_item(s).unwrap().clone();
    let wider_board = board_item(&m, b, T, 0.12);
    let shorter_sheet = sheet_item(&m, s, PLY_T, 1.8, SHEET_W);
    let refused = |m: &mut Model, record: StockRecord, error: ModelError| {
        let before = m.clone();
        assert_eq!(
            m.apply(&ModelRecord::Stock(record.clone())),
            Err(error),
            "{record:?}"
        );
        assert_eq!(*m, before, "{record:?}");
    };
    // The miter would meet on a wider board.
    refused(
        &mut m,
        StockRecord::SetStock {
            id: b,
            from: old.clone(),
            to: wider_board,
        },
        ModelError::BadBoard,
    );
    // The record doesn't cut panels down.
    refused(
        &mut m,
        StockRecord::SetStock {
            id: s,
            from: old_sheet,
            to: shorter_sheet,
        },
        ModelError::BadBoard,
    );
    // A kind change comes first, whatever else changes.
    let mut as_sheet = old.clone();
    as_sheet.thickness = 0.5;
    as_sheet.kind = StockKind::Sheet {
        length: 0.01,
        width: 0.01,
    };
    refused(
        &mut m,
        StockRecord::SetStock {
            id: b,
            from: old.clone(),
            to: as_sheet,
        },
        ModelError::StockInUse(b),
    );
    // A size the values fit is applied; the record leaves the box alone.
    let box_before = vertices(&m, d);
    let thicker = board_item(&m, b, 0.05, W);
    m.apply(&ModelRecord::Stock(StockRecord::SetStock {
        id: b,
        from: old,
        to: thicker.clone(),
    }))
    .unwrap();
    assert_eq!(m.stock_item(b), Some(&thicker));
    assert_eq!(vertices(&m, d), box_before);
    // Freeform parts don't count.
    m.turn_freeform(d, &mut ModelEdit::new()).unwrap();
    let wider = board_item(&m, b, 0.05, 0.12);
    m.apply(&ModelRecord::Stock(StockRecord::SetStock {
        id: b,
        from: thicker,
        to: wider,
    }))
    .unwrap();
}

// ---- freeform and reshaped parts ----

#[test]
fn a_reshaped_board_definition_is_turned_freeform_instead() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let j = add_root(&mut m, &board(b, 2.0));
    let (d, e) = (def_of(&m, i), def_of(&m, j));
    cutlist_common::polyline_in(
        &mut m,
        BodyId::Definition(d),
        &[v(0.2, 0.02, 0.1), v(0.3, 0.02, 0.1)],
    );
    let reshaped = vertices(&m, d);
    let item = board_item(&m, b, 0.05, W);
    let log = restock(&mut m, b, &item);
    assert_eq!(
        log.records[0],
        ModelRecord::Stock(StockRecord::SetBoard {
            definition: d,
            from: Some(board(b, 1.0)),
            to: None,
        })
    );
    assert!(!m.is_parametric(d));
    assert_eq!(m.made_from(d), Some(b));
    assert_eq!(vertices(&m, d), reshaped);
    assert_eq!(def_of(&m, i), d);
    assert_box(&m, e, v(2.0, W, 0.05));
}

#[test]
fn freeform_parts_keep_their_geometry_and_show_as_oversize() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let j = add_root(&mut m, &board(b, 0.5));
    let (d, e) = (def_of(&m, i), def_of(&m, j));
    m.turn_freeform(e, &mut ModelEdit::new()).unwrap();
    // A plain component made from the item.
    let (f, _) = cutlist_common::board(&mut m, "Shelf", v(0.6, W, T));
    cutlist_common::place_root(&mut m, f, DMat4::from_translation(v(0.0, 0.0, 1.0)));
    m.set_made_from(f, Some(b), &mut ModelEdit::new()).unwrap();
    let (ve, vf) = (vertices(&m, e), vertices(&m, f));

    let item = board_item(&m, b, 0.03, W);
    let log = restock(&mut m, b, &item);
    assert!(!touches(&log, e));
    assert!(!touches(&log, f));
    assert_eq!((vertices(&m, e), vertices(&m, f)), (ve, vf));
    assert_eq!((m.made_from(e), m.made_from(f)), (Some(b), Some(b)));
    assert_box(&m, d, v(1.0, W, 0.03));

    let rows = cut_list(&m, &Scope::Model);
    let r = row(&rows, v(1.0, W, 0.03));
    assert_eq!((r.stock, r.oversize), (Some(b), false));
    for size in [v(0.5, W, T), v(0.6, W, T)] {
        let r = row(&rows, size);
        assert_eq!((r.stock, r.oversize), (Some(b), true), "{r:?}");
    }
}

// ---- native file ----

#[test]
fn a_restocked_model_round_trips_through_the_native_file() {
    let (mut m, b, s) = setup();
    add_root(&mut m, &board(b, 1.0));
    add_root(&mut m, &board(b, 1.0));
    add_root(&mut m, &ripped(b, 1.0, Some(0.08), None));
    add_root(&mut m, &ripped(b, 0.6, Some(0.05), Some(0.03)));
    let mut p = BoardParams::new(b, 0.9);
    p.ends = [EndCut::new(45.0, 0.0), EndCut::new(-30.0, 10.0)];
    add_root(&mut m, &p.into());
    add_root(&mut m, &panel(s, 2.0, 1.0));
    add_root(&mut m, &panel(s, 0.6, 0.4));
    let board_change = board_item(&m, b, 0.03, 0.07);
    let sheet_change = sheet_item(&m, s, 0.012, 1.8, 0.9);
    restock(&mut m, b, &board_change);
    restock(&mut m, s, &sheet_change);

    let text = to_text(&m).unwrap();
    let mut back = from_text(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(to_text(&back).unwrap(), text);

    // A loaded model restocks exactly as the one in memory.
    let board_again = board_item(&m, b, 0.04, 0.1);
    let sheet_again = sheet_item(&m, s, 0.02, 1.0, 0.5);
    restock(&mut m, b, &board_again);
    restock(&mut m, s, &sheet_again);
    restock(&mut back, b, &board_again);
    restock(&mut back, s, &sheet_again);
    assert_eq!(back, m);
    assert_no_matches(&m);
}
