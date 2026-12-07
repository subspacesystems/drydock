// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Fixtures shared by the cut list tests (`docs/specs/m14-cutlist-ui.md`).

#![allow(dead_code)]

use std::collections::BTreeMap;

use drydock_kernel::model::*;
use drydock_kernel::tape::Guide;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec3};

pub fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// The six faces of a box from its eight corners (see `box_points`), outward-facing:
/// bottom, top, front (y = min), back (y = max), right (x = max), left (x = min).
const BOX_FACES: [&[usize]; 6] = [
    &[0, 3, 2, 1],
    &[4, 5, 6, 7],
    &[0, 1, 5, 4],
    &[2, 3, 7, 6],
    &[1, 2, 6, 5],
    &[3, 0, 4, 7],
];

fn box_points(at: DVec3, size: DVec3) -> Vec<DVec3> {
    let mut pts = Vec::new();
    for z in [0.0, size.z] {
        for (x, y) in [(0.0, 0.0), (size.x, 0.0), (size.x, size.y), (0.0, size.y)] {
            pts.push(at + v(x, y, z));
        }
    }
    pts
}

/// Faces from point indices into `body` (shared edges made once); returns the face ids in
/// the order given.
pub fn mesh_in(
    model: &mut Model,
    body: BodyId,
    points: &[DVec3],
    faces: &[&[usize]],
) -> Vec<FaceId> {
    let mut edit = ModelEdit::new();
    model
        .edit_geometry(body, &mut edit, |ctx, log| {
            let vs: Vec<VertexId> = points.iter().map(|&p| ctx.insert_vertex(p, log)).collect();
            let mut edges: BTreeMap<(usize, usize), EdgeId> = BTreeMap::new();
            let mut out = Vec::new();
            for face in faces {
                let mut uses = Vec::new();
                for i in 0..face.len() {
                    let (a, b) = (face[i], face[(i + 1) % face.len()]);
                    let key = (a.min(b), a.max(b));
                    let e = *edges
                        .entry(key)
                        .or_insert_with(|| ctx.insert_edge(vs[key.0], vs[key.1], log).unwrap());
                    uses.push(if a < b {
                        EdgeUse::forward(e)
                    } else {
                        EdgeUse::backward(e)
                    });
                }
                out.push(
                    ctx.insert_face(
                        Face {
                            outer: Loop { uses },
                            inner: vec![],
                        },
                        log,
                    )
                    .unwrap(),
                );
            }
            out
        })
        .unwrap()
}

/// A closed box with corner `at` and extents `size` in `body`; its six face ids in the order
/// bottom, top, front (y = min), back (y = max), right (x = max), left (x = min).
pub fn box_in(model: &mut Model, body: BodyId, at: DVec3, size: DVec3) -> Vec<FaceId> {
    mesh_in(model, body, &box_points(at, size), &BOX_FACES)
}

/// Loose edges between consecutive points (no faces) in `body`.
pub fn polyline_in(model: &mut Model, body: BodyId, pts: &[DVec3]) {
    let mut edit = ModelEdit::new();
    model
        .edit_geometry(body, &mut edit, |ctx, log| {
            let vs: Vec<VertexId> = pts.iter().map(|&p| ctx.insert_vertex(p, log)).collect();
            for w in vs.windows(2) {
                ctx.insert_edge(w[0], w[1], log).unwrap();
            }
        })
        .unwrap();
}

pub fn guide_point_in(model: &mut Model, body: BodyId, p: DVec3) {
    let mut edit = ModelEdit::new();
    model.add_guide(body, Guide::Point(p), &mut edit).unwrap();
}

/// An empty definition.
pub fn definition(model: &mut Model, name: &str, group: bool) -> DefinitionId {
    let mut edit = ModelEdit::new();
    model.add_definition(
        DefinitionInfo {
            name: name.to_string(),
            group,
        },
        &mut edit,
    )
}

/// A component definition holding one box with its corner at the origin; returns the
/// definition and the box's face ids (see `box_in`).
pub fn board(model: &mut Model, name: &str, size: DVec3) -> (DefinitionId, Vec<FaceId>) {
    let def = definition(model, name, false);
    let faces = box_in(model, BodyId::Definition(def), DVec3::ZERO, size);
    (def, faces)
}

/// Place `definition` in `body`.
pub fn place(
    model: &mut Model,
    body: BodyId,
    definition: DefinitionId,
    transform: DMat4,
    name: &str,
    material: Option<MaterialId>,
) -> InstanceId {
    let mut edit = ModelEdit::new();
    model
        .add_instance(
            body,
            Instance {
                definition,
                transform,
                name: name.to_string(),
                material,
            },
            &mut edit,
        )
        .unwrap()
}

/// Place `definition` in the root body, unnamed and unpainted.
pub fn place_root(model: &mut Model, definition: DefinitionId, transform: DMat4) -> InstanceId {
    place(model, BodyId::Root, definition, transform, "", None)
}

pub fn material(model: &mut Model, name: &str) -> MaterialId {
    let mut edit = ModelEdit::new();
    model.add_material(Material::new(name, [0.5, 0.4, 0.3, 1.0]), &mut edit)
}

/// Paint the front of `face` in `body` (the back stays as it was).
pub fn paint_front(model: &mut Model, body: BodyId, face: FaceId, m: Option<MaterialId>) {
    let mut materials = model.body(body).unwrap().face_materials(face);
    materials.front = m;
    let mut edit = ModelEdit::new();
    model
        .set_face_materials(body, face, materials, &mut edit)
        .unwrap();
}

/// Paint the back of `face` in `body` (the front stays as it was).
pub fn paint_back(model: &mut Model, body: BodyId, face: FaceId, m: Option<MaterialId>) {
    let mut materials = model.body(body).unwrap().face_materials(face);
    materials.back = m;
    let mut edit = ModelEdit::new();
    model
        .set_face_materials(body, face, materials, &mut edit)
        .unwrap();
}

/// Put the instance on a new hidden tag.
pub fn hide(model: &mut Model, instance: InstanceId) {
    let mut edit = ModelEdit::new();
    let name = format!("Hidden {}", model.tags().len());
    let tag = model.add_tag(&name, &mut edit).unwrap();
    model.assign_tag(instance, Some(tag), &mut edit).unwrap();
    model.set_tag_visible(tag, false, &mut edit).unwrap();
}

/// Componentwise closeness.
pub fn close(a: DVec3, b: DVec3, tol: f64) -> bool {
    (a - b).abs().max_element() <= tol
}

pub fn assert_size(got: DVec3, want: DVec3) {
    assert!(close(got, want, 1e-9), "size {got:?}, want {want:?}");
}
