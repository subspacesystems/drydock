// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `Context::add_edge` as it was before `docs/specs/m17-sticky-speed.md`, copied from
//! `sticky.rs` and `faces.rs` on the public API, for tests to compare with. Don't tidy or speed
//! it up: it is the record of what `add_edge` must produce. Splitting an edge goes through
//! `Context::split_edge`, which that task leaves alone. Unlike `add_edge` it doesn't check its
//! input or roll back on an error.

use std::collections::{BTreeMap, BTreeSet};

use drydock_kernel::geom::{self, Containment, LINEAR_TOL, Plane, SegmentHit};
use drydock_kernel::sticky::{EdgeChain, StickyError};
use drydock_kernel::topology::*;
use glam::{DVec2, DVec3};

fn edge_between(ctx: &Context, a: VertexId, b: VertexId) -> Option<EdgeId> {
    ctx.edges()
        .find(|(_, e)| (e.ends[0] == a && e.ends[1] == b) || (e.ends[0] == b && e.ends[1] == a))
        .map(|(id, _)| id)
}

/// The loop walked the other way.
pub fn turned(l: &Loop) -> Loop {
    let uses = l.uses.iter().rev().map(|u| EdgeUse {
        edge: u.edge,
        reversed: !u.reversed,
    });
    Loop {
        uses: uses.collect(),
    }
}

pub fn add_edge(
    ctx: &mut Context,
    a: DVec3,
    b: DVec3,
    log: &mut Edit,
) -> Result<EdgeChain, StickyError> {
    let va = snap_end(ctx, a, log)?;
    let vb = snap_end(ctx, b, log)?;
    if va == vb {
        return Err(StickyError::Degenerate);
    }
    let (Some(pa), Some(pb)) = (
        ctx.vertex(va).map(|v| v.position),
        ctx.vertex(vb).map(|v| v.position),
    ) else {
        return Err(StickyError::Degenerate);
    };

    let snapshot: Vec<(EdgeId, [VertexId; 2], [DVec3; 2])> = ctx
        .edges()
        .filter_map(|(id, edge)| {
            let p0 = ctx.vertex(edge.ends[0])?.position;
            let p1 = ctx.vertex(edge.ends[1])?.position;
            Some((id, edge.ends, [p0, p1]))
        })
        .collect();

    let mut collected = BTreeSet::new();
    collected.insert(va);
    collected.insert(vb);

    for (eid, ends, [p0, p1]) in snapshot {
        match geom::segment_intersection(pa, pb, p0, p1, LINEAR_TOL) {
            SegmentHit::None => {}
            SegmentHit::Point { tb, .. } => {
                if tb > 0.0 && tb < 1.0 {
                    let m = ctx.split_edge(eid, p0.lerp(p1, tb), log)?;
                    collected.insert(m);
                } else if tb <= 0.0 {
                    collected.insert(ends[0]);
                } else {
                    collected.insert(ends[1]);
                }
            }
            SegmentHit::Overlap { .. } => {
                for (v, p) in [(ends[0], p0), (ends[1], p1)] {
                    if geom::point_segment_distance(p, pa, pb) <= LINEAR_TOL {
                        collected.insert(v);
                    }
                }
            }
        }
    }

    let mut vertices: Vec<(f64, VertexId)> = collected
        .into_iter()
        .filter_map(|v| {
            let p = ctx.vertex(v)?.position;
            Some(((p - pa).dot(pb - pa), v))
        })
        .collect();
    vertices.sort_by(|a, b| a.0.total_cmp(&b.0));

    // A valid context has no two vertices within tolerance, so a plain point on the
    // segment only occurs once. Fold any numerically coincident pair anyway.
    let mut chain_vertices: Vec<VertexId> = Vec::with_capacity(vertices.len());
    for (_, v) in vertices {
        let duplicate = chain_vertices.last().is_some_and(|last| {
            let Some(p) = ctx.vertex(*last).map(|v| v.position) else {
                return false;
            };
            let Some(q) = ctx.vertex(v).map(|v| v.position) else {
                return false;
            };
            p.distance(q) <= LINEAR_TOL
        });
        if !duplicate {
            chain_vertices.push(v);
        }
    }

    let mut chain_edges = Vec::with_capacity(chain_vertices.len().saturating_sub(1));
    for pair in chain_vertices.windows(2) {
        let (u, v) = (pair[0], pair[1]);
        let e = match edge_between(ctx, u, v) {
            Some(e) => e,
            None => ctx
                .insert_edge(u, v, log)
                .expect("the reference only makes valid records"),
        };
        chain_edges.push(e);
    }

    let mut chain = EdgeChain {
        vertices: chain_vertices,
        edges: chain_edges,
        faces: Vec::new(),
    };
    build_faces(ctx, &mut chain, log)?;
    Ok(chain)
}

