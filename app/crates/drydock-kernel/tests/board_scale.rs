// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Box scaling with boards and panels in the selection (`docs/specs/m21-stock-scale-box.md`):
//! the change along a part's length, and a panel's width, goes into its stored size; end cuts
//! and paint are kept; everything else is scaled as before.

use drydock_kernel::board::*;
use drydock_kernel::board_scale::*;
use drydock_kernel::cutlist::{Scope, cut_list};
use drydock_kernel::model::*;
use drydock_kernel::select::{Entity, instance_segments};
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::scale::*;
use drydock_kernel::tools::{Input, Target};
use drydock_kernel::topology::FaceId;
use drydock_kernel::transform::{TransformError, transform};
use drydock_kernel::units::Unit;
use glam::{DMat4, DQuat, DVec3};

mod transform_common;
use transform_common::{cube, positions, v};

const T: f64 = 0.0381;
const W: f64 = 0.0889;
const SHEET: DVec3 = DVec3::new(2.4384, 1.2192, 0.018);
const REFUSED: TransformError = TransformError::Model(ModelError::BadBoard);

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

/// The stored length, and a panel's width.
fn stored(m: &Model, i: InstanceId) -> (f64, Option<f64>) {
    match values(m, i) {
        PartParams::Board(p) => (p.length, None),
        PartParams::Panel(p) => (p.length, Some(p.width)),
    }
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v(x, y, z))
}

/// Scaling by `factors` about `fixed`.
fn about(fixed: DVec3, factors: DVec3) -> DMat4 {
    DMat4::from_translation(fixed) * DMat4::from_scale(factors) * DMat4::from_translation(-fixed)
}

fn all(parts: &[InstanceId]) -> Vec<Entity> {
    parts.iter().map(|&i| Entity::Instance(i)).collect()
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-9, "got {got}, want {want}");
}

#[track_caller]
fn near_matrix(got: DMat4, want: DMat4) {
    assert!(got.abs_diff_eq(want, 1e-9), "got {got}\nwant {want}");
}

/// The instance's corners where it is placed.
fn corners(m: &Model, i: InstanceId) -> Vec<DVec3> {
    let g = m.body(BodyId::Definition(def_of(m, i))).unwrap().geometry();
    let t = instance(m, i).transform;
    g.vertices()
        .map(|(_, vertex)| t.transform_point3(vertex.position))
        .collect()
}

#[track_caller]
fn assert_span(m: &Model, i: InstanceId, direction: DVec3, lo: f64, hi: f64) {
    let (a, b) = corners(m, i)
        .iter()
        .map(|p| p.dot(direction))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    near(a, lo);
    near(b, hi);
}

/// Every definition is a clean solid of the shape its values say, and no two match.
#[track_caller]
fn assert_sound(m: &Model) {
    assert!(m.validate().is_empty(), "{:?}", m.validate());
    let boards: Vec<_> = m.board_definitions().collect();
    for (k, (d, p)) in boards.iter().enumerate() {
        assert!(check_body(m, BodyId::Definition(*d)).unwrap().is_clean());
        let ends = match p {
            PartParams::Board(p) => p.ends,
            PartParams::Panel(_) => [EndCut::SQUARE; 2],
        };
        let want = board_corners(m.board_size(p).unwrap(), &ends);
        let g = m.body(BodyId::Definition(*d)).unwrap().geometry();
        assert_eq!(g.vertex_count(), want.len());
        for ((_, vertex), want) in g.vertices().zip(&want) {
            assert!((vertex.position - *want).length() <= 1e-9);
        }
        for (other, q) in &boards[k + 1..] {
            assert!(!params_match(p, q), "{d:?} and {other:?} match");
        }
    }
}

/// Scale in the root, check the model, and check the one undo step both ways.
#[track_caller]
fn scale(m: &mut Model, selection: &[Entity], matrix: DMat4) {
    let before = m.clone();
    let mut undo = UndoStack::new();
    scale_selection(m, BodyId::Root, selection, matrix, &mut undo, "Scale").unwrap();
    assert_sound(m);
    assert_eq!(undo.undo_count(), 1);
    let after = m.clone();
    undo.undo(m).unwrap();
    assert_eq!(*m, before);
    undo.redo(m).unwrap();
    assert_eq!(*m, after);
}

