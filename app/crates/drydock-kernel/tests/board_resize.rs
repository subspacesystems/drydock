// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Resizing a placed board or panel from one end (`docs/specs/m21-stock-resize-kernel.md`): the
//! stored size changes, the held end stays, end cuts and paint are kept, siblings don't change.

use drydock_kernel::board::*;
use drydock_kernel::board_resize::*;
use drydock_kernel::cutlist::{Scope, cut_list};
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::meta::AttrValue;
use drydock_kernel::model::*;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use drydock_kernel::tape::Guide;
use glam::{DMat4, DVec2, DVec3};

const T: f64 = 0.0381;
const W: f64 = 0.0889;
const SHEET: DVec3 = DVec3::new(2.4384, 1.2192, 0.018);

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
        .add_stock_item(StockItem::sheet("Ply", SHEET.z, SHEET.x, SHEET.y), &mut e)
        .unwrap();
    (m, b, s)
}

fn board(stock: StockId, length: f64) -> PartParams {
    BoardParams::new(stock, length).into()
}

fn mitered(stock: StockId, length: f64, end0: f64, end1: f64) -> PartParams {
    let mut p = BoardParams::new(stock, length);
    p.ends = [EndCut::new(end0, 0.0), EndCut::new(end1, 0.0)];
    p.into()
}

fn panel(stock: StockId, length: f64, width: f64) -> PartParams {
    PanelParams::new(stock, length, width).into()
}

fn place(m: &mut Model, p: &PartParams, at: DMat4) -> InstanceId {
    m.add_board(BodyId::Root, p, at, &mut ModelEdit::new())
        .unwrap()
}

fn instance(m: &Model, i: InstanceId) -> &Instance {
    m.root().instance(i).unwrap()
}

fn def_of(m: &Model, i: InstanceId) -> DefinitionId {
    instance(m, i).definition
}

fn values(m: &Model, i: InstanceId) -> PartParams {
    m.board_params(def_of(m, i)).unwrap().clone()
}

fn stored(m: &Model, i: InstanceId) -> (f64, Option<f64>) {
    match values(m, i) {
        PartParams::Board(p) => (p.length, None),
        PartParams::Panel(p) => (p.length, Some(p.width)),
    }
}

fn along(hold: Hold, change: f64) -> PartResize {
    PartResize::new(PartAxis::Length, hold, change)
}

fn across(hold: Hold, change: f64) -> PartResize {
    PartResize::new(PartAxis::Width, hold, change)
}

/// The instance's corners where it is placed, in the definition's vertex order.
fn corners(m: &Model, i: InstanceId) -> Vec<DVec3> {
    let g = m.body(BodyId::Definition(def_of(m, i))).unwrap().geometry();
    let t = instance(m, i).transform;
    g.vertices()
        .map(|(_, vertex)| t.transform_point3(vertex.position))
        .collect()
}

/// Smallest and largest of the instance's corners along `direction`.
fn span(m: &Model, i: InstanceId, direction: DVec3) -> (f64, f64) {
    corners(m, i)
        .iter()
        .map(|p| p.dot(direction))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-12, "got {got}, want {want}");
}

#[track_caller]
fn assert_span(m: &Model, i: InstanceId, direction: DVec3, lo: f64, hi: f64) {
    let got = span(m, i, direction);
    near(got.0, lo);
    near(got.1, hi);
}

/// Every definition is a clean solid of exactly the shape its values say.
#[track_caller]
fn assert_sound(m: &Model) {
    assert!(m.validate().is_empty(), "{:?}", m.validate());
    let all: Vec<(DefinitionId, &PartParams)> = m.board_definitions().collect();
    for (k, (d, p)) in all.iter().enumerate() {
        let report = check_body(m, BodyId::Definition(*d)).unwrap();
        assert!(report.is_clean(), "{report:?}");
        let g = m.body(BodyId::Definition(*d)).unwrap().geometry();
        let got: Vec<DVec3> = g.vertices().map(|(_, vertex)| vertex.position).collect();
        let size = m.board_size(p).unwrap();
        let profile = m.stock_item(p.stock()).unwrap().profile.as_ref();
        let want = match (p, profile) {
            (PartParams::Board(p), Some(points)) => profile_corners(p.length, points, &p.ends),
            (PartParams::Board(p), None) => board_corners(size, &p.ends).to_vec(),
            (PartParams::Panel(_), _) => board_corners(size, &[EndCut::SQUARE; 2]).to_vec(),
        };
        assert_eq!(got.len(), want.len());
        for (a, b) in got.iter().zip(&want) {
            assert!((*a - *b).abs().max_element() <= 1e-12, "{got:?}\n{want:?}");
        }
        for (other, q) in &all[k + 1..] {
            assert!(!params_match(p, q), "{d:?} and {other:?} match");
        }
    }
}

