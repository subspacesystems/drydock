// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Erase random lines of a wall cut into panels, with faces behind some of the lines and the
//! panels fronting either way (`docs/specs/m23-erase-joins-faces.md`).

use std::collections::BTreeMap;

use drydock_kernel::erase::erase;
use drydock_kernel::geom;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use glam::{DQuat, DVec3};
use proptest::prelude::*;

mod transform_common;
use transform_common::*;

const COLUMNS: usize = 4;
const ROWS: usize = 3;

/// A line of the grid: from grid point (x, y), up or along.
type Line = (usize, usize, bool);

fn lines() -> Vec<Line> {
    let mut out = Vec::new();
    for x in 0..=COLUMNS {
        for y in 0..=ROWS {
            if x < COLUMNS {
                out.push((x, y, false));
            }
            if y < ROWS {
                out.push((x, y, true));
            }
        }
    }
    out
}

fn ends((x, y, up): Line) -> [(usize, usize); 2] {
    [(x, y), if up { (x, y + 1) } else { (x + 1, y) }]
}

/// The panels (column, row) on the two sides of a line; `None` is outside the wall.
fn sides((x, y, up): Line) -> [Option<(usize, usize)>; 2] {
    if up {
        [
            x.checked_sub(1).map(|x| (x, y)),
            (x < COLUMNS).then_some((x, y)),
        ]
    } else {
        [
            y.checked_sub(1).map(|y| (x, y)),
            (y < ROWS).then_some((x, y)),
        ]
    }
}

#[derive(Clone, Debug)]
struct Wall {
    widths: Vec<u8>,
    heights: Vec<u8>,
    /// The order the faces are made in: panels first by number, then fins.
    order: Vec<usize>,
    turned: Vec<bool>,
    fins: Vec<bool>,
    erased: Vec<Line>,
    turn: (f64, f64, f64),
}

fn wall() -> impl Strategy<Value = Wall> {
    let panels = COLUMNS * ROWS;
    let all = lines();
    let n = all.len();
    (
        prop::collection::vec(1u8..5, COLUMNS),
        prop::collection::vec(1u8..5, ROWS),
        Just((0..panels + n).collect::<Vec<_>>()).prop_shuffle(),
        prop::collection::vec(any::<bool>(), panels),
        prop::collection::vec(prop::bool::weighted(0.3), n),
        // Mostly lines inside the wall: one on the outline takes a whole face with it.
        (
            Just(all).prop_shuffle(),
            1usize..14,
            prop::bool::weighted(0.2),
        )
            .prop_map(|(all, count, outline)| {
                all.into_iter()
                    .filter(|l| outline || sides(*l).iter().all(Option::is_some))
                    .take(count)
                    .collect::<Vec<_>>()
            }),
        prop_oneof![
            1 => Just((0.0, 0.0, 0.0)),
            2 => (-3.0..3.0f64, -3.0..3.0f64, -20.0..20.0f64),
        ],
    )
        .prop_map(
            |(widths, heights, order, turned, fins, erased, turn)| Wall {
                widths,
                heights,
                order,
                turned,
                fins,
                erased,
                turn,
            },
        )
}

