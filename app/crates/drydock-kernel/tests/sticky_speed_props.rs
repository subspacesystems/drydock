// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `add_edge` gives exactly what it gave before `docs/specs/m17-sticky-speed.md`: the same
//! chain, the same records in the same order (so the same ids, loops, holes and facing).

mod sticky_reference;

use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::sticky::EdgeChain;
use drydock_kernel::topology::*;
use glam::{DQuat, DVec3};
use proptest::prelude::*;

/// Where a drawing lies: flat, tilted, and far from the origin.
fn planes() -> impl Strategy<Value = (DQuat, DVec3)> {
    prop_oneof![
        3 => Just((DQuat::IDENTITY, DVec3::ZERO)),
        1 => Just((DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2), DVec3::Y)),
        2 => (-3.0..3.0f64, -3.0..3.0f64, -50.0..50.0f64).prop_map(|(a, b, d)| {
            (
                DQuat::from_rotation_z(a) * DQuat::from_rotation_x(b),
                DVec3::new(d, 1.0 - d, 0.5 * d),
            )
        }),
    ]
}

#[derive(Clone, Debug)]
enum Step {
    Line(DVec3, DVec3),
    /// A closed square of `size` at a corner, often inside or around others: holes.
    Square(DVec3, f64),
    Erase(usize),
    /// Turns a face around, so that facing isn't always the canonical one.
    Turn(usize),
    /// Deletes a face and keeps its edges.
    Hollow(usize),
    /// Draws a square and makes it the only face, over whatever edges are inside it.
    Cover(DVec3, f64),
}

/// A point of a 6 × 6 drawing, on the grid, on a half step, or anywhere; sometimes a level up,
/// and sometimes off by about the tolerance.
fn point() -> impl Strategy<Value = DVec3> {
    let across = || {
        prop_oneof![
            6 => (0..=6i32).prop_map(f64::from),
            2 => (0..=12i32).prop_map(|i| f64::from(i) * 0.5),
            2 => 0.0..6.0f64,
        ]
    };
    let nudge = prop_oneof![8 => Just(0.0), 1 => -3e-6..3e-6f64];
    let level = prop_oneof![9 => Just(0.0), 1 => Just(1.0)];
    (across(), across(), nudge, level).prop_map(|(x, y, n, z)| DVec3::new(x + n, y, z))
}

fn step() -> impl Strategy<Value = Step> {
    let size = prop_oneof![Just(0.5), Just(1.0), Just(2.0), Just(4.0), 0.1..5.0f64];
    prop_oneof![
        6 => (point(), point()).prop_map(|(a, b)| Step::Line(a, b)),
        4 => (point(), size.clone()).prop_map(|(p, s)| Step::Square(p, s)),
        2 => (point(), size).prop_map(|(p, s)| Step::Cover(p, s)),
        1 => any::<usize>().prop_map(Step::Erase),
        1 => any::<usize>().prop_map(Step::Turn),
        1 => any::<usize>().prop_map(Step::Hollow),
    ]
}

/// Draws `a`-`b` both ways and compares everything the two give. `None` when both refuse.
fn draw(ctx: &mut Context, a: DVec3, b: DVec3) -> Result<Option<EdgeChain>, TestCaseError> {
    let mut reference = ctx.clone();
    let (mut log, mut expected_log) = (Edit::new(), Edit::new());
    let before = ctx.clone();
    let got = ctx.add_edge(a, b, &mut log);
    if a.distance(b) <= LINEAR_TOL {
        prop_assert!(got.is_err());
        return Ok(None);
    }
    let expected = sticky_reference::add_edge(&mut reference, a, b, &mut expected_log);
    prop_assert_eq!(&got, &expected);
    if got.is_ok() {
        prop_assert_eq!(&log.records, &expected_log.records);
        prop_assert_eq!(&*ctx, &reference);
    } else {
        prop_assert!(log.records.is_empty());
        prop_assert_eq!(&*ctx, &before);
    }
    Ok(got.ok())
}

/// Draws a square both ways, side by side; the uses around it when every side could be drawn.
fn square(ctx: &mut Context, corners: [DVec3; 4]) -> Result<Option<Vec<EdgeUse>>, TestCaseError> {
    let mut chains = Vec::new();
    for i in 0..4 {
        chains.push(draw(ctx, corners[i], corners[(i + 1) % 4])?);
    }
    let mut uses = Vec::new();
    for chain in chains {
        let Some(chain) = chain else {
            return Ok(None);
        };
        for (e, from) in chain.edges.iter().zip(&chain.vertices) {
            // A later side can split an edge of an earlier one.
            let Some(edge) = ctx.edge(*e) else {
                return Ok(None);
            };
            uses.push(EdgeUse {
                edge: *e,
                reversed: edge.ends[0] != *from,
            });
        }
    }
    Ok(Some(uses))
}

fn corners(p: DVec3, s: f64) -> [DVec3; 4] {
    [
        p,
        p + DVec3::X * s,
        p + DVec3::new(s, s, 0.0),
        p + DVec3::Y * s,
    ]
}