fn edge_lies_in(ctx: &Context, edge: Edge, plane: &geom::Plane) -> bool {
    let Some(a) = ctx.vertex(edge.ends[0]).map(|v| v.position) else {
        return false;
    };
    let Some(b) = ctx.vertex(edge.ends[1]).map(|v| v.position) else {
        return false;
    };
    plane.signed_distance(a).abs() <= LINEAR_TOL && plane.signed_distance(b).abs() <= LINEAR_TOL
}

fn affected_planes(ctx: &Context, chain: &EdgeChain) -> Vec<geom::Plane> {
    let mut out: Vec<geom::Plane> = Vec::new();
    fn push(out: &mut Vec<geom::Plane>, plane: geom::Plane) {
        if !out.iter().any(|p| same_plane(p, &plane)) {
            out.push(plane);
        }
    }
    for &e in &chain.edges {
        let Some(edge) = ctx.edge(e).copied() else {
            continue;
        };
        for (_, face) in ctx.faces() {
            let Some(p) = face_plane_of(ctx, face) else {
                continue;
            };
            if edge_lies_in(ctx, edge, &p)
                && let Some(cp) = canonical_plane(p.point, p.normal)
            {
                push(&mut out, cp);
            }
        }
        for end in edge.ends {
            let Some(ep) = ctx.vertex(end).map(|v| v.position) else {
                continue;
            };
            let other_end = if edge.ends[0] == end {
                edge.ends[1]
            } else {
                edge.ends[0]
            };
            let Some(op) = ctx.vertex(other_end).map(|v| v.position) else {
                continue;
            };
            let de = op - ep;
            if de.length() <= LINEAR_TOL {
                continue;
            }
            let de = de.normalize();
            for other_id in ctx.edges_of_vertex(end) {
                if other_id == e {
                    continue;
                }
                let Some(other) = ctx.edge(other_id).copied() else {
                    continue;
                };
                let other_far = if other.ends[0] == end {
                    other.ends[1]
                } else if other.ends[1] == end {
                    other.ends[0]
                } else {
                    continue;
                };
                let Some(fp) = ctx.vertex(other_far).map(|v| v.position) else {
                    continue;
                };
                let df = fp - ep;
                if df.length() <= LINEAR_TOL {
                    continue;
                }
                let cross = de.cross(df.normalize());
                if cross.length() <= 1e-9 {
                    continue;
                }
                if let Some(cp) = canonical_plane(ep, cross) {
                    push(&mut out, cp);
                }
            }
        }
    }
    out
}

