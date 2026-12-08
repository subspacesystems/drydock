// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Boards and panels in the kernel (`docs/specs/m14-board-kernel.md`): their values, the box
//! they make, shared definitions, new values, turning freeform, the `SetBoard` record and how
//! it meets "made from", stock items and definition removal.

use drydock_kernel::board::*;
use drydock_kernel::copy::copy_selection;
use drydock_kernel::cutlist::{Scope, cut_list};
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::meta::{AttrValue, Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use drydock_kernel::topology::FaceId;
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

fn close(a: DVec3, b: DVec3) -> bool {
    (a - b).abs().max_element() <= 1e-12
}

/// Min and max corner of the definition's vertices.
fn bounds(m: &Model, d: DefinitionId) -> (DVec3, DVec3) {
    let body = m.body(BodyId::Definition(d)).unwrap();
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for (_, vertex) in body.geometry().vertices() {
        lo = lo.min(vertex.position);
        hi = hi.max(vertex.position);
    }
    (lo, hi)
}

/// The definition holds exactly a clean box from the origin to `size`, and nothing else.
fn assert_box(m: &Model, d: DefinitionId, size: DVec3) {
    let body = m.body(BodyId::Definition(d)).unwrap();
    let g = body.geometry();
    assert_eq!(
        (g.vertex_count(), g.edge_count(), g.face_count()),
        (8, 12, 6)
    );
    assert_eq!(body.instances().count(), 0);
    assert_eq!(body.face_material_entries().count(), 0);
    let (lo, hi) = bounds(m, d);
    assert!(close(lo, DVec3::ZERO), "min corner {lo:?}");
    assert!(close(hi, size), "max corner {hi:?}, want {size:?}");
    for (_, vertex) in g.vertices() {
        let p = vertex.position;
        for (c, s) in [(p.x, size.x), (p.y, size.y), (p.z, size.z)] {
            assert!(
                c == 0.0 || c == s,
                "vertex {p:?} not on a corner of {size:?}"
            );
        }
    }
    let report = check_body(m, BodyId::Definition(d)).unwrap();
    assert!(report.is_clean(), "{report:?}");
    let volume = report.volume.unwrap();
    assert!(
        (volume - size.x * size.y * size.z).abs() < 1e-12,
        "volume {volume}"
    );
    assert!(m.validate().is_empty(), "{:?}", m.validate());
}

/// The outward normal of each face, by face id.
fn normals(m: &Model, d: DefinitionId) -> Vec<(FaceId, DVec3)> {
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    g.faces()
        .map(|(id, _)| (id, g.face_plane(id).unwrap().normal))
        .collect()
}

// ---- values ----

#[test]
fn new_fills_in_full_width_and_thickness() {
    let p = BoardParams::new(StockId(3), 1.5);
    assert_eq!(p.stock, StockId(3));
    assert_eq!(p.length, 1.5);
    assert_eq!(p.rip, None);
    assert_eq!(p.planed, None);
    let q = PanelParams::new(StockId(4), 0.6, 0.4);
    assert_eq!((q.stock, q.length, q.width), (StockId(4), 0.6, 0.4));
    assert_eq!(PartParams::from(p).stock(), StockId(3));
    assert_eq!(PartParams::from(q).stock(), StockId(4));
}

#[test]
fn board_size_uses_the_stock_for_what_is_not_set() {
    let (m, b, s) = setup();
    assert_eq!(m.board_size(&board(b, 1.2)), Ok(v(1.2, W, T)));
    assert_eq!(
        m.board_size(&ripped(b, 1.2, Some(0.05), None)),
        Ok(v(1.2, 0.05, T))
    );
    assert_eq!(
        m.board_size(&ripped(b, 1.2, None, Some(0.03))),
        Ok(v(1.2, W, 0.03))
    );
    assert_eq!(
        m.board_size(&ripped(b, 1.2, Some(W), Some(T))),
        Ok(v(1.2, W, T))
    );
    assert_eq!(m.board_size(&panel(s, 0.6, 0.4)), Ok(v(0.6, 0.4, PLY_T)));
    assert_eq!(
        m.board_size(&panel(s, SHEET_L, SHEET_W)),
        Ok(v(SHEET_L, SHEET_W, PLY_T))
    );
}

#[test]
fn a_board_may_be_longer_than_every_listed_length() {
    let mut m = Model::new();
    let mut item = StockItem::board("2x4", T, W);
    if let StockKind::Board { lengths, .. } = &mut item.kind {
        *lengths = vec![2.4384];
    }
    let b = m.add_stock_item(item, &mut ModelEdit::new()).unwrap();
    assert_eq!(m.board_size(&board(b, 5.0)), Ok(v(5.0, W, T)));
}

#[test]
fn values_within_the_tolerance_of_the_stock_are_good() {
    let (m, b, s) = setup();
    let tol = LINEAR_TOL * 0.5;
    assert!(m.board_size(&ripped(b, 1.0, Some(W + tol), None)).is_ok());
    assert!(m.board_size(&ripped(b, 1.0, None, Some(T + tol))).is_ok());
    assert!(
        m.board_size(&panel(s, SHEET_L + tol, SHEET_W + tol))
            .is_ok()
    );
}

#[test]
fn bad_values_are_refused() {
    let (m, b, s) = setup();
    let over = LINEAR_TOL * 2.0;
    let bad = [
        board(b, 0.0),
        board(b, -1.0),
        board(b, f64::NAN),
        board(b, f64::INFINITY),
        ripped(b, 1.0, Some(0.0), None),
        ripped(b, 1.0, Some(-0.01), None),
        ripped(b, 1.0, Some(f64::NAN), None),
        ripped(b, 1.0, Some(W + over), None),
        ripped(b, 1.0, None, Some(0.0)),
        ripped(b, 1.0, None, Some(f64::INFINITY)),
        ripped(b, 1.0, None, Some(T + over)),
        panel(s, 0.0, 0.5),
        panel(s, 0.5, 0.0),
        panel(s, f64::NAN, 0.5),
        panel(s, 0.5, f64::INFINITY),
        panel(s, SHEET_L + over, 0.5),
        panel(s, 0.5, SHEET_W + over),
        // The sheet's length and width are not swapped to make it fit.
        panel(s, SHEET_W, SHEET_L),
        // The wrong kind of stock item.
        board(s, 1.0),
        panel(b, 0.5, 0.05),
    ];
    for p in bad {
        assert_eq!(m.board_size(&p), Err(ModelError::BadBoard), "{p:?}");
    }
}

#[test]
fn a_missing_stock_item_comes_first() {
    let (m, _, _) = setup();
    assert_eq!(
        m.board_size(&board(StockId(9), -1.0)),
        Err(ModelError::MissingStock(StockId(9)))
    );
    assert_eq!(
        m.board_size(&panel(StockId(9), 1.0, 1.0)),
        Err(ModelError::MissingStock(StockId(9)))
    );
}

#[test]
fn params_match_within_the_tolerance() {
    let b = StockId(0);
    let s = StockId(1);
    let near = LINEAR_TOL * 0.5;
    let far = LINEAR_TOL * 2.0;
    assert!(params_match(&board(b, 1.0), &board(b, 1.0 + near)));
    assert!(!params_match(&board(b, 1.0), &board(b, 1.0 + far)));
    assert!(!params_match(&board(b, 1.0), &board(StockId(2), 1.0)));
    assert!(params_match(
        &ripped(b, 1.0, Some(0.05), Some(0.03)),
        &ripped(b, 1.0, Some(0.05 + near), Some(0.03 - near))
    ));
    assert!(!params_match(
        &ripped(b, 1.0, Some(0.05), None),
        &ripped(b, 1.0, Some(0.05 + far), None)
    ));
    assert!(!params_match(
        &ripped(b, 1.0, None, Some(0.03)),
        &ripped(b, 1.0, None, Some(0.03 + far))
    ));
    // Set on one side only: no match, even at the stock's own width.
    assert!(!params_match(
        &ripped(b, 1.0, Some(W), None),
        &board(b, 1.0)
    ));
    assert!(!params_match(
        &ripped(b, 1.0, None, Some(T)),
        &board(b, 1.0)
    ));
    assert!(params_match(
        &panel(s, 0.6, 0.4),
        &panel(s, 0.6 + near, 0.4 - near)
    ));
    assert!(!params_match(
        &panel(s, 0.6, 0.4),
        &panel(s, 0.6, 0.4 + far)
    ));
    assert!(!params_match(&panel(s, 0.6, 0.4), &panel(s, 0.4, 0.6)));
    assert!(!params_match(&board(s, 0.6), &panel(s, 0.6, 0.4)));
}

// ---- the definition and its box ----

#[test]
fn a_new_board_is_a_component_holding_its_box() {
    let (mut m, b, _) = setup();
    let mut log = ModelEdit::new();
    let at = DMat4::from_translation(v(1.0, 2.0, 3.0));
    let i = m
        .add_board(BodyId::Root, &board(b, 1.2), at, &mut log)
        .unwrap();
    let inst = m.root().instance(i).unwrap().clone();
    assert_eq!(inst.transform, at);
    assert_eq!(inst.name, "");
    assert_eq!(inst.material, None);
    let d = inst.definition;
    assert_eq!(
        m.definition(d),
        Some(&DefinitionInfo {
            name: "2x4 SPF".into(),
            group: false
        })
    );
    assert_box(&m, d, v(1.2, W, T));
    assert_eq!(m.made_from(d), Some(b));
    assert_eq!(m.board_params(d), Some(&board(b, 1.2)));
    assert!(m.is_parametric(d));
    assert_eq!(
        m.board_definitions().collect::<Vec<_>>(),
        vec![(d, &board(b, 1.2))]
    );
}

#[test]
fn the_records_come_in_order() {
    let (mut m, b, _) = setup();
    let mut log = ModelEdit::new();
    let i = m
        .add_board(BodyId::Root, &board(b, 1.2), DMat4::IDENTITY, &mut log)
        .unwrap();
    let d = def_of(&m, i);
    let r = &log.records;
    assert!(
        matches!(&r[0], ModelRecord::AddDefinition(id, _) if *id == d),
        "{:?}",
        r[0]
    );
    let geometry = r[1..]
        .iter()
        .take_while(|record| matches!(record, ModelRecord::Geometry(..)))
        .count();
    assert_eq!(geometry, 8 + 12 + 6);
    assert!(r[1..=geometry].iter().all(|record| matches!(
        record,
        ModelRecord::Geometry(BodyId::Definition(id), _) if *id == d
    )));
    assert_eq!(
        r[geometry + 1..],
        [
            ModelRecord::Stock(StockRecord::SetMadeFrom {
                definition: d,
                from: None,
                to: Some(b)
            }),
            ModelRecord::Stock(StockRecord::SetBoard {
                definition: d,
                from: None,
                to: Some(board(b, 1.2))
            }),
            ModelRecord::AddInstance(
                BodyId::Root,
                i,
                Instance {
                    definition: d,
                    transform: DMat4::IDENTITY,
                    name: String::new(),
                    material: None
                }
            ),
        ]
    );
}

#[test]
fn the_box_runs_length_along_x_width_along_y_thickness_along_z() {
    let (mut m, b, s) = setup();
    let i = add_root(&mut m, &ripped(b, 0.75, Some(0.06), Some(0.03)));
    assert_box(&m, def_of(&m, i), v(0.75, 0.06, 0.03));
    let j = add_root(&mut m, &panel(s, 0.6, 0.4));
    let d = def_of(&m, j);
    assert_box(&m, d, v(0.6, 0.4, PLY_T));
    assert_eq!(m.definition(d).unwrap().name, "Birch ply");
}

#[test]
fn the_faces_are_bottom_top_front_back_end_1_end_0_facing_out() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let got: Vec<DVec3> = normals(&m, def_of(&m, i))
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    let want = [
        v(0.0, 0.0, -1.0),
        v(0.0, 0.0, 1.0),
        v(0.0, -1.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(1.0, 0.0, 0.0),
        v(-1.0, 0.0, 0.0),
    ];
    assert_eq!(got.len(), 6);
    for (g, w) in got.iter().zip(want) {
        assert!((*g - w).length() < 1e-12, "normals {got:?}");
    }
}

#[test]
fn a_new_definition_name_is_made_unique() {
    let (mut m, b, _) = setup();
    let mut e = ModelEdit::new();
    m.add_definition(
        DefinitionInfo {
            name: "2x4 SPF".into(),
            group: false,
        },
        &mut e,
    );
    let i = add_root(&mut m, &board(b, 1.0));
    let j = add_root(&mut m, &board(b, 2.0));
    assert_eq!(m.definition(def_of(&m, i)).unwrap().name, "2x4 SPF 2");
    assert_eq!(m.definition(def_of(&m, j)).unwrap().name, "2x4 SPF 3");
}

#[test]
fn identical_boards_share_one_definition() {
    let (mut m, b, s) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    let before = m.definitions().count();
    let mut log = ModelEdit::new();
    let j = m
        .add_board(
            BodyId::Root,
            &board(b, 1.0 + LINEAR_TOL * 0.5),
            DMat4::from_translation(v(0.0, 1.0, 0.0)),
            &mut log,
        )
        .unwrap();
    assert_eq!(def_of(&m, j), d);
    assert_eq!(m.definitions().count(), before);
    // Only the instance is added.
    assert_eq!(log.records.len(), 1);
    assert!(matches!(log.records[0], ModelRecord::AddInstance(..)));
    // The stored values are the first board's.
    assert_eq!(m.board_params(d), Some(&board(b, 1.0)));

    // Different values make their own definitions.
    let others = [
        board(b, 1.5),
        ripped(b, 1.0, Some(W), None),
        ripped(b, 1.0, None, Some(0.03)),
        panel(s, 1.0, 0.5),
    ];
    let mut defs = vec![d];
    for p in &others {
        let k = add_root(&mut m, p);
        assert!(!defs.contains(&def_of(&m, k)), "{p:?}");
        defs.push(def_of(&m, k));
        assert_eq!(m.find_board_definition(p), Some(def_of(&m, k)));
    }
    assert_eq!(m.find_board_definition(&board(b, 1.0)), Some(d));
    assert_eq!(m.find_board_definition(&board(b, 3.0)), None);
}

#[test]
fn board_definition_finds_or_makes_without_placing() {
    let (mut m, b, _) = setup();
    let mut log = ModelEdit::new();
    let d = m.board_definition(&board(b, 1.0), &mut log).unwrap();
    assert!(!log.records.is_empty());
    assert!(m.instances_of(d).is_empty());
    assert_box(&m, d, v(1.0, W, T));
    let mut again = ModelEdit::new();
    assert_eq!(m.board_definition(&board(b, 1.0), &mut again), Ok(d));
    assert!(again.is_empty());
}

#[test]
fn a_freeform_definition_is_not_matched() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    m.turn_freeform(d, &mut ModelEdit::new()).unwrap();
    assert_eq!(m.find_board_definition(&board(b, 1.0)), None);
    let j = add_root(&mut m, &board(b, 1.0));
    assert_ne!(def_of(&m, j), d);
}

