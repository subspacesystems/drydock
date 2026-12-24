// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The helpers the kernel used to repeat: what their callers do, and that one copy is left.

mod pushpull_common;

use std::path::Path;

use drydock_kernel::component::{ComponentError, make_component};
use drydock_kernel::copy::{CopyError, extract, insert};
use drydock_kernel::erase::{EraseError, erase};
use drydock_kernel::explode::explode;
use drydock_kernel::model::*;
use drydock_kernel::movemerge::transform_sticky;
use drydock_kernel::paint::{PaintError, Side, paint};
use drydock_kernel::pushpull::push_pull;
use drydock_kernel::repair::repair_body;
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use drydock_kernel::transform::{TransformError, transform};
use glam::{DMat4, DVec3, DVec4};
use pushpull_common::*;

const A: f64 = 1.5;
const B: f64 = 6.0;

fn p(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.0)
}

/// The corners of a square, counter-clockwise from +z.
fn ccw(lo: f64, hi: f64) -> [DVec3; 4] {
    [p(lo, lo), p(hi, lo), p(hi, hi), p(lo, hi)]
}

/// A 10 x 10 face on the ground, front up, with hole A (centre 1.5) then hole B (centre 6).
fn holed(model: &mut Model) -> FaceId {
    let points: Vec<DVec3> = [ccw(0.0, 10.0), ccw(1.0, 2.0), ccw(5.0, 7.0)].concat();
    mesh(
        model,
        &points,
        &[&[&[0, 1, 2, 3], &[4, 7, 6, 5], &[8, 11, 10, 9]]],
    )[0]
}

fn holed_model() -> (Model, FaceId) {
    let mut model = Model::new();
    let face = holed(&mut model);
    (model, face)
}

/// Signed area seen from +z and the mean x of a loop.
fn area_and_x(geometry: &Context, l: &Loop) -> (f64, f64) {
    let points = geometry.loop_points(l);
    let n = points.len();
    let area = (0..n)
        .map(|i| points[i].x * points[(i + 1) % n].y - points[(i + 1) % n].x * points[i].y)
        .sum::<f64>()
        / 2.0;
    (area, points.iter().map(|q| q.x).sum::<f64>() / n as f64)
}

/// Every face with holes in the root: outer counter-clockwise, holes clockwise (seen from
/// +z), and the holes' mean x in stored order.
fn hole_order(model: &Model) -> Vec<f64> {
    assert!(model.validate().is_empty(), "{:?}", model.validate());
    let geometry = model.root().geometry();
    let (_, face) = geometry
        .faces()
        .find(|(_, face)| !face.inner.is_empty())
        .expect("a face with holes");
    assert!(area_and_x(geometry, &face.outer).0 > 0.0);
    face.inner
        .iter()
        .map(|l| {
            let (area, x) = area_and_x(geometry, l);
            assert!(area < 0.0);
            x
        })
        .collect()
}

fn close(found: &[f64], expected: &[f64]) {
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (f, e) in found.iter().zip(expected) {
        assert!((f - e).abs() < 1e-9, "{found:?} != {expected:?}");
    }
}

// -- reversed faces -----------------------------------------------------------------------

#[test]
fn mirroring_a_face_keeps_its_front_and_turns_its_hole_order() {
    for sticky in [false, true] {
        let mut model = Model::new();
        let face = holed(&mut model);
        close(&hole_order(&model), &[A, B]);
        let mut undo = UndoStack::new();
        let op = if sticky { transform_sticky } else { transform };
        op(
            &mut model,
            BodyId::Root,
            &[Entity::Face(face)],
            DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0)),
            &mut undo,
            "Flip",
        )
        .unwrap();
        close(&hole_order(&model), &[-B, -A]);
    }
}

#[test]
fn exploding_a_mirrored_instance_keeps_the_front_and_the_hole_order() {
    let mut model = Model::new();
    let face = holed(&mut model);
    let mut undo = UndoStack::new();
    let info = DefinitionInfo {
        name: "Frame".into(),
        group: false,
    };
    let instance = make_component(
        &mut model,
        BodyId::Root,
        &[Entity::Face(face)],
        info,
        &mut undo,
        "Make",
    )
    .unwrap();
    transform(
        &mut model,
        BodyId::Root,
        &[Entity::Instance(instance)],
        DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0)),
        &mut undo,
        "Flip",
    )
    .unwrap();
    explode(&mut model, BodyId::Root, instance, &mut undo, "Explode").unwrap();
    close(&hole_order(&model), &[-A, -B]);
}