fn build_faces(
    ctx: &mut Context,
    chain: &mut EdgeChain,
    log: &mut Edit,
) -> Result<(), StickyError> {
    if chain.edges.is_empty() {
        return Ok(());
    }
    let chain_edges: BTreeSet<EdgeId> = chain.edges.iter().copied().collect();
    for plane in affected_planes(ctx, chain) {
        let Some(plane) = canonical_plane(plane.point, plane.normal) else {
            continue;
        };
        let regions = arrangement(ctx, &plane);
        if regions.is_empty() {
            continue;
        }
        let old: Vec<(FaceId, Face, geom::Plane)> = ctx
            .faces()
            .filter_map(|(id, face)| {
                let p = face_plane_of(ctx, face)?;
                if same_plane(&p, &plane) {
                    Some((id, face.clone(), p))
                } else {
                    None
                }
            })
            .collect();

        for (fid, face, face_plane) in &old {
            let inside: Vec<usize> = regions
                .iter()
                .enumerate()
                .filter(|(_, r)| region_inside_face(ctx, r, face, plane.normal))
                .map(|(i, _)| i)
                .collect();
            if inside.is_empty() {
                continue;
            }
            if !inside
                .iter()
                .any(|&i| regions[i].edges.iter().any(|e| chain_edges.contains(e)))
            {
                continue;
            }
            if inside.len() == 1 && regions[inside[0]].edges == face_edges(face) {
                continue;
            }
            if inside.iter().any(|&i| !regions[i].simple) {
                continue;
            }

            ctx.delete_face(*fid, log)
                .expect("the reference only makes valid records");
            let mut order = inside;
            order.sort_by_key(|&i| regions[i].lowest_edge.0);
            let flip = face_plane.normal.dot(plane.normal) < 0.0;
            for i in order {
                let Some(new_face) = region_face(ctx, &regions[i], flip) else {
                    return Err(StickyError::Degenerate);
                };
                let new_id = ctx
                    .insert_face(new_face, log)
                    .expect("the reference only makes valid records");
                chain.faces.push((new_id, Some(*fid)));
            }
        }

        let mut order: Vec<usize> = (0..regions.len()).collect();
        order.sort_by_key(|&i| regions[i].lowest_edge.0);
        for i in order {
            let region = &regions[i];
            if !region.edges.iter().any(|e| chain_edges.contains(e)) {
                continue;
            }
            if old
                .iter()
                .any(|(_, face, _)| region_inside_face(ctx, region, face, plane.normal))
            {
                continue;
            }
            if !region.simple {
                continue;
            }
            if ctx
                .faces()
                .any(|(_, face)| face_edges(face) == region.edges)
            {
                continue;
            }

            let neighbour = ctx
                .faces()
                .filter(|(_, face)| {
                    region.outline.iter().any(|s| {
                        std::iter::once(&face.outer)
                            .chain(face.inner.iter())
                            .flat_map(|l| l.uses.iter())
                            .any(|u| u.edge == s.edge)
                    })
                })
                .map(|(id, _)| id)
                .min();
            let flip = if let Some(g) = neighbour {
                let Some(g_face) = ctx.face(g) else {
                    continue;
                };
                let mut same = false;
                for step in &region.outline {
                    if let Some(dir) = face_use_direction(ctx, g_face, step.edge) {
                        same = dir.dot(step_direction(ctx, step)) > 0.0;
                        break;
                    }
                }
                same
            } else {
                false
            };

            let Some(new_face) = region_face(ctx, region, flip) else {
                continue;
            };
            let new_id = ctx
                .insert_face(new_face, log)
                .expect("the reference only makes valid records");
            chain.faces.push((new_id, None));
        }
    }
    Ok(())
}

fn snap_end(ctx: &mut Context, p: DVec3, log: &mut Edit) -> Result<VertexId, StickyError> {
    if let Some(v) = ctx.find_vertex(p, LINEAR_TOL) {
        return Ok(v);
    }
    let mut best: Option<(f64, EdgeId)> = None;
    for (id, edge) in ctx.edges() {
        let (Some(a), Some(b)) = (
            ctx.vertex(edge.ends[0]).map(|v| v.position),
            ctx.vertex(edge.ends[1]).map(|v| v.position),
        ) else {
            continue;
        };
        let d = geom::point_segment_distance(p, a, b);
        if d <= LINEAR_TOL && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, id));
        }
    }
    if let Some((_, e)) = best {
        ctx.split_edge(e, p, log)
    } else {
        Ok(ctx.insert_vertex(p, log))
    }
}

/// One directed step of a boundary walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    pub edge: EdgeId,
    pub from: VertexId,
    pub to: VertexId,
}

/// One bounded region of a plane: an outline walk plus its hole walks.
#[derive(Clone, Debug)]
struct Region {
    pub outline: Vec<Step>,
    pub holes: Vec<Vec<Step>>,
    pub edges: BTreeSet<EdgeId>,
    pub lowest_edge: EdgeId,
    pub simple: bool,
}

