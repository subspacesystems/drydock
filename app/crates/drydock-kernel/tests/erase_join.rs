// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Erasing an edge between two coplanar faces joins them, whatever else is on that edge
//! (`docs/specs/m23-erase-joins-faces.md`).

use std::collections::BTreeSet;

use drydock_kernel::erase::erase;
use drydock_kernel::geom;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::sticky::StickyError;
use drydock_kernel::texture::TextureMap;
use drydock_kernel::topology::*;
use glam::{DVec3, DVec4};

mod transform_common;
use transform_common::*;

fn geometry(model: &Model) -> &Context {
    model.root().geometry()
}

fn counts(model: &Model) -> (usize, usize, usize) {
    let c = geometry(model);
    (c.vertex_count(), c.edge_count(), c.face_count())
}

fn edge_at(ctx: &Context, a: DVec3, b: DVec3) -> EdgeId {
    let at = |p| ctx.find_vertex(p, 1e-9).expect("a vertex");
    ctx.edge_between(at(a), at(b)).expect("an edge")
}

fn area(ctx: &Context, f: FaceId) -> f64 {
    let face = ctx.face(f).unwrap();
    let size = |l: &Loop| geom::area_vector(&ctx.loop_points(l)).length();
    size(&face.outer) - face.inner.iter().map(size).sum::<f64>()
}

fn normal(ctx: &Context, f: FaceId) -> DVec3 {
    ctx.face_plane(f).unwrap().normal
}

fn assert_valid(ctx: &Context) {
    assert_eq!(ctx.validate(), vec![]);
    assert_eq!(ctx.face_overlaps(), vec![]);
}

/// Erase the edges between these pairs of points in one step, and check that the model stays
/// valid and that undo and redo are exact.
fn erase_lines(model: &mut Model, lines: &[(DVec3, DVec3)]) {
    let selection: Vec<Entity> = lines
        .iter()
        .map(|&(a, b)| Entity::Edge(edge_at(geometry(model), a, b)))
        .collect();
    let before = model.clone();
    let mut undo = UndoStack::new();
    erase(model, BodyId::Root, &selection, &mut undo, "Erase").expect("erase");
    assert_valid(geometry(model));
    assert_eq!(undo.undo_count(), 1);
    let after = model.clone();
    undo.undo(model).unwrap();
    assert_eq!(model, &before);
    undo.redo(model).unwrap();
    assert_eq!(model, &after);
}

/// The one face left, which must have this area.
fn only_face(model: &Model, size: f64) -> FaceId {
    let c = geometry(model);
    let all: Vec<FaceId> = c.faces().map(|(f, _)| f).collect();
    assert_eq!(all.len(), 1, "{all:?}");
    assert!((area(c, all[0]) - size).abs() < 1e-9, "{}", area(c, all[0]));
    all[0]
}

/// On the wall y = 0: a panel 1 wide and one 2 wide, both 1 high, sharing the edge x = 1.
/// Points 6 and 7 stand behind that edge, for a fin.
const PANELS: [DVec3; 8] = [
    DVec3::new(0., 0., 0.),
    DVec3::new(1., 0., 0.),
    DVec3::new(3., 0., 0.),
    DVec3::new(3., 0., 1.),
    DVec3::new(1., 0., 1.),
    DVec3::new(0., 0., 1.),
    DVec3::new(1., 1., 0.),
    DVec3::new(1., 1., 1.),
];
const SMALL: &[usize] = &[0, 1, 4, 5];
const SMALL_TURNED: &[usize] = &[5, 4, 1, 0];
const LARGE: &[usize] = &[1, 2, 3, 4];
const LARGE_TURNED: &[usize] = &[4, 3, 2, 1];
const FIN: &[usize] = &[1, 6, 7, 4];
const SEAM: (DVec3, DVec3) = (PANELS[1], PANELS[4]);

fn panels(faces: &[&[usize]]) -> (Model, Vec<FaceId>) {
    let mut model = Model::new();
    let used = if faces.contains(&FIN) { 8 } else { 6 };
    let ids = mesh(&mut model, &PANELS[..used], faces);
    (model, ids)
}

// -- another face on the edge -------------------------------------------------------------

#[test]
fn a_fin_behind_the_seam_goes_and_the_panels_join() {
    // The fin made first, between the panels and last, so its id says nothing.
    for faces in [
        [FIN, SMALL, LARGE],
        [SMALL, FIN, LARGE],
        [SMALL, LARGE, FIN],
    ] {
        let (mut model, _) = panels(&faces);
        assert_eq!(counts(&model), (8, 10, 3));
        erase_lines(&mut model, &[SEAM]);
        let f = only_face(&model, 3.0);
        assert!(normal(geometry(&model), f).distance(-DVec3::Y) < 1e-9);
        // The fin's other three edges stay, as loose lines.
        assert_eq!(counts(&model), (8, 9, 1));
    }
}

