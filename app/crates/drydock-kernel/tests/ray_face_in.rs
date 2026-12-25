// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `ray_face_in` (`docs/specs/m17-hover-face.md`): the open body's own faces only, and fast.
//! That it agrees with `ray_face` on generated models is checked in `infer_speed_props.rs`.

use std::sync::mpsc;
use std::time::Duration;

use drydock_kernel::editpath::EditPath;
use drydock_kernel::infer::*;
use drydock_kernel::model::*;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec2, DVec3};

/// A square of side `side` with its low corner at (x, y, z).
fn square(ctx: &mut Context, log: &mut Edit, (x, y, z): (f64, f64, f64), side: f64) -> FaceId {
    let corners = [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)]
        .map(|(u, v)| ctx.insert_vertex(DVec3::new(x + u, y + v, z), log));
    let uses = (0..4)
        .map(|i| {
            let edge = ctx.insert_edge(corners[i], corners[(i + 1) % 4], log);
            EdgeUse::forward(edge.unwrap())
        })
        .collect();
    let face = Face {
        outer: Loop { uses },
        inner: Vec::new(),
    };
    ctx.insert_face(face, log).unwrap()
}

fn edit<R>(model: &mut Model, body: BodyId, f: impl FnOnce(&mut Context, &mut Edit) -> R) -> R {
    model.edit_geometry(body, &mut ModelEdit::new(), f).unwrap()
}

fn define(model: &mut Model, name: &str) -> DefinitionId {
    let info = DefinitionInfo {
        name: name.to_string(),
        group: false,
    };
    model.add_definition(info, &mut ModelEdit::new())
}

fn place(model: &mut Model, body: BodyId, definition: DefinitionId, to: DMat4) -> InstanceId {
    let instance = Instance {
        definition,
        transform: to,
        name: String::new(),
        material: None,
    };
    model
        .add_instance(body, instance, &mut ModelEdit::new())
        .unwrap()
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

/// Straight down from z = 50.
fn down(model: &Model, path: &EditPath, rest: bool, x: f64, y: f64) -> Option<(FaceId, f64)> {
    ray_face_in(
        model,
        path,
        rest,
        DVec3::new(x, y, 50.0),
        DVec3::new(0.0, 0.0, -2.0),
    )
}

/// A part with one square at z = 0, holding a smaller one at z = 3; the part is in the root
/// twice, the second time 5 higher, and a square of the root itself is over both.
fn covered() -> (Model, EditPath, FaceId) {
    let mut model = Model::new();
    let part = define(&mut model, "part");
    let lid = define(&mut model, "lid");
    let own = edit(&mut model, BodyId::Definition(part), |ctx, log| {
        square(ctx, log, (0.0, 0.0, 0.0), 4.0)
    });
    edit(&mut model, BodyId::Definition(lid), |ctx, log| {
        square(ctx, log, (0.0, 0.0, 0.0), 2.0)
    });
    place(&mut model, BodyId::Definition(part), lid, at(0.0, 0.0, 3.0));
    let open = place(&mut model, BodyId::Root, part, DMat4::IDENTITY);
    place(&mut model, BodyId::Root, part, at(0.0, 0.0, 5.0));
    edit(&mut model, BodyId::Root, |ctx, log| {
        square(ctx, log, (-5.0, -5.0, 10.0), 20.0)
    });
    let path = EditPath::root().open(&model, open).unwrap();
    (model, path, own)
}

#[test]
fn nearer_faces_of_other_bodies_are_not_in_the_way() {
    let (model, path, own) = covered();
    for rest in [true, false] {
        for x in [1.0, 3.0] {
            assert_eq!(down(&model, &path, rest, x, 1.0), Some((own, 50.0)));
        }
    }
}

#[test]
fn faces_of_other_bodies_are_no_answer() {
    let (mut model, path, own) = covered();
    // Beside the part's own square, only the root's is under the cursor.
    for rest in [true, false] {
        assert_eq!(down(&model, &path, rest, 6.0, 6.0), None);
    }
    let part = path.body(&model).unwrap();
    edit(&mut model, part, |ctx, log| {
        ctx.delete_face(own, log).unwrap();
    });
    for rest in [true, false] {
        assert_eq!(down(&model, &path, rest, 1.0, 1.0), None);
    }
    let root = EditPath::root();
    assert_eq!(down(&model, &root, true, 1.0, 1.0).unwrap().1, 40.0);
}

#[test]
fn a_face_of_another_body_in_the_same_place_does_not_take_the_tie() {
    let mut model = Model::new();
    let part = define(&mut model, "part");
    let own = edit(&mut model, BodyId::Definition(part), |ctx, log| {
        let gone = square(ctx, log, (0.0, 0.0, 0.0), 1.0);
        ctx.delete_face(gone, log).unwrap();
        square(ctx, log, (0.0, 0.0, 0.0), 4.0)
    });
    let open = place(&mut model, BodyId::Root, part, DMat4::IDENTITY);
    place(&mut model, BodyId::Root, part, DMat4::IDENTITY);
    let other = edit(&mut model, BodyId::Root, |ctx, log| {
        square(ctx, log, (0.0, 0.0, 0.0), 4.0)
    });
    assert!(other < own, "the root's face has the lower id");
    let path = EditPath::root().open(&model, open).unwrap();
    assert_eq!(down(&model, &path, true, 1.0, 1.0), Some((own, 50.0)));
    let root = EditPath::root();
    assert_eq!(down(&model, &root, true, 1.0, 1.0), Some((other, 50.0)));
}

/// `infer_in` gives up on an open body squeezed flat, because its place in the world can't be
/// inverted. `ray_face` never looked at the place.
#[test]
fn an_open_body_whose_place_cannot_be_inverted_still_answers() {
    for scale in [DVec3::new(1.0, 1.0, 0.0), DVec3::ZERO, DVec3::splat(1e-5)] {
        let mut model = Model::new();
        let part = define(&mut model, "part");
        let own = edit(&mut model, BodyId::Definition(part), |ctx, log| {
            square(ctx, log, (0.0, 0.0, 0.0), 4.0)
        });
        let open = place(&mut model, BodyId::Root, part, DMat4::from_scale(scale));
        let path = EditPath::root().open(&model, open).unwrap();
        for rest in [true, false] {
            let hit = down(&model, &path, rest, 1.0, 1.0);
            assert_eq!(hit, Some((own, 50.0)), "{scale} {rest}");
        }
    }
}

#[test]
fn no_answer_for_a_bad_ray_or_a_path_that_is_gone() {
    let (mut model, path, _) = covered();
    let origin = DVec3::new(1.0, 1.0, 50.0);
    for dir in [DVec3::ZERO, DVec3::splat(f64::NAN), DVec3::INFINITY] {
        assert_eq!(ray_face_in(&model, &path, true, origin, dir), None);
    }
    let nowhere = DVec3::splat(f64::NAN);
    assert_eq!(
        ray_face_in(&model, &path, true, nowhere, DVec3::NEG_Z),
        None
    );
    model
        .remove_instance(BodyId::Root, path.steps[0], &mut ModelEdit::new())
        .unwrap();
    for rest in [true, false] {
        assert_eq!(down(&model, &path, rest, 1.0, 1.0), None);
    }
}

// -- speed -------------------------------------------------------------------------

/// Runs `f` on a thread and fails when it takes over a minute. The limit is far from both
/// sides: a second or two in a debug build, many minutes when every move reads every face
/// or makes the copy again.
fn within_a_minute<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(f()));
    receive
        .recv_timeout(Duration::from_secs(60))
        .expect("done within a minute")
}