#[test]
fn boards_can_go_inside_other_definitions() {
    let (mut m, b, _) = setup();
    let mut e = ModelEdit::new();
    let cabinet = m.add_definition(
        DefinitionInfo {
            name: "Cabinet".into(),
            group: false,
        },
        &mut e,
    );
    let i = m
        .add_board(
            BodyId::Definition(cabinet),
            &board(b, 0.5),
            DMat4::IDENTITY,
            &mut e,
        )
        .unwrap();
    let d = m
        .body(BodyId::Definition(cabinet))
        .unwrap()
        .instance(i)
        .unwrap()
        .definition;
    assert_box(&m, d, v(0.5, W, T));
}

#[test]
fn add_board_errors_change_nothing() {
    let (mut m, b, s) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    let cases = [
        (
            BodyId::Definition(DefinitionId(77)),
            board(StockId(9), -1.0),
            ModelError::MissingBody(BodyId::Definition(DefinitionId(77))),
        ),
        (
            BodyId::Root,
            board(StockId(9), 1.0),
            ModelError::MissingStock(StockId(9)),
        ),
        (BodyId::Root, board(b, -1.0), ModelError::BadBoard),
        (BodyId::Root, panel(s, 9.0, 0.5), ModelError::BadBoard),
        (BodyId::Root, board(s, 1.0), ModelError::BadBoard),
        // A board placed inside its own definition.
        (BodyId::Definition(d), board(b, 1.0), ModelError::Cycle),
    ];
    for (body, p, error) in cases {
        let before = m.clone();
        let mut log = ModelEdit::new();
        assert_eq!(
            m.add_board(body, &p, DMat4::IDENTITY, &mut log),
            Err(error.clone()),
            "{p:?}"
        );
        assert_eq!(m, before, "{p:?}");
        assert!(log.is_empty(), "{p:?}");
    }
}