/// Resize, check the model, and check that the edit undoes and redoes exactly.
#[track_caller]
fn resize(m: &mut Model, i: InstanceId, how: PartResize) -> ModelEdit {
    let before = m.clone();
    let mut log = ModelEdit::new();
    m.resize_part(i, &how, &mut log).unwrap();
    assert_sound(m);
    let mut copy = m.clone();
    copy.apply_edit(&log.inverse()).unwrap();
    assert_eq!(copy, before);
    copy.apply_edit(&log).unwrap();
    assert_eq!(&copy, m);
    log
}

#[track_caller]
fn refused(m: &mut Model, i: InstanceId, how: PartResize, error: ModelError) {
    let before = m.clone();
    let mut log = ModelEdit::new();
    assert_eq!(m.resized_part(i, &how), Err(error.clone()));
    assert_eq!(m.resize_part(i, &how, &mut log), Err(error));
    assert!(log.is_empty());
    assert_eq!(*m, before);
}

/// Paint one face (by its place in the body's order) of the definition.
fn paint(m: &mut Model, d: DefinitionId, face: usize, material: MaterialId) {
    let body = BodyId::Definition(d);
    let id = m
        .body(body)
        .unwrap()
        .geometry()
        .faces()
        .nth(face)
        .unwrap()
        .0;
    let materials = FaceMaterials {
        front: Some(material),
        ..FaceMaterials::default()
    };
    m.set_face_materials(body, id, materials, &mut ModelEdit::new())
        .unwrap();
}

/// The front material of each face, in the body's order.
fn painted(m: &Model, d: DefinitionId) -> Vec<Option<MaterialId>> {
    let body = m.body(BodyId::Definition(d)).unwrap();
    body.geometry()
        .faces()
        .map(|(id, _)| body.face_materials(id).front)
        .collect()
}

fn oak(m: &mut Model) -> MaterialId {
    m.add_material(
        Material::new("Oak", [0.6, 0.5, 0.3, 1.0]),
        &mut ModelEdit::new(),
    )
}

// -- which end moves ----------------------------------------------------------------------

#[test]
fn a_board_grows_and_shrinks_from_the_end_that_is_not_held() {
    // (hold, change, where the board then starts and ends along x; it starts as 3 to 4)
    let cases = [
        (Hold::Start, 0.25, 3.0, 4.25),
        (Hold::Start, -0.25, 3.0, 3.75),
        (Hold::End, 0.25, 2.75, 4.0),
        (Hold::End, -0.25, 3.25, 4.0),
        (Hold::Center, 0.5, 2.75, 4.25),
        (Hold::Center, -0.5, 3.25, 3.75),
    ];
    for (hold, change, lo, hi) in cases {
        let (mut m, b, _) = setup();
        let at = DMat4::from_translation(v(3.0, 2.0, 1.0));
        let i = place(&mut m, &board(b, 1.0), at);
        resize(&mut m, i, along(hold, change));
        assert_span(&m, i, DVec3::X, lo, hi);
        assert_span(&m, i, DVec3::Y, 2.0, 2.0 + W);
        assert_span(&m, i, DVec3::Z, 1.0, 1.0 + T);
        near(stored(&m, i).0, 1.0 + change);
        near(m.part_size(i).unwrap().x, 1.0 + change);
    }
}

#[test]
fn a_panel_changes_its_length_or_its_width() {
    let (mut m, _, s) = setup();
    let i = place(&mut m, &panel(s, 1.0, 0.5), DMat4::IDENTITY);
    resize(&mut m, i, along(Hold::End, 0.2));
    assert_span(&m, i, DVec3::X, -0.2, 1.0);
    assert_span(&m, i, DVec3::Y, 0.0, 0.5);
    resize(&mut m, i, across(Hold::End, 0.1));
    assert_span(&m, i, DVec3::X, -0.2, 1.0);
    assert_span(&m, i, DVec3::Y, -0.1, 0.5);
    resize(&mut m, i, across(Hold::Start, 0.1));
    assert_span(&m, i, DVec3::Y, -0.1, 0.6);
    resize(&mut m, i, across(Hold::Center, -0.2));
    assert_span(&m, i, DVec3::Y, 0.0, 0.5);
    let (length, width) = stored(&m, i);
    near(length, 1.2);
    near(width.unwrap(), 0.5);
}