fn unit(n: DVec3) -> Option<DVec3> {
    let len = n.length();
    if len.is_finite() && len > 1e-12 {
        Some(n / len)
    } else {
        None
    }
}

/// The unit normal of a plane in canonical orientation: the first non-zero component of
/// `z`, `y`, `x` is positive.
fn canonical_normal(normal: DVec3) -> Option<DVec3> {
    let mut n = unit(normal)?;
    let first = if n.z.abs() > 1e-9 {
        n.z
    } else if n.y.abs() > 1e-9 {
        n.y
    } else if n.x.abs() > 1e-9 {
        n.x
    } else {
        return None;
    };
    if first < 0.0 {
        n = -n;
    }
    Some(n)
}

fn canonical_plane(point: DVec3, normal: DVec3) -> Option<Plane> {
    Some(Plane {
        point,
        normal: canonical_normal(normal)?,
    })
}

/// Two planes are the same when their unit normals are parallel and a point of one lies
/// within tolerance of the other.
fn same_plane(a: &Plane, b: &Plane) -> bool {
    let (Some(na), Some(nb)) = (unit(a.normal), unit(b.normal)) else {
        return false;
    };
    na.dot(nb).abs() >= 1.0 - 1e-9 && na.dot(b.point - a.point).abs() <= LINEAR_TOL
}

/// The plane of a face, derived from its outer loop.
fn face_plane_of(ctx: &Context, face: &Face) -> Option<Plane> {
    geom::fit_plane(&ctx.loop_points(&face.outer))
}

fn face_edges(face: &Face) -> BTreeSet<EdgeId> {
    std::iter::once(&face.outer)
        .chain(face.inner.iter())
        .flat_map(|l| l.uses.iter().map(|u| u.edge))
        .collect()
}

/// `point_inside_face` with points within `tol` of a loop counting as on the boundary.
fn point_inside_face_tol(ctx: &Context, face: &Face, p: DVec3, tol: f64) -> bool {
    let Some(plane) = face_plane_of(ctx, face) else {
        return false;
    };
    let n = plane.normal;
    let (u, v) = geom::plane_basis(n);
    let pp = DVec2::new(p.dot(u), p.dot(v));
    let outer = geom::to_plane_2d(&ctx.loop_points(&face.outer), n);
    if geom::point_in_polygon_2d(pp, &outer, tol) != Containment::Inside {
        return false;
    }
    for l in &face.inner {
        let hole = geom::to_plane_2d(&ctx.loop_points(l), n);
        if geom::point_in_polygon_2d(pp, &hole, tol) != Containment::Outside {
            return false;
        }
    }
    true
}

fn use_direction(ctx: &Context, use_: EdgeUse) -> Option<DVec3> {
    let e = ctx.edge(use_.edge)?;
    let a = ctx.vertex(e.ends[0])?.position;
    let b = ctx.vertex(e.ends[1])?.position;
    Some(if use_.reversed { a - b } else { b - a })
}

fn face_use_direction(ctx: &Context, face: &Face, edge: EdgeId) -> Option<DVec3> {
    std::iter::once(&face.outer)
        .chain(face.inner.iter())
        .flat_map(|l| l.uses.iter())
        .find(|u| u.edge == edge)
        .and_then(|u| use_direction(ctx, *u))
}

fn step_direction(ctx: &Context, step: &Step) -> DVec3 {
    let from = ctx
        .vertex(step.from)
        .map(|v| v.position)
        .unwrap_or(DVec3::ZERO);
    let to = ctx
        .vertex(step.to)
        .map(|v| v.position)
        .unwrap_or(DVec3::ZERO);
    to - from
}

fn step_midpoint(ctx: &Context, step: &Step) -> DVec3 {
    let from = ctx
        .vertex(step.from)
        .map(|v| v.position)
        .unwrap_or(DVec3::ZERO);
    let to = ctx
        .vertex(step.to)
        .map(|v| v.position)
        .unwrap_or(DVec3::ZERO);
    (from + to) * 0.5
}