#[test]
fn board_definition_errors_change_nothing() {
    let (mut m, b, _) = setup();
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.board_definition(&board(b, 0.0), &mut log),
        Err(ModelError::BadBoard)
    );
    assert_eq!(
        m.board_definition(&board(StockId(5), 1.0), &mut log),
        Err(ModelError::MissingStock(StockId(5)))
    );
    assert_eq!(m, before);
    assert!(log.is_empty());
}

#[test]
fn adding_a_board_is_one_undo_step() {
    let (mut m, b, _) = setup();
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.add_board(BodyId::Root, &board(b, 1.0), DMat4::IDENTITY, &mut log)
        .unwrap();
    let after = m.clone();
    let mut undo = UndoStack::new();
    undo.push("Board", log);
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
    undo.redo(&mut m).unwrap();
    assert_eq!(m, after);
}

// ---- new values ----

#[test]
fn new_values_point_the_instance_at_a_new_definition() {
    let (mut m, b, _) = setup();
    let at = DMat4::from_translation(v(0.0, 0.0, 1.0));
    let i = m
        .add_board(BodyId::Root, &board(b, 1.0), at, &mut ModelEdit::new())
        .unwrap();
    let j = add_root(&mut m, &board(b, 1.0));
    let old = def_of(&m, i);
    let mut log = ModelEdit::new();
    m.set_board_params(i, &board(b, 1.5), &mut log).unwrap();
    let new = def_of(&m, i);
    assert_ne!(new, old);
    assert_box(&m, new, v(1.5, W, T));
    assert_eq!(m.board_params(new), Some(&board(b, 1.5)));
    assert_eq!(m.root().instance(i).unwrap().transform, at);
    // The other instance keeps the old definition, which stays.
    assert_eq!(def_of(&m, j), old);
    assert_box(&m, old, v(1.0, W, T));
    // The last record repoints the instance.
    let last = log.records.last().unwrap();
    assert!(
        matches!(last, ModelRecord::SetInstance { body: BodyId::Root, id, from, to }
            if *id == i && from.definition == old && to.definition == new),
        "{last:?}"
    );
}