#[test]
fn a_turned_and_mirrored_part_resizes_along_itself() {
    let (mut m, b, _) = setup();
    // Definition x runs along +y and definition y along +x: a mirrored board.
    let at = DMat4::from_cols(
        v(0.0, 1.0, 0.0).extend(0.0),
        v(1.0, 0.0, 0.0).extend(0.0),
        v(0.0, 0.0, 1.0).extend(0.0),
        v(5.0, 6.0, 7.0).extend(1.0),
    );
    assert!(at.determinant() < 0.0);
    let i = place(&mut m, &board(b, 1.0), at);
    resize(&mut m, i, along(Hold::End, 0.5));
    assert_span(&m, i, DVec3::Y, 5.5, 7.0);
    assert_span(&m, i, DVec3::X, 5.0, 5.0 + W);
    assert_span(&m, i, DVec3::Z, 7.0, 7.0 + T);
    assert!(instance(&m, i).transform.determinant() < 0.0);
}

#[test]
fn holding_the_start_leaves_the_transform_alone() {
    let (mut m, b, _) = setup();
    let at = DMat4::from_translation(v(0.1, 0.2, 0.3)) * DMat4::from_rotation_z(0.7);
    let i = place(&mut m, &board(b, 1.0), at);
    resize(&mut m, i, along(Hold::Start, 0.3));
    assert_eq!(instance(&m, i).transform, at);
}

// -- end cuts and profiles ----------------------------------------------------------------

#[test]
fn end_cuts_keep_their_angles_and_the_held_end_its_corners() {
    let (mut m, b, _) = setup();
    for (hold, held, moved, by) in [
        (Hold::Start, [0, 3, 4, 7], [1, 2, 5, 6], 0.4),
        (Hold::End, [1, 2, 5, 6], [0, 3, 4, 7], -0.4),
    ] {
        let i = place(&mut m, &mitered(b, 1.0, 45.0, -30.0), DMat4::IDENTITY);
        let before = corners(&m, i);
        resize(&mut m, i, along(hold, 0.4));
        let after = corners(&m, i);
        for k in held {
            assert!((after[k] - before[k]).length() <= 1e-12, "corner {k} moved");
        }
        for k in moved {
            let want = before[k] + v(by, 0.0, 0.0);
            assert!((after[k] - want).length() <= 1e-12, "corner {k}");
        }
        let PartParams::Board(p) = values(&m, i) else {
            panic!("a panel");
        };
        assert_eq!(p.ends, [EndCut::new(45.0, 0.0), EndCut::new(-30.0, 0.0)]);
    }
}

#[test]
fn a_ripped_and_planed_board_keeps_those_values() {
    let (mut m, b, _) = setup();
    let mut p = BoardParams::new(b, 1.0);
    p.rip = Some(0.05);
    p.planed = Some(0.03);
    let i = place(&mut m, &p.clone().into(), DMat4::IDENTITY);
    resize(&mut m, i, along(Hold::Start, 0.5));
    p.length = 1.5;
    assert_eq!(values(&m, i), p.into());
}

#[test]
fn a_board_of_profiled_stock_keeps_its_outline_and_cuts() {
    let mut m = Model::new();
    let mut item = StockItem::board("Trim", 0.02, 0.08);
    item.profile = Some(vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.08, 0.0),
        DVec2::new(0.08, 0.02),
        DVec2::new(0.05, 0.008),
        DVec2::new(0.0, 0.01),
    ]);
    let s = m.add_stock_item(item, &mut ModelEdit::new()).unwrap();
    let i = place(&mut m, &mitered(s, 1.0, 45.0, 45.0), DMat4::IDENTITY);
    // A second one, so that the first resize makes a new definition and the next doesn't.
    place(&mut m, &mitered(s, 1.0, 45.0, 45.0), DMat4::IDENTITY);
    for change in [0.5, 0.25] {
        let before = corners(&m, i);
        resize(&mut m, i, along(Hold::End, change));
        let after = corners(&m, i);
        assert_eq!(after.len(), 10);
        for k in 0..5 {
            assert!((after[k] - before[k] + v(change, 0.0, 0.0)).length() <= 1e-12);
            assert!((after[k + 5] - before[k + 5]).length() <= 1e-12);
        }
    }
    near(stored(&m, i).0, 1.75);
}