/// True when the region lies inside `face`, using the rules of the spec.
fn region_inside_face(ctx: &Context, region: &Region, face: &Face, plane_normal: DVec3) -> bool {
    let f_edges = face_edges(face);
    if let Some(step) = region.outline.iter().find(|s| !f_edges.contains(&s.edge)) {
        // The face's loops are edges of the same arrangement, so an edge that isn't one of
        // them lies wholly inside or wholly outside the face. Test its midpoint without a
        // tolerance: a sliver region (a line passing just over `LINEAR_TOL` from a vertex)
        // has its midpoint within `LINEAR_TOL` of the face's loop.
        return point_inside_face_tol(ctx, face, step_midpoint(ctx, step), 0.0);
    }
    let Some(step) = region.outline.first() else {
        return false;
    };
    let (Some(face_dir), Some(region_dir)) = (
        face_use_direction(ctx, face, step.edge),
        Some(step_direction(ctx, step)),
    ) else {
        return false;
    };
    let Some(face_plane) = face_plane_of(ctx, face) else {
        return false;
    };
    let same_facing = face_plane.normal.dot(plane_normal) > 0.0;
    let same_direction = face_dir.dot(region_dir) > 0.0;
    if same_facing {
        same_direction
    } else {
        !same_direction
    }
}

fn walk_is_simple(steps: &[Step]) -> bool {
    if steps.len() < 3 {
        return false;
    }
    let mut seen = BTreeSet::new();
    steps.iter().all(|s| seen.insert(s.from))
}

fn walk_loop(ctx: &Context, steps: &[Step]) -> Option<Loop> {
    let mut uses = Vec::with_capacity(steps.len());
    for step in steps {
        let edge = ctx.edge(step.edge)?;
        let reversed = if edge.ends[0] == step.from && edge.ends[1] == step.to {
            false
        } else if edge.ends[0] == step.to && edge.ends[1] == step.from {
            true
        } else {
            return None;
        };
        uses.push(EdgeUse {
            edge: step.edge,
            reversed,
        });
    }
    Some(Loop { uses })
}

fn rotate_loop(loop_: &mut Loop) {
    if let Some(pos) = loop_
        .uses
        .iter()
        .enumerate()
        .min_by_key(|(_, u)| u.edge.0)
        .map(|(i, _)| i)
    {
        loop_.uses.rotate_left(pos);
    }
}

/// Build the face for a region. The unflipped face fronts `+n`; `flip` reverses every loop
/// so it fronts `-n`. Loops start at their lowest-id edge and holes are ordered by it.
fn region_face(ctx: &Context, region: &Region, flip: bool) -> Option<Face> {
    let mut outer = walk_loop(ctx, &region.outline)?;
    let mut holes = region
        .holes
        .iter()
        .map(|h| walk_loop(ctx, h))
        .collect::<Option<Vec<_>>>()?;
    if flip {
        outer = turned(&outer);
        holes = holes.into_iter().map(|l| turned(&l)).collect();
    }
    rotate_loop(&mut outer);
    for hole in &mut holes {
        rotate_loop(hole);
    }
    holes.sort_by_key(|h| h.uses.first().map(|u| u.edge.0).unwrap_or(u64::MAX));
    Some(Face {
        outer,
        inner: holes,
    })
}