#[test]
fn new_values_keep_name_material_and_tag() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let mut e = ModelEdit::new();
    let oak = m.add_material(Material::new("Oak", [0.6, 0.5, 0.3, 1.0]), &mut e);
    let mut inst = m.root().instance(i).unwrap().clone();
    inst.name = "Rail".into();
    inst.material = Some(oak);
    m.set_instance(BodyId::Root, i, inst, &mut e).unwrap();
    let tag = m.add_tag("Frame", &mut e).unwrap();
    m.assign_tag(i, Some(tag), &mut e).unwrap();
    m.set_board_params(i, &board(b, 0.5), &mut ModelEdit::new())
        .unwrap();
    let inst = m.root().instance(i).unwrap();
    assert_eq!(inst.name, "Rail");
    assert_eq!(inst.material, Some(oak));
    assert_eq!(m.instance_tag(i), Some(tag));
}

#[test]
fn new_values_that_match_another_board_share_its_definition() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let j = add_root(&mut m, &board(b, 2.0));
    let d2 = def_of(&m, j);
    let count = m.definitions().count();
    m.set_board_params(i, &board(b, 2.0), &mut ModelEdit::new())
        .unwrap();
    assert_eq!(def_of(&m, i), d2);
    // The old definition had nothing else using it, so it is gone.
    assert_eq!(m.definitions().count(), count - 1);
}

#[test]
fn the_same_values_append_nothing() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.set_board_params(i, &board(b, 1.0 + LINEAR_TOL * 0.5), &mut log)
        .unwrap();
    assert!(log.is_empty());
    assert_eq!(m, before);
}