fn nth_face(ctx: &Context, i: usize) -> Option<(FaceId, Face)> {
    let i = i.checked_rem(ctx.face_count())?;
    ctx.faces().nth(i).map(|(f, face)| (f, face.clone()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(384))]

    #[test]
    fn drawing_gives_the_same_records_as_before(
        (turn, shift) in planes(),
        steps in prop::collection::vec(step(), 1..20),
    ) {
        let place = |p: DVec3| turn * p + shift;
        let mut ctx = Context::new();
        let mut log = Edit::new();
        for step in steps {
            match step {
                Step::Line(a, b) => {
 draw(&mut ctx, place(a), place(b))?;
}
                Step::Square(p, s) => {
                    square(&mut ctx, corners(p, s).map(place))?;
                }
                Step::Cover(p, s) => {
                    if let Some(uses) = square(&mut ctx, corners(p, s).map(place))? {
                        let faces: Vec<FaceId> = ctx.faces().map(|(f, _)| f).collect();
                        for f in faces {
                            ctx.delete_face(f, &mut log).unwrap();
                        }
                        let face = Face {
                            outer: Loop { uses },
                            inner: Vec::new(),
                        };
                        // Refused when the sides didn't meet (a corner snapped elsewhere).
                        let _ = ctx.insert_face(face, &mut log);
                    }
                }
                Step::Erase(i) => {
                    if let Some(i) = i.checked_rem(ctx.edge_count()) {
                        let e = ctx.edges().nth(i).unwrap().0;
                        ctx.erase_edge(e, &mut log).unwrap();
                    }
                }
                Step::Turn(i) => {
                    if let Some((f, face)) = nth_face(&ctx, i) {
                        ctx.delete_face(f, &mut log).unwrap();
                        let face = Face {
                            outer: sticky_reference::turned(&face.outer),
                            inner: face.inner.iter().map(sticky_reference::turned).collect(),
                        };
                        ctx.insert_face(face, &mut log).unwrap();
                    }
                }
                Step::Hollow(i) => {
                    if let Some((f, _)) = nth_face(&ctx, i) {
                        ctx.delete_face(f, &mut log).unwrap();
                    }
                }
            }
        }
    }
}

fn turn(ctx: &mut Context, f: FaceId) -> FaceId {
    let mut log = Edit::new();
    let face = ctx.face(f).unwrap().clone();
    ctx.delete_face(f, &mut log).unwrap();
    let face = Face {
        outer: sticky_reference::turned(&face.outer),
        inner: face.inner.iter().map(sticky_reference::turned).collect(),
    };
    ctx.insert_face(face, &mut log).unwrap()
}

/// The neighbour that decides which way a new face looks shares its outline. A face in its hole
/// doesn't count, even with a lower id.
#[test]
fn a_face_in_the_hole_does_not_decide_the_facing() {
    let mut ctx = Context::new();
    square(&mut ctx, corners(DVec3::new(1.0, 1.0, 0.0), 1.0)).unwrap();
    square(&mut ctx, corners(DVec3::new(4.0, 0.0, 0.0), 4.0)).unwrap();
    let inner = ctx.faces().next().unwrap().0;
    let beside = ctx.faces().nth(1).unwrap().0;
    let beside = turn(&mut ctx, beside);
    assert!(inner < beside);
    square(&mut ctx, corners(DVec3::ZERO, 4.0)).unwrap();
    let (ring, face) = ctx.faces().last().unwrap();
    assert_eq!(face.inner.len(), 1);
    assert_eq!(ctx.face_plane(ring).unwrap().normal, DVec3::NEG_Z);
    assert_eq!(ctx.face_plane(inner).unwrap().normal, DVec3::Z);
}

fn p(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.0)
}

/// Deletes every face and puts one over the row of `cells` unit squares from the origin.
fn cover_row(ctx: &mut Context, cells: usize) -> FaceId {
    let mut log = Edit::new();
    let ids: Vec<FaceId> = ctx.faces().map(|(f, _)| f).collect();
    for f in ids {
        ctx.delete_face(f, &mut log).unwrap();
    }
    let bottom = (0..=cells).map(|x| p(x as f64, 0.0));
    let top = (0..=cells).rev().map(|x| p(x as f64, 1.0));
    let ring: Vec<VertexId> = bottom
        .chain(top)
        .map(|q| ctx.find_vertex(q, LINEAR_TOL).unwrap())
        .collect();
    let uses = (0..ring.len())
        .map(|i| {
            let edge = ctx
                .edge_between(ring[i], ring[(i + 1) % ring.len()])
                .unwrap();
            EdgeUse {
                edge,
                reversed: ctx.edge(edge).unwrap().ends[0] != ring[i],
            }
        })
        .collect();
    let face = Face {
        outer: Loop { uses },
        inner: Vec::new(),
    };
    ctx.insert_face(face, &mut log).unwrap()
}

/// One face over three cells whose lines were there before it. A line in the first cell
/// replaces the face by all the cells, the ones it doesn't touch too.
#[test]
fn a_line_in_one_cell_splits_the_whole_face_over_them() {
    let mut ctx = Context::new();
    for x in 0..3 {
        square(&mut ctx, corners(p(f64::from(x), 0.0), 1.0)).unwrap();
    }
    let whole = cover_row(&mut ctx, 3);
    let chain = draw(&mut ctx, p(0.0, 0.0), p(1.0, 1.0)).unwrap().unwrap();
    let origins: Vec<_> = chain.faces.iter().map(|(_, old)| *old).collect();
    assert_eq!(origins, [Some(whole); 4]);
}

/// A triangle in the second cell touches the middle line with one corner, so the rest of that
/// cell can't be a face yet. That keeps the face whole, also for a line in the first cell.
#[test]
fn a_pinched_region_away_from_the_line_keeps_the_face_whole() {
    let mut ctx = Context::new();
    for x in 0..2 {
        square(&mut ctx, corners(p(f64::from(x), 0.0), 1.0)).unwrap();
    }
    let triangle = [p(1.0, 0.0), p(1.75, 0.25), p(1.75, 0.5)];
    for i in 0..3 {
        draw(&mut ctx, triangle[i], triangle[(i + 1) % 3]).unwrap();
    }
    let whole = cover_row(&mut ctx, 2);
    let chain = draw(&mut ctx, p(0.0, 0.0), p(1.0, 1.0)).unwrap().unwrap();
    assert_eq!(chain.faces, []);
    assert!(ctx.face(whole).is_some());
}