#[test]
fn repair_turns_a_face_and_keeps_its_hole_order() {
    // The holed face and a much larger neighbour that runs along the shared edge the same
    // way, so the two disagree and the smaller one is turned.
    let mut model = Model::new();
    let mut points: Vec<DVec3> = [ccw(0.0, 10.0), ccw(1.0, 2.0), ccw(5.0, 7.0)].concat();
    points.extend([p(110.0, 0.0), p(110.0, 100.0)]);
    let ids = mesh(
        &mut model,
        &points,
        &[
            &[&[3, 2, 1, 0], &[4, 5, 6, 7], &[8, 9, 10, 11]],
            &[&[1, 12, 13, 2]],
        ],
    );
    let mut undo = UndoStack::new();
    let report = repair_body(&mut model, BodyId::Root, &mut undo, "Repair").unwrap();
    assert_eq!(report.reversed, [ids[0]], "{report:?}");
    close(&hole_order(&model), &[A, B]);
}

#[test]
fn pushing_a_lone_holed_face_down_makes_a_closed_solid() {
    let mut model = Model::new();
    let face = holed(&mut model);
    let mut undo = UndoStack::new();
    push_pull(&mut model, BodyId::Root, face, -1.0, &mut undo, "Push").unwrap();
    assert!(model.validate().is_empty(), "{:?}", model.validate());
    assert!(closed(ctx(&model)));
    assert!(
        (volume(ctx(&model)).abs() - 95.0).abs() < 1e-9,
        "{}",
        volume(ctx(&model))
    );
}

// -- copied faces -------------------------------------------------------------------------

#[test]
fn a_pasted_face_keeps_its_holes_in_order() {
    let (mut model, face) = holed_model();
    let clipboard = extract(&model, BodyId::Root, &[Entity::Face(face)]).unwrap();
    let mut undo = UndoStack::new();
    let pasted = insert(
        &mut model,
        BodyId::Root,
        &clipboard,
        DMat4::from_translation(DVec3::new(20.0, 0.0, 0.0)),
        &mut undo,
        "Paste",
    )
    .unwrap();
    let geometry = ctx(&model);
    let copy = pasted
        .iter()
        .find_map(|e| match e {
            Entity::Face(f) => geometry.face(*f),
            _ => None,
        })
        .expect("a pasted face");
    assert!(area_and_x(geometry, &copy.outer).0 > 0.0);
    let xs: Vec<f64> = copy
        .inner
        .iter()
        .map(|l| area_and_x(geometry, l).1)
        .collect();
    close(&xs, &[20.0 + A, 20.0 + B]);
}

// -- matrix checks ------------------------------------------------------------------------

fn bad_matrices() -> Vec<DMat4> {
    let moved = DMat4::from_translation(DVec3::new(20.0, 0.0, 0.0));
    let with = |column: usize, value: f64| {
        let mut columns = [moved.x_axis, moved.y_axis, moved.z_axis, moved.w_axis];
        columns[column].w = value;
        DMat4::from_cols(columns[0], columns[1], columns[2], columns[3])
    };
    let mut infinite = moved;
    infinite.w_axis = DVec4::new(f64::INFINITY, 0.0, 0.0, 1.0);
    vec![
        with(0, 0.5),
        with(1, 0.5),
        with(2, 0.5),
        with(3, 2.0),
        infinite,
        DMat4::from_translation(DVec3::new(f64::NAN, 0.0, 0.0)),
        moved * DMat4::from_scale(DVec3::new(1.0, 1.0, 1e-10)),
    ]
}

/// Determinant just above the limit; it moves the face, which lies in z = 0.
fn barely_good() -> DMat4 {
    DMat4::from_translation(DVec3::new(20.0, 0.0, 0.0))
        * DMat4::from_scale(DVec3::new(1.0, 1.0, 1e-8))
}