#[test]
fn an_unused_old_definition_is_removed_with_everything_on_it() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let old = def_of(&m, i);
    let mut e = ModelEdit::new();
    // Paint a face inside the board and give the definition a source and an attribute.
    let oak = m.add_material(Material::new("Oak", [0.6, 0.5, 0.3, 1.0]), &mut e);
    let face = m
        .body(BodyId::Definition(old))
        .unwrap()
        .geometry()
        .faces()
        .next()
        .unwrap()
        .0;
    m.set_face_materials(
        BodyId::Definition(old),
        face,
        FaceMaterials {
            front: Some(oak),
            ..FaceMaterials::default()
        },
        &mut e,
    )
    .unwrap();
    m.set_source(
        SourceTarget::Definition(old),
        Some(Source::new("official", "stock/x", "1")),
        &mut e,
    )
    .unwrap();
    m.set_attr(old, "shop.note", AttrValue::Bool(true), &mut e)
        .unwrap();
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.set_board_params(i, &board(b, 1.5), &mut log).unwrap();
    assert_eq!(m.definition(old), None);
    assert_eq!(m.body(BodyId::Definition(old)), None);
    assert_eq!(m.made_from(old), None);
    assert_eq!(m.board_params(old), None);
    assert!(m.validate().is_empty());
    // One undo step brings it all back.
    let mut undo = UndoStack::new();
    undo.push("Board", log);
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
}

#[test]
fn an_old_definition_with_guides_or_instances_inside_stays() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let old = def_of(&m, i);
    let mut e = ModelEdit::new();
    m.add_guide(
        BodyId::Definition(old),
        drydock_kernel::tape::Guide::Point(v(0.1, 0.0, 0.0)),
        &mut e,
    )
    .unwrap();
    m.set_board_params(i, &board(b, 1.5), &mut ModelEdit::new())
        .unwrap();
    assert!(m.definition(old).is_some());
    assert!(m.is_parametric(old));

    let j = add_root(&mut m, &board(b, 2.0));
    let old = def_of(&m, j);
    let inner = m
        .add_board(
            BodyId::Definition(old),
            &board(b, 0.1),
            DMat4::IDENTITY,
            &mut e,
        )
        .unwrap();
    let _ = inner;
    m.set_board_params(j, &board(b, 2.5), &mut ModelEdit::new())
        .unwrap();
    assert!(m.definition(old).is_some());
}

#[test]
fn a_board_inside_another_definition_takes_new_values() {
    let (mut m, b, _) = setup();
    let mut e = ModelEdit::new();
    let cabinet = m.add_definition(
        DefinitionInfo {
            name: "Cabinet".into(),
            group: false,
        },
        &mut e,
    );
    let i = m
        .add_board(
            BodyId::Definition(cabinet),
            &board(b, 0.5),
            DMat4::IDENTITY,
            &mut e,
        )
        .unwrap();
    m.set_board_params(i, &ripped(b, 0.5, Some(0.05), None), &mut ModelEdit::new())
        .unwrap();
    let d = m
        .body(BodyId::Definition(cabinet))
        .unwrap()
        .instance(i)
        .unwrap()
        .definition;
    assert_box(&m, d, v(0.5, 0.05, T));
}

#[test]
fn a_board_can_become_a_panel_and_back() {
    let (mut m, b, s) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    m.set_board_params(i, &panel(s, 1.0, 0.5), &mut ModelEdit::new())
        .unwrap();
    let d = def_of(&m, i);
    assert_eq!(m.made_from(d), Some(s));
    assert_box(&m, d, v(1.0, 0.5, PLY_T));
    m.set_board_params(i, &board(b, 1.0), &mut ModelEdit::new())
        .unwrap();
    assert_eq!(m.made_from(def_of(&m, i)), Some(b));
}

#[test]
fn set_board_params_errors_change_nothing() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let mut e = ModelEdit::new();
    let plain = m.add_definition(
        DefinitionInfo {
            name: "Plain".into(),
            group: false,
        },
        &mut e,
    );
    let k = m
        .add_instance(
            BodyId::Root,
            Instance {
                definition: plain,
                transform: DMat4::IDENTITY,
                name: String::new(),
                material: None,
            },
            &mut e,
        )
        .unwrap();
    let cases = [
        (
            InstanceId(999),
            board(StockId(9), -1.0),
            ModelError::UnknownInstance(InstanceId(999)),
        ),
        (k, board(StockId(9), -1.0), ModelError::NotBoard(plain)),
        (
            i,
            board(StockId(9), 1.0),
            ModelError::MissingStock(StockId(9)),
        ),
        (i, board(b, 0.0), ModelError::BadBoard),
        (i, ripped(b, 1.0, Some(1.0), None), ModelError::BadBoard),
    ];
    for (id, p, error) in cases {
        let before = m.clone();
        let mut log = ModelEdit::new();
        assert_eq!(m.set_board_params(id, &p, &mut log), Err(error), "{p:?}");
        assert_eq!(m, before, "{p:?}");
        assert!(log.is_empty(), "{p:?}");
    }
}