// -- which definition, what is kept -------------------------------------------------------

#[test]
fn the_only_copy_is_resized_in_place() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let d = def_of(&m, i);
    let body = BodyId::Definition(d);
    let oak = oak(&mut m);
    paint(&mut m, d, 1, oak);
    paint(&mut m, d, 4, oak);
    let mut e = ModelEdit::new();
    let note = AttrValue::Bool(true);
    m.set_attr(d, "shop.note", note.clone(), &mut e).unwrap();
    m.add_guide(body, Guide::Point(v(0.1, 0.0, 0.0)), &mut e)
        .unwrap();
    let ids = |m: &Model| {
        let g = m.body(body).unwrap().geometry();
        (
            g.vertices().map(|(id, _)| id).collect::<Vec<_>>(),
            g.edges().map(|(id, _)| id).collect::<Vec<_>>(),
            g.faces().map(|(id, _)| id).collect::<Vec<_>>(),
        )
    };
    let (before, look, info) = (ids(&m), painted(&m, d), m.definition(d).cloned());
    resize(&mut m, i, along(Hold::End, 0.5));
    assert_eq!(def_of(&m, i), d);
    assert_eq!(ids(&m), before);
    assert_eq!(painted(&m, d), look);
    assert_eq!(m.definition(d).cloned(), info);
    assert_eq!(m.attr(d, "shop.note"), Some(&note));
    assert_eq!(m.body(body).unwrap().guides().iter().count(), 1);
    assert_eq!(m.board_definitions().count(), 1);
}

#[test]
fn a_sibling_keeps_its_size_and_the_paint_goes_along() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let j = place(&mut m, &board(b, 1.0), DMat4::from_translation(DVec3::Y));
    let shared = def_of(&m, i);
    assert_eq!(def_of(&m, j), shared);
    let oak = oak(&mut m);
    paint(&mut m, shared, 1, oak);
    paint(&mut m, shared, 4, oak);
    let look = painted(&m, shared);
    let sibling = (instance(&m, j).clone(), corners(&m, j));
    resize(&mut m, i, along(Hold::Start, 0.5));
    let own = def_of(&m, i);
    assert_ne!(own, shared);
    assert_eq!(painted(&m, own), look);
    assert_eq!((instance(&m, j).clone(), corners(&m, j)), sibling);
    // The same resize of the other one joins them again, and the empty definition goes.
    resize(&mut m, j, along(Hold::Start, 0.5));
    assert_eq!(def_of(&m, j), own);
    assert_eq!(m.definition(shared), None);
    assert_eq!(painted(&m, own), look);
}

#[test]
fn a_size_another_board_has_shares_its_definition() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let j = place(&mut m, &board(b, 1.5), DMat4::from_translation(DVec3::Y));
    let (old, target) = (def_of(&m, i), def_of(&m, j));
    resize(&mut m, i, along(Hold::Start, 0.5));
    assert_eq!(def_of(&m, i), target);
    assert_eq!(m.definition(old), None);
}

#[test]
fn the_held_end_stays_exactly_when_the_shared_length_differs_a_little() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let near_miss = 1.5 + LINEAR_TOL * 0.6;
    let j = place(
        &mut m,
        &board(b, near_miss),
        DMat4::from_translation(DVec3::Y),
    );
    resize(&mut m, i, along(Hold::End, 0.5));
    assert_eq!(def_of(&m, i), def_of(&m, j));
    assert_span(&m, i, DVec3::X, 1.0 - near_miss, 1.0);
}

#[test]
fn the_instance_keeps_its_name_material_and_tag() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    place(&mut m, &board(b, 1.0), DMat4::from_translation(DVec3::Y));
    let mut e = ModelEdit::new();
    let mut named = instance(&m, i).clone();
    named.name = "Left leg".into();
    named.material = Some(oak(&mut m));
    m.set_instance(BodyId::Root, i, named.clone(), &mut e)
        .unwrap();
    let tag = m.add_tag("Legs", &mut e).unwrap();
    m.assign_tag(i, Some(tag), &mut e).unwrap();
    resize(&mut m, i, along(Hold::End, 0.5));
    let now = instance(&m, i);
    assert_eq!((&now.name, now.material), (&named.name, named.material));
    assert_eq!(m.instance_tag(i), Some(tag));
}