#[track_caller]
fn refused(m: &mut Model, selection: &[Entity], matrix: DMat4, error: TransformError) {
    let before = m.clone();
    let mut undo = UndoStack::new();
    assert_eq!(
        scale_selection(m, BodyId::Root, selection, matrix, &mut undo, "Scale"),
        Err(error)
    );
    assert_eq!(*m, before);
    assert_eq!(undo.undo_count(), 0);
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

/// A line drawn on top of the part's definition.
fn draw_on(m: &mut Model, i: InstanceId) {
    let body = BodyId::Definition(def_of(m, i));
    m.edit_geometry(body, &mut ModelEdit::new(), |ctx, edit| {
        let p = ctx.insert_vertex(v(0.2, 0.02, T), edit);
        let q = ctx.insert_vertex(v(0.4, 0.02, T), edit);
        ctx.insert_edge(p, q, edit).unwrap();
    })
    .unwrap();
}

// -- what goes into the stored size ------------------------------------------------------

#[test]
fn a_boards_length_follows_the_box() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), at(3.0, 2.0, 1.0));
    scale(
        &mut m,
        &all(&[i]),
        about(v(2.0, 2.0, 1.0), v(1.5, 1.0, 1.0)),
    );
    near(stored(&m, i).0, 1.5);
    near_matrix(instance(&m, i).transform, at(3.5, 2.0, 1.0));
    assert_span(&m, i, DVec3::X, 3.5, 5.0);
    assert_span(&m, i, DVec3::Y, 2.0, 2.0 + W);
}

#[test]
fn across_a_board_the_box_stretches_it_as_before() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), at(1.0, 0.0, 0.0));
    let (old, before) = (values(&m, i), instance(&m, i).transform);
    let matrix = about(DVec3::ZERO, v(1.0, 2.0, 3.0));
    scale(&mut m, &all(&[i]), matrix);
    assert_eq!(values(&m, i), old);
    assert_eq!(instance(&m, i).transform, matrix * before);
    assert_span(&m, i, DVec3::Y, 0.0, 2.0 * W);
    assert_span(&m, i, DVec3::Z, 0.0, 3.0 * T);
}

#[test]
fn a_uniform_scale_stores_the_length_and_stretches_the_rest() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, DVec3::splat(2.0)));
    near(stored(&m, i).0, 2.0);
    near_matrix(
        instance(&m, i).transform,
        DMat4::from_scale(v(1.0, 2.0, 2.0)),
    );
    let size = m.part_size(i).unwrap();
    assert!((size - v(2.0, 2.0 * W, 2.0 * T)).length() <= 1e-9);
}

#[test]
fn a_panels_length_and_width_follow_the_box() {
    let (mut m, _, s) = setup();
    let i = place(&mut m, &panel(s, 1.0, 0.5), DMat4::IDENTITY);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(1.5, 1.2, 2.0)));
    let (length, width) = stored(&m, i);
    near(length, 1.5);
    near(width.unwrap(), 0.6);
    near_matrix(
        instance(&m, i).transform,
        DMat4::from_scale(v(1.0, 1.0, 2.0)),
    );
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(1.0, 0.5, 1.0)));
    near(stored(&m, i).0, 1.5);
    near(stored(&m, i).1.unwrap(), 0.3);
}

#[test]
fn an_upright_board_follows_the_blue_axis() {
    let (mut m, b, _) = setup();
    let up = DMat4::from_rotation_y(-std::f64::consts::FRAC_PI_2);
    let i = place(&mut m, &board(b, 1.0), up);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(1.0, 1.0, 1.25)));
    near(stored(&m, i).0, 1.25);
    near_matrix(instance(&m, i).transform, up);
    assert_span(&m, i, DVec3::Z, 0.0, 1.25);
}

#[test]
fn end_cuts_keep_their_angles_and_the_long_points_follow_the_box() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &mitered(b, 1.0, 45.0, -45.0), DMat4::IDENTITY);
    scale(
        &mut m,
        &all(&[i]),
        about(v(1.0, 0.0, 0.0), v(2.0, 1.0, 1.0)),
    );
    let PartParams::Board(p) = values(&m, i) else {
        panic!("a board");
    };
    near(p.length, 2.0);
    assert_eq!(p.ends, [EndCut::new(45.0, 0.0), EndCut::new(-45.0, 0.0)]);
    assert_span(&m, i, DVec3::X, -1.0, 1.0);
}