#[test]
fn the_fins_other_edges_can_go_in_the_same_step() {
    for faces in [[FIN, SMALL, LARGE], [LARGE, SMALL, FIN]] {
        let (mut model, _) = panels(&faces);
        let fin = [
            (PANELS[1], PANELS[6]),
            (PANELS[6], PANELS[7]),
            (PANELS[7], PANELS[4]),
        ];
        erase_lines(&mut model, &[fin[0], SEAM, fin[1], fin[2]]);
        only_face(&model, 3.0);
        assert_eq!(counts(&model), (6, 6, 1));
    }
}

#[test]
fn a_header_between_two_jambs_joins_the_wall() {
    // The wall left and right of a doorway and the header over it, with the sides of the two
    // jambs running back from the header's seams.
    let points = [
        v(0., 0., 0.),
        v(1., 0., 0.),
        v(1., 0., 2.),
        v(1., 0., 2.5),
        v(0., 0., 2.5),
        v(2., 0., 0.),
        v(4., 0., 0.),
        v(4., 0., 2.5),
        v(2., 0., 2.5),
        v(2., 0., 2.),
        v(1., 0.2, 2.),
        v(1., 0.2, 2.5),
        v(2., 0.2, 2.),
        v(2., 0.2, 2.5),
    ];
    let left: &[usize] = &[0, 1, 2, 3, 4];
    let right: &[usize] = &[5, 6, 7, 8, 9];
    // Drawn by hand, so it happens to front the other way.
    let header: &[usize] = &[2, 3, 8, 9];
    let fins: [&[usize]; 2] = [&[2, 10, 11, 3], &[9, 8, 13, 12]];
    let mut model = Model::new();
    mesh(
        &mut model,
        &points,
        &[header, left, fins[0], right, fins[1]],
    );
    erase_lines(
        &mut model,
        &[(points[9], points[8]), (points[2], points[3])],
    );
    let f = only_face(&model, 2.5 + 5.0 + 0.5);
    let c = geometry(&model);
    assert!(normal(c, f).distance(-DVec3::Y) < 1e-9);
    assert_eq!(c.face(f).unwrap().outer.uses.len(), 10);
}

#[test]
fn two_pairs_that_cross_at_the_edge_both_join() {
    let points = [
        v(0., 0., 0.),
        v(0., 0., 1.),
        v(1., 0., 0.),
        v(1., 0., 1.),
        v(-2., 0., 0.),
        v(-2., 0., 1.),
        v(0., 1., 0.),
        v(0., 1., 1.),
        v(0., -2., 0.),
        v(0., -2., 1.),
    ];
    let mut model = Model::new();
    mesh(
        &mut model,
        &points,
        &[&[0, 2, 3, 1], &[0, 6, 7, 1], &[4, 0, 1, 5], &[8, 0, 1, 9]],
    );
    erase_lines(&mut model, &[(points[0], points[1])]);
    let c = geometry(&model);
    let mut normals: Vec<DVec3> = c
        .faces()
        .map(|(f, _)| {
            assert!((area(c, f) - 3.0).abs() < 1e-9);
            normal(c, f).abs()
        })
        .collect();
    normals.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(normals.len(), 2);
    assert!(normals[0].distance(DVec3::Y) < 1e-9);
    assert!(normals[1].distance(DVec3::X) < 1e-9);
}

#[test]
fn faces_lying_on_top_of_each_other_do_not_join() {
    // Three coplanar faces on the seam, two of them on the same side: no telling which two
    // belong together.
    let mut points = PANELS.to_vec();
    points[6] = v(2., 0., 0.25);
    points[7] = v(2., 0., 0.75);
    let mut model = Model::new();
    mesh(&mut model, &points, &[SMALL, LARGE, FIN]);
    let seam = edge_at(geometry(&model), SEAM.0, SEAM.1);
    let mut undo = UndoStack::new();
    let selection = [Entity::Edge(seam)];
    erase(&mut model, BodyId::Root, &selection, &mut undo, "Erase").unwrap();
    assert_eq!(geometry(&model).face_count(), 0);
}

// -- which face is kept -------------------------------------------------------------------