fn find_bridges(adj: &BTreeMap<VertexId, Vec<(EdgeId, VertexId)>>) -> BTreeSet<EdgeId> {
    fn dfs(
        u: VertexId,
        parent: Option<EdgeId>,
        adj: &BTreeMap<VertexId, Vec<(EdgeId, VertexId)>>,
        tin: &mut BTreeMap<VertexId, usize>,
        low: &mut BTreeMap<VertexId, usize>,
        bridges: &mut BTreeSet<EdgeId>,
        timer: &mut usize,
    ) {
        tin.insert(u, *timer);
        low.insert(u, *timer);
        *timer += 1;
        if let Some(neighbours) = adj.get(&u) {
            for &(edge, v) in neighbours {
                if Some(edge) == parent {
                    continue;
                }
                if tin.contains_key(&v) {
                    let tv = tin[&v];
                    if let Some(l) = low.get_mut(&u) {
                        *l = (*l).min(tv);
                    }
                } else {
                    dfs(v, Some(edge), adj, tin, low, bridges, timer);
                    let lv = low[&v];
                    if let Some(l) = low.get_mut(&u) {
                        *l = (*l).min(lv);
                    }
                    if lv > tin[&u] {
                        bridges.insert(edge);
                    }
                }
            }
        }
    }

    let mut tin = BTreeMap::new();
    let mut low = BTreeMap::new();
    let mut bridges = BTreeSet::new();
    let mut timer = 0;
    for &start in adj.keys() {
        if !tin.contains_key(&start) {
            dfs(
                start,
                None,
                adj,
                &mut tin,
                &mut low,
                &mut bridges,
                &mut timer,
            );
        }
    }
    bridges
}