fn area(ctx: &Context, f: FaceId) -> f64 {
    let face = ctx.face(f).unwrap();
    let size = |l: &Loop| geom::area_vector(&ctx.loop_points(l)).length();
    size(&face.outer) - face.inner.iter().map(size).sum::<f64>()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(384))]

    #[test]
    fn panels_join_across_the_erased_lines(wall in wall()) {
        let all = lines();
        let panels = COLUMNS * ROWS;
        let sums = |sizes: &[u8]| {
            let mut at = vec![0.0];
            for s in sizes {
                at.push(at[at.len() - 1] + f64::from(*s) * 0.25);
            }
            at
        };
        let (xs, ys) = (sums(&wall.widths), sums(&wall.heights));
        let q = DQuat::from_rotation_z(wall.turn.0) * DQuat::from_rotation_x(wall.turn.1);
        let place = |p: DVec3| q * p + DVec3::splat(wall.turn.2);
        let index = |(x, y): (usize, usize)| y * (COLUMNS + 1) + x;
        let number = |(x, y): (usize, usize)| y * COLUMNS + x;

        // Grid points, then two points behind each line for its fin. Fins stand square to the
        // wall, each line's at its own depth so that no two edges cross.
        let mut points = Vec::new();
        for y in &ys {
            for x in &xs {
                points.push(place(v(*x, *y, 0.0)));
            }
        }
        let mut faces: Vec<Vec<usize>> = Vec::new();
        for y in 0..ROWS {
            for x in 0..COLUMNS {
                let mut f = vec![index((x, y)), index((x + 1, y)), index((x + 1, y + 1)), index((x, y + 1))];
                if wall.turned[number((x, y))] {
                    f.reverse();
                }
                faces.push(f);
            }
        }
        let mut fins = Vec::new();
        for (i, line) in all.iter().enumerate() {
            if wall.fins[i] {
                let [a, b] = ends(*line).map(index);
                let n = points.len();
                let back = q * DVec3::Z * 0.1 * (i + 1) as f64;
                let middle = (points[a] + points[b]) * 0.5 + back;
                points.push(middle);
                fins.push((i, faces.len()));
                faces.push(vec![a, b, n]);
            }
        }
        let order: Vec<usize> = wall.order.iter().copied().filter(|i| *i < faces.len()).collect();
        let made: Vec<&[usize]> = order.iter().map(|i| &faces[*i][..]).collect();
        let mut model = Model::new();
        let ids = mesh(&mut model, &points, &made);
        let id_of: BTreeMap<usize, FaceId> = order.iter().copied().zip(ids).collect();

        // What must come out: the panels joined across the erased lines.
        let mut group: Vec<usize> = (0..panels).collect();
        for line in &wall.erased {
            if let [Some(a), Some(b)] = sides(*line) {
                let (a, b) = (group[number(a)], group[number(b)]);
                for g in &mut group {
                    if *g == a {
                        *g = b;
                    }
                }
            }
        }
        let size = |p: usize| {
            u32::from(wall.widths[p % COLUMNS]) * u32::from(wall.heights[p / COLUMNS])
        };
        // (kept id) -> (area, turned)
        let mut expected: BTreeMap<FaceId, (f64, Option<bool>)> = BTreeMap::new();
        for g in 0..panels {
            let members: Vec<usize> = (0..panels).filter(|p| group[*p] == g).collect();
            if members.is_empty() {
                continue;
            }
            let open = wall.erased.iter().any(|l| match sides(*l) {
                [Some(p), None] | [None, Some(p)] => group[number(p)] == g,
                _ => false,
            });
            // Two of its panels touch at a corner only, and the other two there aren't its.
            let pinched = (1..COLUMNS).any(|x| (1..ROWS).any(|y| {
                let is = |x, y| group[number((x, y))] == g;
                is(x, y) == is(x - 1, y - 1)
                    && is(x - 1, y) == is(x, y - 1)
                    && is(x, y) != is(x, y - 1)
            }));
            if open || pinched {
                continue;
            }
            let kept = *members
                .iter()
                .max_by_key(|p| (size(**p), std::cmp::Reverse(id_of[*p])))
                .unwrap();
            let total: u32 = members.iter().map(|p| size(*p)).sum();
            expected.insert(id_of[&kept], (f64::from(total) / 16.0, Some(wall.turned[kept])));
        }
        for (line, face) in &fins {
            if !wall.erased.contains(&all[*line]) {
                let base = points[faces[*face][0]].distance(points[faces[*face][1]]);
                expected.insert(id_of[face], (base * 0.1 * (line + 1) as f64 / 2.0, None));
            }
        }

        let before = model.clone();
        let c = model.root().geometry();
        let selection: Vec<Entity> = wall
            .erased
            .iter()
            .map(|l| {
                let [a, b] = ends(*l).map(|e| c.find_vertex(points[index(e)], 1e-9).unwrap());
                Entity::Edge(c.edge_between(a, b).unwrap())
            })
            .collect();
        let mut undo = UndoStack::new();
        erase(&mut model, BodyId::Root, &selection, &mut undo, "Erase").unwrap();

        let c = model.root().geometry();
        prop_assert_eq!(c.validate(), vec![]);
        prop_assert_eq!(c.face_overlaps(), vec![]);
        prop_assert_eq!(c.edge_count(), before.root().geometry().edge_count() - selection.len());
        for (id, _) in c.vertices() {
            prop_assert!(!c.edges_of_vertex(id).is_empty());
        }
        let left: Vec<FaceId> = c.faces().map(|(f, _)| f).collect();
        prop_assert_eq!(&left, &expected.keys().copied().collect::<Vec<_>>());
        for (f, (size, turned)) in expected {
            prop_assert!((area(c, f) - size).abs() < 1e-9, "{:?}: {} not {}", f, area(c, f), size);
            if let Some(turned) = turned {
                let front = if turned { -DVec3::Z } else { DVec3::Z };
                prop_assert!(c.face_plane(f).unwrap().normal.distance(q * front) < 1e-9);
            }
        }

        let after = model.clone();
        undo.undo(&mut model).unwrap();
        prop_assert_eq!(&model, &before);
        undo.redo(&mut model).unwrap();
        prop_assert_eq!(&model, &after);
    }
}