#[test]
fn a_part_inside_another_definition_resizes_there() {
    let (mut m, b, _) = setup();
    let mut e = ModelEdit::new();
    let outer = m.add_definition(
        DefinitionInfo {
            name: "Frame".into(),
            group: false,
        },
        &mut e,
    );
    let body = BodyId::Definition(outer);
    let i = m
        .add_board(body, &board(b, 1.0), DMat4::IDENTITY, &mut e)
        .unwrap();
    // The frame is placed twice as large: the change is still in the frame's coordinates.
    let frame = Instance {
        definition: outer,
        transform: DMat4::from_scale(DVec3::splat(2.0)),
        name: String::new(),
        material: None,
    };
    m.add_instance(BodyId::Root, frame, &mut e).unwrap();
    resize(&mut m, i, along(Hold::End, 0.5));
    let now = m.body(body).unwrap().instance(i).unwrap();
    assert_eq!(now.transform, DMat4::from_translation(v(-0.5, 0.0, 0.0)));
    near(m.part_size(i).unwrap().x, 1.5);
}

#[test]
fn a_board_with_lines_drawn_on_it_becomes_a_clean_one() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let body = BodyId::Definition(def_of(&m, i));
    m.edit_geometry(body, &mut ModelEdit::new(), |ctx, edit| {
        let p = ctx.insert_vertex(v(0.2, 0.02, T), edit);
        let q = ctx.insert_vertex(v(0.4, 0.02, T), edit);
        ctx.insert_edge(p, q, edit).unwrap();
    })
    .unwrap();
    // `resize` checks that the shape is exactly the values' own.
    resize(&mut m, i, along(Hold::End, 0.5));
    assert_span(&m, i, DVec3::X, -0.5, 1.0);
}

// -- parts already scaled by hand ---------------------------------------------------------

#[test]
fn part_size_counts_the_instances_scale() {
    let (mut m, b, s) = setup();
    let at = DMat4::from_rotation_z(0.5) * DMat4::from_scale(v(-2.0, 1.5, 0.5));
    let i = place(&mut m, &board(b, 1.0), at);
    let got = m.part_size(i).unwrap();
    assert!((got - v(2.0, 1.5 * W, 0.5 * T)).abs().max_element() <= 1e-12);
    let j = place(&mut m, &panel(s, 1.0, 0.5), DMat4::IDENTITY);
    assert_eq!(m.part_size(j), Ok(v(1.0, 0.5, SHEET.z)));
}

#[test]
fn resizing_a_stretched_board_moves_the_stretch_into_its_stored_length() {
    for (hold, lo, hi) in [
        (Hold::Start, 1.0, 3.5),
        (Hold::End, 0.5, 3.0),
        (Hold::Center, 0.75, 3.25),
    ] {
        let (mut m, b, _) = setup();
        let at = DMat4::from_translation(v(1.0, 0.0, 0.0)) * DMat4::from_scale(v(2.0, 1.5, 1.0));
        let i = place(&mut m, &board(b, 1.0), at);
        assert_span(&m, i, DVec3::X, 1.0, 3.0);
        resize(&mut m, i, along(hold, 0.5));
        near(stored(&m, i).0, 2.5);
        assert_span(&m, i, DVec3::X, lo, hi);
        // The stretch across the board isn't this resize's business.
        assert_span(&m, i, DVec3::Y, 0.0, 1.5 * W);
        let t = instance(&m, i).transform;
        near(t.x_axis.truncate().length(), 1.0);
        near(t.y_axis.truncate().length(), 1.5);
    }
}

#[test]
fn only_the_resized_axis_of_a_stretched_panel_is_taken_in() {
    let (mut m, _, s) = setup();
    let at = DMat4::from_scale(v(1.5, 2.0, 1.0));
    let i = place(&mut m, &panel(s, 1.0, 0.4), at);
    resize(&mut m, i, across(Hold::Start, 0.1));
    let (length, width) = stored(&m, i);
    near(length, 1.0);
    near(width.unwrap(), 0.9);
    assert_eq!(m.part_size(i).map(|size| size.x), Ok(1.5));
    assert_span(&m, i, DVec3::X, 0.0, 1.5);
    assert_span(&m, i, DVec3::Y, 0.0, 0.9);
}

#[test]
fn a_stretched_board_brought_back_to_its_stored_length_loses_only_the_stretch() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::from_scale(v(2.0, 1.0, 1.0)));
    let d = def_of(&m, i);
    resize(&mut m, i, along(Hold::End, -1.0));
    assert_eq!(def_of(&m, i), d);
    assert_span(&m, i, DVec3::X, 1.0, 2.0);
}

// -- preview, limits, errors --------------------------------------------------------------