#[test]
fn a_negative_factor_mirrors_the_part() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(-1.0, 1.0, 1.0)));
    near(stored(&m, i).0, 1.0);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(-1.5, 1.0, 1.0)));
    near(stored(&m, i).0, 1.5);
    near_matrix(instance(&m, i).transform, DMat4::IDENTITY);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(-2.0, 1.0, 1.0)));
    near(stored(&m, i).0, 3.0);
    near_matrix(
        instance(&m, i).transform,
        DMat4::from_scale(v(-1.0, 1.0, 1.0)),
    );
}

/// A board at 30 degrees in a box scaled one way leans, as before; its long edge has the stored
/// length and both its ends are where the box puts them.
#[test]
fn a_board_at_an_angle_stores_the_length_of_its_long_edge() {
    let (mut m, b, _) = setup();
    let t = at(1.0, 1.0, 0.0) * DMat4::from_quat(DQuat::from_rotation_z(30f64.to_radians()));
    let i = place(&mut m, &board(b, 1.0), t);
    let matrix = about(v(0.0, 1.0, 0.0), v(2.0, 1.0, 1.0));
    let want: Vec<DVec3> = corners(&m, i)
        .iter()
        .map(|&p| matrix.transform_point3(p))
        .collect();
    scale(&mut m, &all(&[i]), matrix);
    near(stored(&m, i).0, (3.0f64 + 0.25).sqrt());
    near(instance(&m, i).transform.x_axis.length(), 1.0);
    for (got, want) in corners(&m, i).iter().zip(want) {
        assert!((*got - want).length() <= 1e-9, "{got} {want}");
    }
}

#[test]
fn a_part_stretched_before_loses_the_stretch_along_a_scaled_axis_only() {
    let (mut m, _, s) = setup();
    let start = DMat4::from_scale(v(1.5, 1.2, 1.0));
    let i = place(&mut m, &panel(s, 1.0, 0.5), start);
    // Only the thickness: nothing goes into the stored size.
    let thicker = about(DVec3::ZERO, v(1.0, 1.0, 2.0));
    scale(&mut m, &all(&[i]), thicker);
    assert_eq!(stored(&m, i), (1.0, Some(0.5)));
    assert_eq!(instance(&m, i).transform, thicker * start);
    // The length: all its stretch goes in, the width's stays.
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(1.2, 1.0, 1.0)));
    near(stored(&m, i).0, 1.8);
    near(stored(&m, i).1.unwrap(), 0.5);
    near_matrix(
        instance(&m, i).transform,
        DMat4::from_scale(v(1.0, 1.2, 2.0)),
    );
}

#[test]
fn a_stretched_part_scaled_back_to_its_stored_size_keeps_its_definition() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::from_scale(v(2.0, 1.0, 1.0)));
    let old = def_of(&m, i);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(0.5, 1.0, 1.0)));
    assert_eq!(def_of(&m, i), old);
    near(stored(&m, i).0, 1.0);
    near_matrix(instance(&m, i).transform, DMat4::IDENTITY);
}

#[test]
fn the_cut_list_and_part_size_agree() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(2.25, 1.0, 1.0)));
    let rows = cut_list(&m, &Scope::Model);
    assert_eq!(rows.len(), 1);
    assert!((rows[0].size - v(2.25, W, T)).length() <= 1e-9);
    near(m.part_size(i).unwrap().x, 2.25);
}

// -- with other things in the selection ----------------------------------------------------