#[test]
fn every_matrix_check_refuses_and_accepts_the_same() {
    let (model, face) = holed_model();
    let selection = [Entity::Face(face)];
    let clipboard = extract(&model, BodyId::Root, &selection).unwrap();
    for matrix in bad_matrices() {
        for op in [transform, transform_sticky] {
            let mut edited = model.clone();
            let mut undo = UndoStack::new();
            let result = op(
                &mut edited,
                BodyId::Root,
                &selection,
                matrix,
                &mut undo,
                "Move",
            );
            assert_eq!(result, Err(TransformError::BadMatrix), "{matrix}");
            assert_eq!(edited, model);
        }
        let mut edited = model.clone();
        let mut undo = UndoStack::new();
        let result = insert(
            &mut edited,
            BodyId::Root,
            &clipboard,
            matrix,
            &mut undo,
            "Paste",
        );
        assert_eq!(result, Err(CopyError::BadMatrix), "{matrix}");
        assert_eq!(edited, model);
    }
    for op in [transform, transform_sticky] {
        let mut edited = model.clone();
        let mut undo = UndoStack::new();
        op(
            &mut edited,
            BodyId::Root,
            &selection,
            barely_good(),
            &mut undo,
            "Move",
        )
        .unwrap();
    }
    let mut edited = model.clone();
    let mut undo = UndoStack::new();
    insert(
        &mut edited,
        BodyId::Root,
        &clipboard,
        barely_good(),
        &mut undo,
        "Paste",
    )
    .unwrap();
}

// -- entity checks ------------------------------------------------------------------------

#[test]
fn every_operation_refuses_an_entity_of_any_kind_that_is_not_there() {
    let (model, face) = holed_model();
    let moved = DMat4::from_translation(DVec3::new(20.0, 0.0, 0.0));
    for ghost in [
        Entity::Face(FaceId(999)),
        Entity::Edge(EdgeId(999)),
        Entity::Instance(InstanceId(999)),
    ] {
        // A live entity first: every entry has to be checked.
        let selection = [Entity::Face(face), ghost];
        let mut edited = model.clone();
        let mut undo = UndoStack::new();
        let body = BodyId::Root;
        for op in [transform, transform_sticky] {
            assert_eq!(
                op(&mut edited, body, &selection, moved, &mut undo, "Move"),
                Err(TransformError::MissingEntity(ghost))
            );
        }
        assert_eq!(
            extract(&edited, body, &selection).err(),
            Some(CopyError::Missing(ghost))
        );
        let info = DefinitionInfo {
            name: "Part".into(),
            group: false,
        };
        assert_eq!(
            make_component(&mut edited, body, &selection, info, &mut undo, "Make"),
            Err(ComponentError::Missing(ghost))
        );
        assert_eq!(
            paint(
                &mut edited,
                body,
                &selection,
                Side::Front,
                None,
                &mut undo,
                "Paint"
            ),
            Err(PaintError::Missing(ghost))
        );
        assert_eq!(
            erase(&mut edited, body, &selection, &mut undo, "Erase"),
            Err(EraseError::Missing(ghost))
        );
        assert_eq!(edited, model);
        assert_eq!(undo.undo_count(), 0);
    }
}

// -- one copy -----------------------------------------------------------------------------

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            out.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
}

/// The file name of every line of the crate's source that `matches`.
fn lines_where(matches: impl Fn(&str) -> bool) -> Vec<String> {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files.sort();
    files
        .iter()
        .flat_map(|(name, text)| {
            text.lines()
                .filter(|line| matches(line))
                .map(move |_| name.clone())
        })
        .collect()
}

#[test]
fn each_helper_is_defined_once() {
    let defined = |name: &str| lines_where(|line| line.contains(&format!("fn {name}(")));
    for gone in [
        "reverse_loop",
        "reversed_loop",
        "turn_loop",
        "reversed_face",
    ] {
        assert_eq!(defined(gone), Vec::<String>::new(), "{gone}");
    }
    for (name, file) in [
        ("bad_matrix", "geom.rs"),
        ("has_entity", "model.rs"),
        ("face_loops", "topology.rs"),
        ("copy_loop", "copy.rs"),
        ("copy_face", "copy.rs"),
    ] {
        assert_eq!(defined(name), [file], "{name}");
    }
    // `Loop::reversed` and `Face::reversed`.
    let reversed: Vec<String> = defined("reversed")
        .into_iter()
        .filter(|file| file == "topology.rs")
        .collect();
    assert_eq!(reversed.len(), 2, "{reversed:?}");
}

#[test]
fn entity_presence_is_matched_in_one_place() {
    let found = lines_where(|line| {
        line.contains("Entity::Instance(")
            && line.contains(".instance(")
            && line.contains(".is_some()")
    });
    assert_eq!(found, ["model.rs"]);
}