#[test]
fn the_preview_is_what_the_resize_does() {
    let (mut m, b, _) = setup();
    let at = DMat4::from_rotation_z(0.4) * DMat4::from_scale(v(-1.5, 1.0, 1.0));
    let i = place(&mut m, &mitered(b, 1.0, 45.0, 10.0), at);
    for hold in [Hold::Start, Hold::End, Hold::Center] {
        let how = along(hold, 0.3);
        let before = m.clone();
        let (params, transform) = m.resized_part(i, &how).unwrap();
        assert_eq!(m, before);
        resize(&mut m, i, how);
        assert_eq!(values(&m, i), params);
        assert!(instance(&m, i).transform.abs_diff_eq(transform, 1e-12));
    }
}

#[test]
fn a_change_within_the_tolerance_does_nothing() {
    let (mut m, b, _) = setup();
    let at = DMat4::from_scale(v(2.0, 1.0, 1.0));
    let i = place(&mut m, &board(b, 1.0), at);
    for change in [0.0, LINEAR_TOL * 0.5, -LINEAR_TOL * 0.5] {
        let how = along(Hold::End, change);
        assert_eq!(m.resized_part(i, &how), Ok((board(b, 1.0), at)));
        assert!(resize(&mut m, i, how).is_empty());
    }
}

#[test]
fn a_board_may_not_shrink_away_nor_its_cuts_meet() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    refused(&mut m, i, along(Hold::Start, -1.0), ModelError::BadBoard);
    refused(&mut m, i, along(Hold::End, -1.5), ModelError::BadBoard);
    // 45 degrees both ways along the back takes the width twice.
    let j = place(&mut m, &mitered(b, 1.0, 45.0, 45.0), DMat4::IDENTITY);
    let shortest = 2.0 * W;
    let too_far = along(Hold::End, shortest - 1.0);
    refused(&mut m, j, too_far, ModelError::BadBoard);
    resize(&mut m, j, along(Hold::End, shortest + 0.001 - 1.0));
}

#[test]
fn a_panel_may_not_outgrow_its_sheet() {
    let (mut m, _, s) = setup();
    let i = place(&mut m, &panel(s, 2.0, 1.0), DMat4::IDENTITY);
    refused(&mut m, i, along(Hold::Start, 0.5), ModelError::BadBoard);
    refused(&mut m, i, across(Hold::Center, 0.3), ModelError::BadBoard);
    resize(&mut m, i, along(Hold::Start, SHEET.x - 2.0));
    // Its real length counts, not the stored one.
    let at = DMat4::from_scale(v(2.0, 1.0, 1.0));
    let j = place(&mut m, &panel(s, 1.2, 1.0), at);
    refused(&mut m, j, along(Hold::Start, 0.1), ModelError::BadBoard);
}

#[test]
fn what_can_not_be_resized() {
    let (mut m, b, s) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let j = place(&mut m, &panel(s, 1.0, 0.5), DMat4::IDENTITY);
    refused(&mut m, i, across(Hold::Start, 0.01), ModelError::BadBoard);
    for change in [f64::NAN, f64::INFINITY] {
        refused(&mut m, j, along(Hold::Start, change), ModelError::BadBoard);
    }
    let d = def_of(&m, i);
    m.turn_freeform(d, &mut ModelEdit::new()).unwrap();
    refused(&mut m, i, across(Hold::Start, 0.1), ModelError::NotBoard(d));
    assert_eq!(m.part_size(i), Err(ModelError::NotBoard(d)));
    m.remove_instance(BodyId::Root, i, &mut ModelEdit::new())
        .unwrap();
    refused(
        &mut m,
        i,
        along(Hold::Start, 0.1),
        ModelError::UnknownInstance(i),
    );
    assert_eq!(m.part_size(i), Err(ModelError::UnknownInstance(i)));
}

// -- the cut list -------------------------------------------------------------------------

#[test]
fn the_cut_list_shows_the_stored_length() {
    let (mut m, b, _) = setup();
    let at = DMat4::from_scale(v(2.0, 1.0, 1.0));
    let i = place(&mut m, &board(b, 1.0), at);
    resize(&mut m, i, along(Hold::End, 0.25));
    let rows = cut_list(&m, &Scope::Model);
    assert_eq!(rows.len(), 1);
    let off = rows[0].size - v(2.25, W, T);
    assert!(off.abs().max_element() <= 1e-12, "{rows:?}");
    near(stored(&m, i).0, 2.25);
}