#[test]
fn everything_else_in_the_selection_is_scaled_as_before() {
    let (mut m, b, _) = setup();
    let faces = cube(&mut m);
    let mut e = ModelEdit::new();
    let info = DefinitionInfo {
        name: "Frame".into(),
        group: true,
    };
    let frame = m.add_definition(info, &mut e);
    let nested = m
        .add_board(
            BodyId::Definition(frame),
            &board(b, 0.7),
            DMat4::IDENTITY,
            &mut e,
        )
        .unwrap();
    let group = Instance {
        definition: frame,
        transform: at(0.0, 3.0, 0.0),
        name: String::new(),
        material: None,
    };
    let group = m.add_instance(BodyId::Root, group, &mut e).unwrap();
    let i = place(&mut m, &board(b, 1.0), at(0.0, 2.0, 0.0));
    let left_out = place(&mut m, &board(b, 1.0), at(0.0, 4.0, 0.0));
    let same = instance(&m, left_out).clone();

    let mut selection: Vec<Entity> = faces.into_iter().map(Entity::Face).collect();
    selection.extend(all(&[group, i]));
    let matrix = about(DVec3::ZERO, v(2.0, 1.0, 1.0));
    scale(&mut m, &selection, matrix);

    near(stored(&m, i).0, 2.0);
    let far = positions(&m).iter().map(|p| p.x).fold(0.0, f64::max);
    near(far, 2.0);
    // A group is stretched whole; the board inside keeps its values and its place in it.
    assert_eq!(instance(&m, group).transform, matrix * at(0.0, 3.0, 0.0));
    let inside = m
        .body(BodyId::Definition(frame))
        .unwrap()
        .instance(nested)
        .unwrap();
    assert_eq!(inside.transform, DMat4::IDENTITY);
    let PartParams::Board(p) = m.board_params(inside.definition).unwrap() else {
        panic!("a board");
    };
    near(p.length, 0.7);
    // A copy that isn't selected keeps everything.
    assert_eq!(*instance(&m, left_out), same);
    near(stored(&m, left_out).0, 1.0);
}

#[test]
fn a_selection_without_stock_is_scaled_as_transform_does() {
    let mut m = Model::new();
    let selection: Vec<Entity> = cube(&mut m).into_iter().map(Entity::Face).collect();
    let mut other = m.clone();
    let matrix = about(v(1.0, 1.0, 1.0), v(2.0, -1.0, 0.5));
    scale(&mut m, &selection, matrix);
    let mut undo = UndoStack::new();
    transform(&mut other, BodyId::Root, &selection, matrix, &mut undo, "").unwrap();
    assert_eq!(m, other);
}

#[test]
fn parts_inside_an_open_group_are_scaled_there() {
    let (mut m, b, _) = setup();
    let mut e = ModelEdit::new();
    let info = DefinitionInfo {
        name: "Frame".into(),
        group: true,
    };
    let body = BodyId::Definition(m.add_definition(info, &mut e));
    let i = m
        .add_board(body, &board(b, 1.0), DMat4::IDENTITY, &mut e)
        .unwrap();
    let matrix = about(DVec3::ZERO, v(2.0, 1.0, 1.0));
    let mut undo = UndoStack::new();
    scale_selection(&mut m, body, &all(&[i]), matrix, &mut undo, "Scale").unwrap();
    near(m.part_size(i).unwrap().x, 2.0);
    let placed = m.body(body).unwrap().instance(i).unwrap();
    near_matrix(placed.transform, DMat4::IDENTITY);
}

// -- shared definitions and paint ----------------------------------------------------------

#[test]
fn copies_scaled_alike_keep_their_definition() {
    let (mut m, b, s) = setup();
    for params in [board(b, 1.0), panel(s, 1.0, 0.5)] {
        let legs = [0.0, 0.7, 1.9].map(|x| place(&mut m, &params, at(x, x, 0.0)));
        let leg = def_of(&m, legs[0]);
        let info = DefinitionInfo {
            name: "Leg".into(),
            group: false,
        };
        m.set_definition(leg, info, &mut ModelEdit::new()).unwrap();
        let oak = paint(&mut m, leg, "Oak");
        // Both of a panel's sizes change.
        scale(&mut m, &all(&legs), about(DVec3::ZERO, v(1.5, 1.2, 1.0)));
        for i in legs {
            assert_eq!(def_of(&m, i), leg);
            near(stored(&m, i).0, 1.5);
            assert_eq!(painted(&m, i), Some(oak));
        }
        assert_eq!(m.definition(leg).unwrap().name, "Leg");
    }
}

#[test]
fn a_copy_outside_the_selection_keeps_the_old_definition() {
    let (mut m, b, _) = setup();
    let parts = [0.0, 1.0, 2.0].map(|y| place(&mut m, &board(b, 1.0), at(0.0, y, 0.0)));
    let old = def_of(&m, parts[0]);
    let oak = paint(&mut m, old, "Oak");
    scale(
        &mut m,
        &all(&parts[..2]),
        about(DVec3::ZERO, v(2.0, 1.0, 1.0)),
    );
    assert_eq!(def_of(&m, parts[2]), old);
    assert_eq!(def_of(&m, parts[0]), def_of(&m, parts[1]));
    assert_eq!(painted(&m, parts[0]), Some(oak));
}