/// Materials and maps that differ on every side.
fn paint(model: &mut Model, faces: &[FaceId]) -> Vec<FaceMaterials> {
    let mut log = ModelEdit::new();
    let mut made = 0.0;
    let mut material = |model: &mut Model, log: &mut ModelEdit| {
        made += 1.0;
        let material = Material::new(&format!("m{made}"), [0.1 * made as f32, 0.5, 0.5, 1.0]);
        let map = TextureMap {
            u: DVec4::new(made, 0.0, 0.0, 0.1),
            v: DVec4::new(0.0, 0.0, made, 0.2),
        };
        (Some(model.add_material(material, log)), Some(map))
    };
    let mut out = Vec::new();
    for &f in faces {
        let (front, front_map) = material(model, &mut log);
        let (back, back_map) = material(model, &mut log);
        let look = FaceMaterials {
            front,
            back,
            front_map,
            back_map,
        };
        model
            .set_face_materials(BodyId::Root, f, look, &mut log)
            .unwrap();
        out.push(look);
    }
    out
}

#[test]
fn the_larger_face_gives_the_front_and_the_paint() {
    // Either one made first, either one turned, with and without a fin.
    let pairs = [
        ([SMALL_TURNED, LARGE], 1, -DVec3::Y),
        ([LARGE, SMALL_TURNED], 0, -DVec3::Y),
        ([SMALL, LARGE_TURNED], 1, DVec3::Y),
        ([LARGE_TURNED, SMALL], 0, DVec3::Y),
        ([SMALL, LARGE], 1, -DVec3::Y),
        ([LARGE, SMALL], 0, -DVec3::Y),
    ];
    for (pair, larger, front) in pairs {
        for fin in [false, true] {
            let mut faces = pair.to_vec();
            if fin {
                faces.push(FIN);
            }
            let (mut model, ids) = panels(&faces);
            let looks = paint(&mut model, &ids);
            erase_lines(&mut model, &[SEAM]);
            let f = only_face(&model, 3.0);
            assert!(normal(geometry(&model), f).distance(front) < 1e-9);
            assert_eq!(model.root().face_materials(f), looks[larger]);
            assert_eq!(f, ids[larger]);
        }
    }
}

#[test]
fn of_equal_faces_the_lower_id_is_kept() {
    let mut points = PANELS;
    // Not quite equal: the sum of rounding errors must not decide.
    points[2].x = 2.0 + 1e-13;
    points[3].x = 2.0 + 1e-13;
    for (pair, front) in [
        ([SMALL_TURNED, LARGE], DVec3::Y),
        ([LARGE, SMALL_TURNED], -DVec3::Y),
    ] {
        let mut model = Model::new();
        let ids = mesh(&mut model, &points[..6], &pair);
        erase_lines(&mut model, &[SEAM]);
        let f = only_face(&model, 2.0);
        assert_eq!(f, ids[0]);
        assert!(normal(geometry(&model), f).distance(front) < 1e-9);
    }
}

#[test]
fn erase_edge_keeps_the_lower_id_when_both_front_the_same_way() {
    // Push/pull and Follow Me use `erase_edge` and count on the old wall keeping its paint.
    for (faces, kept) in [
        (vec![SMALL, LARGE], 0),
        (vec![LARGE, SMALL], 0),
        (vec![SMALL, LARGE, FIN], 0),
        (vec![SMALL_TURNED, LARGE], 1),
        (vec![LARGE, SMALL_TURNED], 0),
    ] {
        let (model, ids) = panels(&faces);
        let mut ctx = geometry(&model).clone();
        let seam = edge_at(&ctx, SEAM.0, SEAM.1);
        ctx.erase_edge(seam, &mut Edit::new()).unwrap();
        assert_valid(&ctx);
        let left: Vec<FaceId> = ctx.faces().map(|(f, _)| f).collect();
        assert_eq!(left, [ids[kept]], "{faces:?}");
    }
}

// -- several edges at once ----------------------------------------------------------------

/// A wall in two halves around a window: the seams run from the window's middle to the top and
/// the bottom. The halves are made in the order given.
fn halves(right_first: bool) -> (Model, [DVec3; 12]) {
    let points = [
        v(0., 0., 0.),
        v(3., 0., 0.),
        v(3., 0., 1.),
        v(2., 0., 1.),
        v(2., 0., 2.),
        v(3., 0., 2.),
        v(3., 0., 3.),
        v(0., 0., 3.),
        v(6., 0., 0.),
        v(6., 0., 3.),
        v(4., 0., 2.),
        v(4., 0., 1.),
    ];
    let left: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7];
    let right: &[usize] = &[1, 8, 9, 6, 5, 10, 11, 2];
    let mut model = Model::new();
    let faces = if right_first {
        [right, left]
    } else {
        [left, right]
    };
    mesh(&mut model, &points, &faces);
    (model, points)
}