#[test]
fn new_values_are_one_undo_step() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.set_board_params(i, &ripped(b, 0.8, Some(0.06), Some(0.035)), &mut log)
        .unwrap();
    let after = m.clone();
    let mut undo = UndoStack::new();
    undo.push("Board", log);
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
    assert_box(&m, def_of(&m, i), v(1.0, W, T));
    undo.redo(&mut m).unwrap();
    assert_eq!(m, after);
}

// ---- freeform ----

#[test]
fn turning_freeform_keeps_the_stock_and_drops_the_values() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    let mut log = ModelEdit::new();
    assert_eq!(m.turn_freeform(d, &mut log), Ok(true));
    assert_eq!(
        log.records,
        vec![ModelRecord::Stock(StockRecord::SetBoard {
            definition: d,
            from: Some(board(b, 1.0)),
            to: None
        })]
    );
    assert!(!m.is_parametric(d));
    assert_eq!(m.board_params(d), None);
    assert_eq!(m.made_from(d), Some(b));
    assert_box(&m, d, v(1.0, W, T));
    assert_eq!(m.board_definitions().count(), 0);
    // Again: nothing to do.
    let mut again = ModelEdit::new();
    assert_eq!(m.turn_freeform(d, &mut again), Ok(false));
    assert!(again.is_empty());
    // Undo brings the values back.
    m.apply_edit(&log.inverse()).unwrap();
    assert_eq!(m.board_params(d), Some(&board(b, 1.0)));
}

#[test]
fn turn_freeform_on_a_missing_or_plain_definition() {
    let (mut m, _, _) = setup();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.turn_freeform(DefinitionId(42), &mut log),
        Err(ModelError::MissingDefinition(DefinitionId(42)))
    );
    let plain = m.add_definition(
        DefinitionInfo {
            name: "Plain".into(),
            group: false,
        },
        &mut log,
    );
    let mut log = ModelEdit::new();
    assert_eq!(m.turn_freeform(plain, &mut log), Ok(false));
    assert!(log.is_empty());
}

#[test]
fn a_freeform_instance_can_not_take_new_values() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    m.turn_freeform(d, &mut ModelEdit::new()).unwrap();
    assert_eq!(
        m.set_board_params(i, &board(b, 2.0), &mut ModelEdit::new()),
        Err(ModelError::NotBoard(d))
    );
}

// ---- the SetBoard record ----

fn set_board(d: DefinitionId, from: Option<PartParams>, to: Option<PartParams>) -> ModelRecord {
    ModelRecord::Stock(StockRecord::SetBoard {
        definition: d,
        from,
        to,
    })
}

fn refused(m: &mut Model, record: ModelRecord, error: ModelError) {
    let before = m.clone();
    let revision = m.revision();
    assert_eq!(m.apply(&record), Err(error), "{record:?}");
    assert_eq!(*m, before, "{record:?}");
    assert_eq!(m.revision(), revision, "{record:?}");
}

#[test]
fn the_set_board_record_checks_in_order() {
    let (mut m, b, s) = setup();
    let mut e = ModelEdit::new();
    let d = m.add_definition(
        DefinitionInfo {
            name: "Leg".into(),
            group: false,
        },
        &mut e,
    );
    let missing = DefinitionId(50);
    refused(
        &mut m,
        set_board(missing, Some(board(b, 1.0)), Some(board(StockId(9), -1.0))),
        ModelError::MissingDefinition(missing),
    );
    refused(
        &mut m,
        set_board(d, Some(board(b, 1.0)), Some(board(StockId(9), 1.0))),
        ModelError::MissingStock(StockId(9)),
    );
    refused(
        &mut m,
        set_board(d, Some(board(b, 1.0)), Some(board(b, -1.0))),
        ModelError::BadBoard,
    );
    // Not made from the values' stock item.
    refused(
        &mut m,
        set_board(d, None, Some(board(b, 1.0))),
        ModelError::BadBoard,
    );
    m.set_made_from(d, Some(s), &mut e).unwrap();
    refused(
        &mut m,
        set_board(d, None, Some(board(b, 1.0))),
        ModelError::BadBoard,
    );
    refused(
        &mut m,
        set_board(d, Some(board(s, 1.0)), Some(panel(s, 1.0, 0.5))),
        ModelError::Mismatch,
    );
    refused(
        &mut m,
        set_board(d, Some(panel(s, 1.0, 0.5)), None),
        ModelError::Mismatch,
    );

    // The record works on any definition made from the item; it doesn't look at geometry.
    let revision = m.revision();
    m.apply(&set_board(d, None, Some(panel(s, 1.0, 0.5))))
        .unwrap();
    assert!(m.revision() != revision);
    assert_eq!(m.board_params(d), Some(&panel(s, 1.0, 0.5)));
    m.apply(&set_board(
        d,
        Some(panel(s, 1.0, 0.5)),
        Some(panel(s, 0.5, 0.5)),
    ))
    .unwrap();
    assert_eq!(m.board_params(d), Some(&panel(s, 0.5, 0.5)));
    m.apply(&set_board(d, Some(panel(s, 0.5, 0.5)), None))
        .unwrap();
    assert_eq!(m.board_params(d), None);
    // Clearing what isn't set matches `from: None`.
    m.apply(&set_board(d, None, None)).unwrap();
}