/// Each part takes the size the next one had: they keep their own definitions and paint.
#[test]
fn parts_that_take_each_others_old_sizes_keep_their_own_paint() {
    for factor in [2.0, 0.5] {
        for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
            let (mut m, b, _) = setup();
            let parts = [1.0, 2.0, 4.0].map(|l| place(&mut m, &board(b, l), at(0.0, l, 0.0)));
            let definitions = parts.map(|i| def_of(&m, i));
            let paints = [0, 1, 2].map(|k| paint(&mut m, definitions[k], ["R", "G", "B"][k]));
            let given = order.map(|k| parts[k]);
            scale(
                &mut m,
                &all(&given),
                about(DVec3::ZERO, v(factor, 1.0, 1.0)),
            );
            for (k, long) in [1.0, 2.0, 4.0].into_iter().enumerate() {
                near(stored(&m, parts[k]).0, long * factor);
                assert_eq!(def_of(&m, parts[k]), definitions[k], "{order:?}");
                assert_eq!(painted(&m, parts[k]), Some(paints[k]), "{order:?}");
            }
        }
    }
}

/// Length and width change in one go: the panel never takes the paint of one that has only its
/// new length.
#[test]
fn a_panel_never_passes_through_another_panels_size() {
    let (mut m, _, s) = setup();
    let i = place(&mut m, &panel(s, 1.0, 0.5), DMat4::IDENTITY);
    let long = place(&mut m, &panel(s, 1.5, 0.5), at(0.0, 2.0, 0.0));
    let wide = place(&mut m, &panel(s, 1.0, 0.75), at(0.0, 4.0, 0.0));
    let (own, one, two) = (def_of(&m, i), def_of(&m, long), def_of(&m, wide));
    let oak = paint(&mut m, own, "Oak");
    paint(&mut m, one, "Red");
    paint(&mut m, two, "Blue");
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(1.5, 1.5, 1.0)));
    assert_eq!(def_of(&m, i), own);
    assert_eq!(painted(&m, i), Some(oak));
}

#[test]
fn lines_drawn_on_a_board_stay_only_when_its_length_does() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    draw_on(&mut m, i);
    let matrix = about(DVec3::ZERO, v(1.0, 2.0, 1.0));
    let mut undo = UndoStack::new();
    scale_selection(&mut m, BodyId::Root, &all(&[i]), matrix, &mut undo, "Scale").unwrap();
    assert_eq!(corners(&m, i).len(), 10);
    // `scale` checks that the shape is exactly the values' own.
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(2.0, 1.0, 1.0)));
    near(stored(&m, i).0, 2.0);
}

// -- refusals ------------------------------------------------------------------------------

#[test]
fn a_part_that_can_not_have_the_size_stops_the_whole_scale() {
    let (mut m, b, s) = setup();
    let sheet = place(&mut m, &panel(s, 2.0, 0.5), DMat4::IDENTITY);
    let cut = place(&mut m, &mitered(b, 0.3, 45.0, 45.0), at(0.0, 1.0, 0.0));
    let plain = place(&mut m, &board(b, 1.0), at(0.0, 2.0, 0.0));
    let faces: Vec<Entity> = cube(&mut m).into_iter().map(Entity::Face).collect();
    let longer = about(DVec3::ZERO, v(1.5, 1.0, 1.0));
    let shorter = about(DVec3::ZERO, v(0.5, 1.0, 1.0));
    for (bad, matrix) in [(sheet, longer), (cut, shorter)] {
        let mut selection = faces.clone();
        selection.extend(all(&[plain, bad]));
        assert_eq!(m.scaled_part(bad, matrix), Err(ModelError::BadBoard));
        refused(&mut m, &selection, matrix, REFUSED);
    }
    // The same parts the other way are fine, and so is a sheet stretched across.
    scale(&mut m, &all(&[plain, sheet]), shorter);
    scale(&mut m, &all(&[plain, cut]), longer);
    scale(&mut m, &all(&[sheet]), about(DVec3::ZERO, v(1.0, 1.0, 9.0)));
}