const N: usize = 100;

/// N × N separate squares, 1.5 apart, in three layers.
fn many(ctx: &mut Context, log: &mut Edit) {
    for z in 0..3 {
        for y in 0..N {
            for x in 0..N {
                let low = (1.5 * x as f64, 1.5 * y as f64, f64::from(z));
                square(ctx, log, low, 1.0);
            }
        }
    }
}

/// Runs over the top layer's squares and the gaps between them; returns how many moves hit.
fn sweep(model: &Model, path: &EditPath, rest: bool, moves: usize) -> usize {
    let hits = (0..moves).filter(|i| {
        let x = 0.25 + 0.5 * (i % (3 * N)) as f64;
        let y = 0.5 + 1.5 * (i / (3 * N) % N) as f64;
        let hit = down(model, path, rest, x, y);
        assert!(hit.is_none_or(|(_, t)| t == 48.0), "{hit:?}");
        hit.is_some()
    });
    hits.count()
}

#[test]
fn thousands_of_moves_over_thousands_of_faces() {
    let mut model = Model::new();
    edit(&mut model, BodyId::Root, many);
    let hits = within_a_minute(move || sweep(&model, &EditPath::root(), true, 30_000));
    assert_eq!(hits, 20_000);
}

#[test]
fn thousands_of_moves_in_an_open_component() {
    let mut model = Model::new();
    let part = define(&mut model, "part");
    edit(&mut model, BodyId::Definition(part), many);
    let open = place(&mut model, BodyId::Root, part, DMat4::IDENTITY);
    place(&mut model, BodyId::Root, part, at(0.0, 0.0, 5.0));
    let path = EditPath::root().open(&model, open).unwrap();
    let hits = within_a_minute(move || sweep(&model, &path, true, 30_000));
    assert_eq!(hits, 20_000);
}

/// Drawing tools ask for the face and the snap on every move: one copy must serve both.
#[test]
fn the_copy_is_shared_with_inference() {
    let mut model = Model::new();
    edit(&mut model, BodyId::Root, many);
    let hits = within_a_minute(move || {
        let mut hits = 0;
        for i in 0..250 {
            let at = DVec3::new(0.5 + 0.1 * f64::from(i), 0.5, 50.0);
            let probe = Probe {
                cursor: DVec2::ZERO,
                origin: at,
                dir: DVec3::NEG_Z,
                parallel: true,
                project: &|_| None,
                radius: 10.0,
                anchor: None,
                axes: [DVec3::X, DVec3::Y, DVec3::Z],
                centers: &[],
                lock: None,
            };
            let snap = infer_in(&model, &EditPath::root(), true, &probe).map(|i| i.snap);
            if let Some((face, _)) = ray_face_in(&model, &EditPath::root(), true, at, DVec3::NEG_Z)
            {
                assert_eq!(snap, Some(Snap::OnFace(face)));
                hits += 1;
            }
        }
        hits
    });
    assert!(hits > 125, "{hits}");
}