#[test]
fn set_board_and_its_inverse_return_to_the_start() {
    let (mut m, _, s) = setup();
    let mut e = ModelEdit::new();
    let d = m.add_definition(
        DefinitionInfo {
            name: "Top".into(),
            group: false,
        },
        &mut e,
    );
    m.set_made_from(d, Some(s), &mut e).unwrap();
    let start = m.clone();
    let record = set_board(d, None, Some(panel(s, 1.0, 0.5)));
    m.apply(&record).unwrap();
    assert_ne!(m, start);
    m.apply(&record.inverse()).unwrap();
    assert_eq!(m, start);
}

#[test]
fn equality_compares_board_values() {
    let (mut m, _, s) = setup();
    let mut e = ModelEdit::new();
    let d = m.add_definition(
        DefinitionInfo {
            name: "Top".into(),
            group: false,
        },
        &mut e,
    );
    m.set_made_from(d, Some(s), &mut e).unwrap();
    let mut a = m.clone();
    let mut c = m.clone();
    a.apply(&set_board(d, None, Some(panel(s, 1.0, 0.5))))
        .unwrap();
    assert_ne!(a, m);
    c.apply(&set_board(d, None, Some(panel(s, 1.0, 0.6))))
        .unwrap();
    assert_ne!(a, c);
}

// ---- "made from", stock items and removal ----

#[test]
fn made_from_of_a_board_can_not_change() {
    let (mut m, b, s) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    for to in [None, Some(s)] {
        let before = m.clone();
        let mut log = ModelEdit::new();
        assert_eq!(
            m.set_made_from(d, to, &mut log),
            Err(ModelError::DefinitionIsBoard(d))
        );
        assert_eq!(m, before);
        assert!(log.is_empty());
        refused(
            &mut m,
            ModelRecord::Stock(StockRecord::SetMadeFrom {
                definition: d,
                from: Some(b),
                to,
            }),
            ModelError::DefinitionIsBoard(d),
        );
    }
    // The existing checks come first.
    refused(
        &mut m,
        ModelRecord::Stock(StockRecord::SetMadeFrom {
            definition: d,
            from: None,
            to: Some(s),
        }),
        ModelError::Mismatch,
    );
    // Unchanged is fine.
    let mut log = ModelEdit::new();
    m.set_made_from(d, Some(b), &mut log).unwrap();
    assert!(log.is_empty());
    // Once freeform, it can change.
    m.turn_freeform(d, &mut ModelEdit::new()).unwrap();
    m.set_made_from(d, Some(s), &mut ModelEdit::new()).unwrap();
    assert_eq!(m.made_from(d), Some(s));
}

#[test]
fn a_stock_item_in_use_by_boards_keeps_its_sizes() {
    let (mut m, b, s) = setup();
    add_root(&mut m, &board(b, 1.0));
    add_root(&mut m, &panel(s, 1.0, 0.5));
    let board_item = m.stock_item(b).unwrap().clone();
    let sheet_item = m.stock_item(s).unwrap().clone();

    let mut thicker = board_item.clone();
    thicker.thickness = 0.04;
    let mut wider = board_item.clone();
    wider.kind = StockKind::Board {
        width: 0.1,
        lengths: vec![],
    };
    let mut as_sheet = board_item.clone();
    as_sheet.kind = StockKind::Sheet {
        length: 2.0,
        width: 1.0,
    };
    let mut longer_sheet = sheet_item.clone();
    longer_sheet.kind = StockKind::Sheet {
        length: 3.0,
        width: SHEET_W,
    };
    let mut wider_sheet = sheet_item.clone();
    wider_sheet.kind = StockKind::Sheet {
        length: SHEET_L,
        width: 1.5,
    };
    let mut thinner_sheet = sheet_item.clone();
    thinner_sheet.thickness = 0.012;
    for (id, item) in [
        (b, thicker),
        (b, wider),
        (b, as_sheet),
        (s, longer_sheet),
        (s, wider_sheet),
        (s, thinner_sheet),
    ] {
        let before = m.clone();
        let mut log = ModelEdit::new();
        assert_eq!(
            m.set_stock_item(id, item.clone(), &mut log),
            Err(ModelError::StockInUse(id)),
            "{item:?}"
        );
        assert_eq!(m, before);
        assert!(log.is_empty());
    }

    // Names, nominal, grain, material and the listed lengths may change.
    let mut renamed = board_item.clone();
    renamed.name = "Stud".into();
    renamed.nominal = "2 by 4".into();
    renamed.grain = Grain::None;
    renamed.kind = StockKind::Board {
        width: W,
        lengths: vec![2.4384, 3.048],
    };
    m.set_stock_item(b, renamed.clone(), &mut ModelEdit::new())
        .unwrap();
    assert_eq!(m.stock_item(b), Some(&renamed));
    let mut grain = sheet_item.clone();
    grain.grain = Grain::Width;
    m.set_stock_item(s, grain, &mut ModelEdit::new()).unwrap();
}

#[test]
fn a_stock_item_used_only_by_freeform_parts_can_change_size() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    m.turn_freeform(def_of(&m, i), &mut ModelEdit::new())
        .unwrap();
    let mut thicker = m.stock_item(b).unwrap().clone();
    thicker.thickness = 0.04;
    m.set_stock_item(b, thicker, &mut ModelEdit::new()).unwrap();
}