#[test]
fn a_panel_stretched_past_its_sheet_before_can_still_be_scaled_across() {
    let (mut m, _, s) = setup();
    let i = place(
        &mut m,
        &panel(s, 2.0, 0.5),
        DMat4::from_scale(v(2.0, 1.0, 1.0)),
    );
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(1.0, 2.0, 1.0)));
    assert_eq!(stored(&m, i).0, 2.0);
    near(stored(&m, i).1.unwrap(), 1.0);
    refused(
        &mut m,
        &all(&[i]),
        about(DVec3::ZERO, v(0.9, 1.0, 1.0)),
        REFUSED,
    );
    scale(&mut m, &all(&[i]), about(DVec3::ZERO, v(0.5, 1.0, 1.0)));
    near(stored(&m, i).0, 2.0);
}

#[test]
fn bad_input_is_refused_as_transform_does() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let twice = about(DVec3::ZERO, v(2.0, 1.0, 1.0));
    refused(&mut m, &[], twice, TransformError::Empty);
    let flat = DMat4::from_scale(v(0.0, 1.0, 1.0));
    refused(&mut m, &all(&[i]), flat, TransformError::BadMatrix);
    let bad = DMat4::from_scale(v(f64::NAN, 1.0, 1.0));
    refused(&mut m, &all(&[i]), bad, TransformError::BadMatrix);
    let nobody = Entity::Instance(InstanceId(999));
    refused(
        &mut m,
        &[Entity::Instance(i), nobody],
        twice,
        TransformError::MissingEntity(nobody),
    );
    let mut undo = UndoStack::new();
    let same = m.clone();
    let none = DMat4::IDENTITY;
    scale_selection(&mut m, BodyId::Root, &all(&[i]), none, &mut undo, "Scale").unwrap();
    assert_eq!((m, undo.undo_count()), (same, 0));
}

#[test]
fn scaled_part_wants_a_board_or_panel() {
    let (mut m, _, _) = setup();
    let gone = InstanceId(999);
    let twice = DMat4::from_scale(DVec3::splat(2.0));
    assert_eq!(
        m.scaled_part(gone, twice),
        Err(ModelError::UnknownInstance(gone))
    );
    let mut e = ModelEdit::new();
    let info = DefinitionInfo {
        name: "Box".into(),
        group: false,
    };
    let definition = m.add_definition(info, &mut e);
    let plain = Instance {
        definition,
        transform: DMat4::IDENTITY,
        name: String::new(),
        material: None,
    };
    let i = m.add_instance(BodyId::Root, plain, &mut e).unwrap();
    assert_eq!(
        m.scaled_part(i, twice),
        Err(ModelError::NotBoard(definition))
    );
}

#[test]
fn flipping_a_stretched_board_leaves_its_stored_size() {
    let (mut m, b, _) = setup();
    let start = DMat4::from_scale(v(2.0, 1.0, 1.0));
    let i = place(&mut m, &board(b, 1.0), start);
    let flip = about(DVec3::ZERO, v(-1.0, 1.0, 1.0));
    let mut undo = UndoStack::new();
    transform(&mut m, BodyId::Root, &all(&[i]), flip, &mut undo, "Flip").unwrap();
    assert_eq!(stored(&m, i).0, 1.0);
    assert_eq!(instance(&m, i).transform, flip * start);
}

// -- the Scale tool ------------------------------------------------------------------------

fn run(
    tool: &mut ScaleTool,
    m: &mut Model,
    undo: &mut UndoStack,
    selection: &[Entity],
    input: Input,
) -> Result<(), ScaleError> {
    let mut target = Target {
        model: m,
        body: BodyId::Root,
        undo,
        unit: Unit::Meter,
    };
    tool.handle(input, selection, &mut target)
}