/// The arrangement of all edges lying in `plane`: its bounded regions, each with holes.
fn arrangement(ctx: &Context, plane: &Plane) -> Vec<Region> {
    let Some(normal) = canonical_normal(plane.normal) else {
        return Vec::new();
    };
    let (u_axis, v_axis) = geom::plane_basis(normal);
    let project = |p: DVec3| DVec2::new(p.dot(u_axis), p.dot(v_axis));

    let mut geometry: BTreeMap<EdgeId, (VertexId, VertexId, DVec2, DVec2)> = BTreeMap::new();
    for (id, edge) in ctx.edges() {
        let (Some(a), Some(b)) = (ctx.vertex(edge.ends[0]), ctx.vertex(edge.ends[1])) else {
            continue;
        };
        if plane.signed_distance(a.position).abs() > LINEAR_TOL
            || plane.signed_distance(b.position).abs() > LINEAR_TOL
        {
            continue;
        }
        geometry.insert(
            id,
            (
                edge.ends[0],
                edge.ends[1],
                project(a.position),
                project(b.position),
            ),
        );
    }
    if geometry.is_empty() {
        return Vec::new();
    }

    let mut adj: BTreeMap<VertexId, Vec<(EdgeId, VertexId)>> = BTreeMap::new();
    for (id, (a, b, _, _)) in &geometry {
        adj.entry(*a).or_default().push((*id, *b));
        adj.entry(*b).or_default().push((*id, *a));
    }
    let bridges = find_bridges(&adj);

    let mut turned: BTreeMap<VertexId, Vec<(EdgeId, VertexId, f64)>> = BTreeMap::new();
    for (id, (a, b, a2, b2)) in &geometry {
        if bridges.contains(id) {
            continue;
        }
        let ab = *b2 - *a2;
        let ba = *a2 - *b2;
        turned
            .entry(*a)
            .or_default()
            .push((*id, *b, ab.y.atan2(ab.x)));
        turned
            .entry(*b)
            .or_default()
            .push((*id, *a, ba.y.atan2(ba.x)));
    }
    for list in turned.values_mut() {
        list.sort_by(|x, y| x.2.total_cmp(&y.2));
    }
    if turned.is_empty() {
        return Vec::new();
    }

    let half_step = |edge: EdgeId, forward: bool| -> Option<(VertexId, VertexId)> {
        let (a, b, _, _) = geometry.get(&edge)?;
        Some(if forward { (*a, *b) } else { (*b, *a) })
    };
    let next_half = |edge: EdgeId, at: VertexId| -> Option<(EdgeId, bool)> {
        let list = turned.get(&at)?;
        let pos = list.iter().position(|(e, _, _)| *e == edge)?;
        let prev = (pos + list.len() - 1) % list.len();
        let (next_edge, next_vertex, _) = list[prev];
        let (a, _, _, _) = geometry.get(&next_edge)?;
        let forward = *a == at && *a != next_vertex;
        Some((next_edge, forward))
    };

    let mut visited: BTreeSet<(EdgeId, bool)> = BTreeSet::new();
    struct RawWalk {
        steps: Vec<Step>,
        points: Vec<DVec2>,
        area: f64,
        component: usize,
    }
    let mut walks: Vec<RawWalk> = Vec::new();
    for &edge in geometry.keys() {
        for forward in [true, false] {
            if visited.contains(&(edge, forward)) {
                continue;
            }
            let Some((mut from, mut to)) = half_step(edge, forward) else {
                continue;
            };
            let start = (edge, forward);
            let mut cur = start;
            let mut steps = Vec::new();
            loop {
                visited.insert(cur);
                steps.push(Step {
                    edge: cur.0,
                    from,
                    to,
                });
                let Some(next) = next_half(cur.0, to) else {
                    break;
                };
                if next == start {
                    break;
                }
                if visited.contains(&next) {
                    break;
                }
                let Some((nf, nt)) = half_step(next.0, next.1) else {
                    break;
                };
                cur = next;
                from = nf;
                to = nt;
            }
            let points: Vec<DVec2> = steps
                .iter()
                .map(|s| {
                    project(
                        ctx.vertex(s.from)
                            .map(|v| v.position)
                            .unwrap_or(DVec3::ZERO),
                    )
                })
                .collect();
            let area = geom::signed_area_2d(&points);
            walks.push(RawWalk {
                steps,
                points,
                area,
                component: 0,
            });
        }
    }

    // Connected components of the graph with the bridges removed.
    let mut component: BTreeMap<VertexId, usize> = BTreeMap::new();
    let mut next_component = 0;
    for &start in turned.keys() {
        if component.contains_key(&start) {
            continue;
        }
        let id = next_component;
        next_component += 1;
        component.insert(start, id);
        let mut stack = vec![start];
        while let Some(v) = stack.pop() {
            if let Some(list) = turned.get(&v) {
                for &(_, w, _) in list {
                    if let std::collections::btree_map::Entry::Vacant(entry) = component.entry(w) {
                        entry.insert(id);
                        stack.push(w);
                    }
                }
            }
        }
    }
    for walk in &mut walks {
        walk.component = walk
            .steps
            .first()
            .and_then(|s| component.get(&s.from).copied())
            .unwrap_or(0);
    }

    let mut regions: Vec<Region> = Vec::new();
    let mut outline_info: Vec<(usize, usize, Vec<DVec2>, f64)> = Vec::new();
    type Contour = (Vec<Step>, Vec<DVec2>, usize, BTreeSet<EdgeId>);
    let mut contour_info: Vec<Contour> = Vec::new();
    for walk in walks {
        if walk.area > 0.0 {
            let edges: BTreeSet<EdgeId> = walk.steps.iter().map(|s| s.edge).collect();
            let lowest_edge = edges.iter().next().copied().unwrap_or(EdgeId(u64::MAX));
            let index = regions.len();
            regions.push(Region {
                outline: walk.steps,
                holes: Vec::new(),
                edges,
                lowest_edge,
                simple: false,
            });
            outline_info.push((index, walk.component, walk.points, walk.area.abs()));
        } else if walk.area < 0.0 {
            let edges: BTreeSet<EdgeId> = walk.steps.iter().map(|s| s.edge).collect();
            contour_info.push((walk.steps, walk.points, walk.component, edges));
        }
    }

    for (steps, points, comp, edges) in contour_info {
        let Some(first) = points.first() else {
            continue;
        };
        let mut best: Option<(f64, usize)> = None;
        for (index, outline_comp, outline_points, area) in &outline_info {
            if *outline_comp == comp {
                continue;
            }
            if geom::point_in_polygon_2d(*first, outline_points, LINEAR_TOL) != Containment::Inside
            {
                continue;
            }
            if best.is_none_or(|(best_area, _)| *area < best_area) {
                best = Some((*area, *index));
            }
        }
        if let Some((_, index)) = best {
            regions[index].holes.push(steps);
            regions[index].edges.extend(edges);
        }
    }

    for region in &mut regions {
        region.lowest_edge = region
            .edges
            .iter()
            .next()
            .copied()
            .unwrap_or(EdgeId(u64::MAX));
        region.simple =
            walk_is_simple(&region.outline) && region.holes.iter().all(|h| walk_is_simple(h));
    }

    regions
}