#[test]
fn removing_a_stock_item_turns_its_boards_freeform_first() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let j = add_root(&mut m, &board(b, 2.0));
    let (d1, d2) = (def_of(&m, i), def_of(&m, j));
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.remove_stock_item(b, &mut log).unwrap();
    assert_eq!(
        log.records,
        vec![
            ModelRecord::Stock(StockRecord::SetBoard {
                definition: d1,
                from: Some(board(b, 1.0)),
                to: None
            }),
            ModelRecord::Stock(StockRecord::SetMadeFrom {
                definition: d1,
                from: Some(b),
                to: None
            }),
            ModelRecord::Stock(StockRecord::SetBoard {
                definition: d2,
                from: Some(board(b, 2.0)),
                to: None
            }),
            ModelRecord::Stock(StockRecord::SetMadeFrom {
                definition: d2,
                from: Some(b),
                to: None
            }),
            ModelRecord::Stock(StockRecord::RemoveStock(
                b,
                StockItem::board("2x4 SPF", T, W)
            )),
        ]
    );
    assert_box(&m, d1, v(1.0, W, T));
    m.apply_edit(&log.inverse()).unwrap();
    assert_eq!(m, before);
}

#[test]
fn a_raw_remove_definition_refuses_a_board() {
    let (mut m, b, _) = setup();
    let mut log = ModelEdit::new();
    let d = m.board_definition(&board(b, 1.0), &mut log).unwrap();
    // Empty the body and clear "made from" the hard way: the values still hold it.
    let mut e = ModelEdit::new();
    let body = m.body(BodyId::Definition(d)).unwrap().clone();
    let g = body.geometry();
    let faces: Vec<_> = g.faces().map(|(id, _)| id).collect();
    let edges: Vec<_> = g.edges().map(|(id, _)| id).collect();
    let vertices: Vec<_> = g.vertices().map(|(id, _)| id).collect();
    m.edit_geometry(BodyId::Definition(d), &mut e, |ctx, log| {
        for f in faces {
            ctx.delete_face(f, log).unwrap();
        }
        for x in edges {
            ctx.delete_edge(x, log).unwrap();
        }
        for x in vertices {
            ctx.delete_vertex(x, log).unwrap();
        }
    })
    .unwrap();
    let info = m.definition(d).unwrap().clone();
    refused(
        &mut m,
        ModelRecord::RemoveDefinition(d, info),
        ModelError::DefinitionHasMeta(d),
    );
    // `remove_definition` clears the values, then "made from", then removes.
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.remove_definition(d, &mut log).unwrap();
    let n = log.records.len();
    assert_eq!(
        log.records[n - 3..],
        [
            ModelRecord::Stock(StockRecord::SetBoard {
                definition: d,
                from: Some(board(b, 1.0)),
                to: None
            }),
            ModelRecord::Stock(StockRecord::SetMadeFrom {
                definition: d,
                from: Some(b),
                to: None
            }),
            ModelRecord::RemoveDefinition(
                d,
                DefinitionInfo {
                    name: "2x4 SPF".into(),
                    group: false
                }
            ),
        ]
    );
    m.apply_edit(&log.inverse()).unwrap();
    assert_eq!(m, before);
}

#[test]
fn a_failed_remove_definition_keeps_the_values() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(
        m.remove_definition(d, &mut log),
        Err(ModelError::DefinitionInUse(d))
    );
    assert_eq!(m, before);
    assert!(log.is_empty());
}

// ---- copies and the cut list ----

#[test]
fn a_copy_in_the_same_model_is_the_same_board() {
    let (mut m, b, _) = setup();
    let i = add_root(&mut m, &board(b, 1.0));
    let d = def_of(&m, i);
    let mut undo = UndoStack::new();
    let copied = copy_selection(
        &mut m,
        BodyId::Root,
        &[Entity::Instance(i)],
        DMat4::from_translation(v(0.0, 0.5, 0.0)),
        &mut undo,
        "Copy",
    )
    .unwrap();
    let Entity::Instance(c) = copied[0] else {
        panic!("{copied:?}")
    };
    assert_eq!(def_of(&m, c), d);
    assert!(m.is_parametric(d));
}

#[test]
fn boards_and_panels_show_in_the_cut_list_under_their_stock() {
    let (mut m, b, s) = setup();
    add_root(&mut m, &board(b, 1.2));
    add_root(&mut m, &board(b, 1.2));
    add_root(&mut m, &ripped(b, 0.6, Some(0.05), None));
    add_root(&mut m, &panel(s, 0.6, 0.4));
    let rows = cut_list(&m, &Scope::Model);
    let find = |size: DVec3| {
        rows.iter()
            .find(|row| (row.size - size).abs().max_element() < 1e-9)
            .unwrap_or_else(|| panic!("no row of {size:?} in {rows:?}"))
    };
    let r = find(v(1.2, W, T));
    assert_eq!((r.quantity, r.stock, r.oversize), (2, Some(b), false));
    let r = find(v(0.6, 0.05, T));
    assert_eq!((r.quantity, r.stock), (1, Some(b)));
    let r = find(v(0.6, 0.4, PLY_T));
    assert_eq!((r.quantity, r.stock, r.oversize), (1, Some(s), false));
    assert_eq!(rows.len(), 3);
}