#[test]
fn the_tool_stores_the_length_and_retyping_starts_from_the_old_one() {
    let (mut m, b, _) = setup();
    let i = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    let faces: Vec<FaceId> = cube(&mut m);
    let mut selection: Vec<Entity> = faces.into_iter().map(Entity::Face).collect();
    selection.extend(all(&[i]));
    let before = m.clone();
    let mut undo = UndoStack::new();
    let mut tool = ScaleTool::new();
    tool.grab(Handle::new(1, 0, 0), &m, BodyId::Root, &selection)
        .unwrap();
    let click = Input::Click(v(2.0, 0.5, 0.5));
    run(&mut tool, &mut m, &mut undo, &selection, click).unwrap();
    near(stored(&m, i).0, 2.0);
    near(positions(&m).iter().map(|p| p.x).fold(0.0, f64::max), 2.0);

    let typed = |text: &str| Input::Typed(text.to_string());
    run(&mut tool, &mut m, &mut undo, &selection, typed("3")).unwrap();
    near(stored(&m, i).0, 3.0);
    assert_eq!(undo.undo_count(), 1);
    assert_eq!(undo.undo_label(), Some("Scale"));
    undo.undo(&mut m).unwrap();
    assert_eq!(m, before);
}

#[test]
fn a_refused_retype_keeps_the_last_scale() {
    let (mut m, _, s) = setup();
    let i = place(&mut m, &panel(s, 1.0, 0.5), DMat4::IDENTITY);
    let selection = all(&[i]);
    let mut undo = UndoStack::new();
    let mut tool = ScaleTool::new();
    tool.grab(Handle::new(1, 0, 0), &m, BodyId::Root, &selection)
        .unwrap();
    let typed = |text: &str| Input::Typed(text.to_string());
    let error = Err(ScaleError::Transform(REFUSED));
    assert_eq!(
        run(&mut tool, &mut m, &mut undo, &selection, typed("3")),
        error
    );
    run(&mut tool, &mut m, &mut undo, &selection, typed("2")).unwrap();
    let after = m.clone();
    assert_eq!(
        run(&mut tool, &mut m, &mut undo, &selection, typed("3")),
        error
    );
    assert_eq!(m, after);
    near(stored(&m, i).0, 2.0);
    assert_eq!(undo.undo_count(), 1);
}

// -- the preview ---------------------------------------------------------------------------

fn same_lines(a: &[(DVec3, DVec3)], b: &[(DVec3, DVec3)]) -> bool {
    let near = |p: DVec3, q: DVec3| p.distance(q) <= 1e-9;
    let has = |all: &[(DVec3, DVec3)], (p, q): (DVec3, DVec3)| {
        all.iter()
            .any(|&(r, s)| near(p, r) && near(q, s) || near(p, s) && near(q, r))
    };
    a.len() == b.len() && a.iter().all(|&l| has(b, l)) && b.iter().all(|&l| has(a, l))
}

#[test]
fn the_preview_shows_the_parts_as_they_will_be() {
    let (mut m, b, s) = setup();
    let cut = place(&mut m, &mitered(b, 1.0, 45.0, 30.0), DMat4::IDENTITY);
    let sheet = place(&mut m, &panel(s, 1.0, 0.5), at(0.0, 1.0, 0.0));
    let faces = cube(&mut m);
    let mut selection = vec![Entity::Face(faces[0])];
    selection.extend(all(&[cut, sheet]));
    let matrix = about(DVec3::ZERO, v(1.5, 1.2, 1.0));
    let got = part_lines(&m, BodyId::Root, &selection, matrix);
    scale(&mut m, &selection, matrix);
    let want: Vec<_> = [cut, sheet]
        .iter()
        .flat_map(|&i| instance_segments(&m, BodyId::Root, i))
        .collect();
    assert!(same_lines(&got, &want), "{got:?}\n{want:?}");
}

/// A refused part, and one whose stored size stays, are drawn stretched with the box.
#[test]
fn the_preview_stretches_what_keeps_its_stored_size() {
    let (mut m, b, s) = setup();
    let drawn = place(&mut m, &board(b, 1.0), DMat4::IDENTITY);
    draw_on(&mut m, drawn);
    let sheet = place(&mut m, &panel(s, 2.0, 0.5), at(0.0, 1.0, 0.0));
    let across = about(DVec3::ZERO, v(1.0, 2.0, 1.0));
    let past = about(DVec3::ZERO, v(2.0, 1.0, 1.0));
    for (i, matrix) in [(drawn, across), (sheet, past)] {
        let want: Vec<_> = instance_segments(&m, BodyId::Root, i)
            .into_iter()
            .map(|(p, q)| (matrix.transform_point3(p), matrix.transform_point3(q)))
            .collect();
        let got = part_lines(&m, BodyId::Root, &all(&[i]), matrix);
        assert!(same_lines(&got, &want), "{got:?}\n{want:?}");
    }
}