#[test]
fn halves_around_a_window_join_into_a_wall_with_a_window() {
    for right_first in [false, true] {
        let (mut model, p) = halves(right_first);
        erase_lines(&mut model, &[(p[1], p[2]), (p[5], p[6])]);
        let f = only_face(&model, 16.0);
        assert_eq!(geometry(&model).face(f).unwrap().inner.len(), 1);

        // One seam alone is enough: the other stays as a line lying on the wall.
        let (mut model, p) = halves(right_first);
        erase_lines(&mut model, &[(p[5], p[6])]);
        let f = only_face(&model, 16.0);
        let c = geometry(&model);
        assert_eq!(c.face(f).unwrap().inner.len(), 1);
        assert!(c.faces_of_edge(edge_at(c, p[1], p[2])).is_empty());
    }
}

#[test]
fn an_edge_of_the_window_closes_it_whichever_edge_is_older() {
    // The window's edge belongs to the outline of one half. Erased before the seams it would
    // take that half with it; erased after them it closes the hole of the joined wall.
    for right_first in [false, true] {
        for side in [(3, 4), (10, 11)] {
            let (mut model, p) = halves(right_first);
            erase_lines(
                &mut model,
                &[(p[1], p[2]), (p[side.0], p[side.1]), (p[5], p[6])],
            );
            let f = only_face(&model, 18.0);
            assert!(geometry(&model).face(f).unwrap().inner.is_empty());
        }
    }
}

#[test]
fn an_edge_of_the_outline_takes_the_joined_face_with_it() {
    for faces in [[SMALL, LARGE], [LARGE, SMALL], [LARGE, SMALL_TURNED]] {
        for outline in [(PANELS[0], PANELS[5]), (PANELS[2], PANELS[3])] {
            let (mut model, _) = panels(&faces);
            erase_lines(&mut model, &[SEAM, outline]);
            assert_eq!(counts(&model), (6, 5, 0));
        }
    }
}

#[test]
fn a_fin_in_two_parts_joins_too_unless_it_loses_an_edge() {
    // The fin is two coplanar faces, one behind the other, with an edge between them.
    let mut points = PANELS.to_vec();
    points.extend([v(1., 2., 0.), v(1., 2., 1.)]);
    let parts: [&[usize]; 4] = [SMALL, LARGE, FIN, &[6, 8, 9, 7]];
    let between = (points[6], points[7]);

    let mut model = Model::new();
    mesh(&mut model, &points, &parts);
    erase_lines(&mut model, &[between]);
    assert_eq!(geometry(&model).face_count(), 3);

    let mut model = Model::new();
    mesh(&mut model, &points, &parts);
    erase_lines(&mut model, &[between, SEAM]);
    only_face(&model, 3.0);

    let mut model = Model::new();
    mesh(&mut model, &points, &parts);
    erase_lines(&mut model, &[SEAM]);
    assert_eq!(geometry(&model).face_count(), 2);
}

// -- lines lying on a face ----------------------------------------------------------------

#[test]
fn lines_lying_on_a_face_do_not_stop_it_joining() {
    // A triangle that touches the outline at one corner splits nothing, so its lines just lie
    // on the face (`triangle_touching_the_face_edge_waits_for_a_simple_split`).
    let (mut model, _) = panels(&[SMALL, LARGE]);
    let mut log = ModelEdit::new();
    let triangle = [v(2., 0., 0.), v(2.5, 0., 0.5), v(1.5, 0., 0.5)];
    model
        .edit_geometry(BodyId::Root, &mut log, |ctx, log| {
            for i in 0..3 {
                ctx.add_edge(triangle[i], triangle[(i + 1) % 3], log)
                    .unwrap();
            }
        })
        .unwrap();
    assert_eq!(geometry(&model).face_count(), 2);
    erase_lines(&mut model, &[SEAM]);
    only_face(&model, 3.0);
}

// -- `erase_edges` itself -----------------------------------------------------------------

#[test]
fn erase_edges_refuses_an_edge_that_is_not_there() {
    let (model, _) = panels(&[SMALL, LARGE]);
    let mut ctx = geometry(&model).clone();
    let seam = edge_at(&ctx, SEAM.0, SEAM.1);
    let missing = EdgeId(999);
    let mut log = Edit::new();
    assert_eq!(
        ctx.erase_edges(&BTreeSet::from([seam, missing]), &mut log),
        Err(StickyError::MissingEdge(missing))
    );
    assert_eq!(&ctx, geometry(&model));
    assert!(log.is_empty());
}

#[test]
fn erase_edges_with_no_edges_changes_nothing() {
    let (model, _) = panels(&[SMALL, LARGE, FIN]);
    let mut ctx = geometry(&model).clone();
    let mut log = Edit::new();
    assert_eq!(ctx.erase_edges(&BTreeSet::new(), &mut log), Ok(()));
    assert_eq!(&ctx, geometry(&model));
    assert!(log.is_empty());
}
