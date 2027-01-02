// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What inference must answer, worked out the plain way: every candidate and every face, no
//! cache, no tree. `infer.rs` agreed with it before `docs/specs/m17-infer-speed.md` and must
//! still agree. Don't speed it up or change it to fit the kernel. Where an axis crosses an edge
//! was added to both with `docs/specs/m22-snap-axis-edge.md`, where two edges cross with
//! `docs/specs/m22-snap-intersection.md`, what a locked direction meets with
//! `docs/specs/m22-snap-lock-meets.md`, and the lines a reference edge gives with
//! `docs/specs/m22-snap-parallel-kernel.md`.

use std::cell::OnceCell;

use drydock_kernel::editpath::EditPath;
use drydock_kernel::geom::{self, Containment, LINEAR_TOL, Plane, SegmentHit};
use drydock_kernel::infer::{Inference, Probe, Relation, Snap};
use drydock_kernel::model::{BodyId, DefinitionId, InstanceId, Model};
use drydock_kernel::select::Entity;
use drydock_kernel::topology::{Context, EdgeId, FaceId};
use glam::{DMat3, DMat4, DVec3};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Root,
    Instance(InstanceId),
    Rest,
}

/// One body placed once.
struct Place<'a> {
    ctx: &'a Context,
    xform: DMat4,
    owner: Owner,
}

struct Polygon {
    /// Owner, index of the place, id: the order that decides ties.
    rank: (Owner, usize, FaceId),
    plane: Plane,
    loops: Vec<Vec<DVec3>>,
}

pub struct Scene<'a> {
    places: Vec<Place<'a>>,
    polygons: Vec<Polygon>,
    /// Every pair of edges is tried once per scene, not once per question.
    intersections: OnceCell<Vec<Candidate>>,
    /// From the open body to the world, without the translation.
    world: DMat3,
}

#[derive(Clone)]
struct Hit {
    snap: Snap,
    point: DVec3,
    /// Distance on screen, depth, owner, index of the place, id, and for an intersection place
    /// and id of the second edge: smallest wins.
    rank: (f64, f64, Owner, usize, u64, (usize, u64)),
    /// The faces that don't hide it, each with the index of its place.
    touching: Vec<(usize, FaceId)>,
}

/// A point to snap to: place and id of what it is on, and the faces there.
#[derive(Clone)]
struct Candidate {
    snap: Snap,
    point: DVec3,
    place: usize,
    id: u64,
    other: (usize, u64),
    touching: Vec<(usize, FaceId)>,
}

impl Candidate {
    fn new(snap: Snap, point: DVec3, place: usize, id: u64, faces: Vec<FaceId>) -> Candidate {
        Candidate {
            snap,
            point,
            place,
            id,
            other: (0, 0),
            touching: faces.into_iter().map(|f| (place, f)).collect(),
        }
    }
}

fn unit(v: DVec3) -> Option<DVec3> {
    let len = v.length();
    (v.is_finite() && len > 0.0 && len.is_finite()).then(|| v / len)
}

/// Distance along the unit ray to the polygon.
fn ray_polygon(f: &Polygon, origin: DVec3, d: DVec3) -> Option<f64> {
    let n = f.plane.normal;
    let denom = d.dot(n);
    if denom.abs() < 1e-12 {
        return None;
    }
    let t = -f.plane.signed_distance(origin) / denom;
    if !t.is_finite() || t <= 1e-9 {
        return None;
    }
    let hit = geom::to_plane_2d(&[origin + d * t], n)[0];
    let side = |l: &[DVec3]| geom::point_in_polygon_2d(hit, &geom::to_plane_2d(l, n), 1e-9);
    let inside = side(&f.loops[0]) != Containment::Outside
        && f.loops[1..].iter().all(|l| side(l) != Containment::Inside);
    inside.then_some(t)
}

/// Parameter on the line `a + s*u` closest to the line `b + t*v`.
fn line_param(a: DVec3, u: DVec3, b: DVec3, v: DVec3) -> Option<f64> {
    let w = a - b;
    let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
    let denom = uu * vv - uv * uv;
    if !denom.is_finite() || denom == 0.0 {
        return None;
    }
    let s = (uv * v.dot(w) - vv * u.dot(w)) / denom;
    s.is_finite().then_some(s)
}

/// Point on the segment nearest to the ray.
fn segment_point(a: DVec3, b: DVec3, origin: DVec3, d: DVec3) -> Option<DVec3> {
    let u = b - a;
    let length = u.length();
    if length == 0.0 || !length.is_finite() {
        return Some(a);
    }
    if d.cross(u).length() <= 1e-12 * length {
        let nearer = (a - origin).dot(d) <= (b - origin).dot(d);
        return Some(if nearer { a } else { b });
    }
    Some(a + u * line_param(a, u, origin, d)?.clamp(0.0, 1.0))
}

/// Where the axis line through `anchor` crosses the edge `a`-`b`: the point of the axis, if the
/// two come within the tolerance of each other. None for an edge that runs along the axis and
/// for a crossing at the anchor itself.
fn axis_crossing(a: DVec3, b: DVec3, anchor: DVec3, axis: DVec3) -> Option<DVec3> {
    let across = |p: DVec3| {
        let q = p - anchor;
        q - axis * q.dot(axis)
    };
    let (from_a, from_b) = (across(a), across(b));
    if from_a.length() <= LINEAR_TOL && from_b.length() <= LINEAR_TOL {
        return None;
    }
    let run = from_b - from_a;
    let s = (-from_a.dot(run) / run.dot(run)).clamp(0.0, 1.0);
    if !s.is_finite() || (from_a + run * s).length() > LINEAR_TOL {
        return None;
    }
    let along = (a + (b - a) * s - anchor).dot(axis);
    (along.abs() > LINEAR_TOL).then(|| anchor + axis * along)
}

/// Where the edges `a` and `b` cross between their ends: the point on `a`.
fn edge_crossing(a: [DVec3; 2], b: [DVec3; 2]) -> Option<DVec3> {
    let hit = geom::segment_intersection(a[0], a[1], b[0], b[1], LINEAR_TOL);
    let SegmentHit::Point { ta, tb } = hit else {
        return None;
    };
    let between = |t: f64| t > 0.0 && t < 1.0;
    (between(ta) && between(tb)).then(|| a[0] + (a[1] - a[0]) * ta)
}

/// Where the line through `anchor` along `a`, both ways, passes through the polygon. None when
/// the anchor is in the polygon's plane: the line leaves it there or runs in it.
fn face_meeting(f: &Polygon, anchor: DVec3, a: DVec3) -> Option<DVec3> {
    if f.plane.signed_distance(anchor).abs() <= LINEAR_TOL {
        return None;
    }
    let ahead = ray_polygon(f, anchor, a).map(|t| anchor + a * t);
    ahead.or_else(|| ray_polygon(f, anchor, -a).map(|t| anchor - a * t))
}

fn inference(probe: &Probe, snap: Snap, point: DVec3) -> Option<Inference> {
    let along = |anchor: DVec3| {
        let delta = point - anchor;
        let length = delta.length();
        if !length.is_finite() || length <= LINEAR_TOL {
            return None;
        }
        let u = delta / length;
        (0..3).find(|&i| u.dot(probe.axes[i]).abs() >= 1.0 - 1e-9)
    };
    let axis = match snap {
        Snap::OnAxis(i) => Some(i),
        _ => probe.anchor.and_then(along),
    };
    Some(Inference {
        point,
        snap,
        axis,
        relation: None,
    })
}

/// The same line, to the tolerance that also names an axis.
fn same_line(u: DVec3, v: DVec3) -> bool {
    u.dot(v).abs() >= 1.0 - 1e-9
}

impl<'a> Scene<'a> {
    pub fn of_context(ctx: &'a Context) -> Scene<'a> {
        let mut scene = Scene {
            places: Vec::new(),
            polygons: Vec::new(),
            intersections: OnceCell::new(),
            world: DMat3::IDENTITY,
        };
        scene.add(ctx, DMat4::IDENTITY, Owner::Root);
        scene
    }

    /// The body open at `path` with, for `rest`, the rest of the model around it.
    pub fn of_model(model: &'a Model, path: &EditPath, rest: bool) -> Option<Scene<'a>> {
        let mut scene = Scene {
            places: Vec::new(),
            polygons: Vec::new(),
            intersections: OnceCell::new(),
            world: DMat3::IDENTITY,
        };
        let open = path.transform(model)?;
        scene.world = DMat3::from_mat4(open);
        if !open.is_finite() || open.determinant().abs() < 1e-12 {
            return None;
        }
        let root = DMat4::IDENTITY;
        scene.add_deep(model, path.body(model)?, root, Owner::Root, &mut Vec::new());
        if !rest {
            return Some(scene);
        }
        let to_open = open.inverse();
        let mut body = BodyId::Root;
        let mut world = DMat4::IDENTITY;
        for &step in &path.steps {
            scene.add(model.body(body)?.geometry(), to_open * world, Owner::Rest);
            for (_, i) in model.visible_instances(body).filter(|(id, _)| *id != step) {
                let inner = BodyId::Definition(i.definition);
                let xform = to_open * world * i.transform;
                scene.add_deep(model, inner, xform, Owner::Rest, &mut Vec::new());
            }
            let instance = model.body(body)?.instance(step)?;
            world *= instance.transform;
            body = BodyId::Definition(instance.definition);
        }
        Some(scene)
    }

    fn add(&mut self, ctx: &'a Context, xform: DMat4, owner: Owner) {
        let place = self.places.len();
        self.places.push(Place { ctx, xform, owner });
        for (id, face) in ctx.faces() {
            let loops: Vec<Vec<DVec3>> = std::iter::once(&face.outer)
                .chain(&face.inner)
                .map(|l| {
                    let points = ctx.loop_points(l).into_iter();
                    points.map(|p| xform.transform_point3(p)).collect()
                })
                .collect();
            if let Some(plane) = geom::fit_plane(&loops[0]) {
                self.polygons.push(Polygon {
                    rank: (owner, place, id),
                    plane,
                    loops,
                });
            }
        }
    }

    fn add_deep(
        &mut self,
        model: &'a Model,
        body: BodyId,
        xform: DMat4,
        owner: Owner,
        inside: &mut Vec<DefinitionId>,
    ) {
        let Some(b) = model.body(body) else {
            return;
        };
        self.add(b.geometry(), xform, owner);
        for (id, i) in model.visible_instances(body) {
            if inside.contains(&i.definition) {
                continue;
            }
            inside.push(i.definition);
            let owner = match owner {
                Owner::Root => Owner::Instance(id),
                other => other,
            };
            let inner = BodyId::Definition(i.definition);
            self.add_deep(model, inner, xform * i.transform, owner, inside);
            inside.pop();
        }
    }

    /// Points worth aiming at: corners, points along edges, middles of faces.
    pub fn aims(&self) -> Vec<DVec3> {
        let mut out = Vec::new();
        for (a, b) in self.edges().map(|(_, _, a, b, _)| (a, b)) {
            out.extend([a, (a + b) / 2.0, a + (b - a) * 0.3]);
        }
        let middle = |f: &Polygon| f.loops[0].iter().sum::<DVec3>() / f.loops[0].len() as f64;
        out.extend(self.polygons.iter().map(middle));
        out
    }

    /// Place, id, ends and faces of every edge.
    fn edges(&self) -> impl Iterator<Item = (usize, EdgeId, DVec3, DVec3, Vec<FaceId>)> {
        self.places.iter().enumerate().flat_map(|(place, p)| {
            p.ctx.edges().filter_map(move |(id, e)| {
                let at = |v| Some(p.xform.transform_point3(p.ctx.vertex(v)?.position));
                let touching = p.ctx.faces_of_edge(id);
                Some((place, id, at(e.ends[0])?, at(e.ends[1])?, touching))
            })
        })
    }

    fn hidden(&self, probe: &Probe, d: DVec3, hit: &Hit) -> bool {
        let p = hit.point;
        let from = match probe.parallel {
            true => p - d * (p - probe.origin).dot(d),
            false => probe.origin,
        };
        let length = (p - from).length();
        if length <= LINEAR_TOL {
            return false;
        }
        let Some(view) = unit(p - from) else {
            return false;
        };
        self.polygons.iter().any(|f| {
            let own = hit.touching.contains(&(f.rank.1, f.rank.2));
            !own && ray_polygon(f, from, view).is_some_and(|t| t < length - LINEAR_TOL)
        })
    }

    /// The best of the points that are in front, in range and not hidden.
    fn best(
        &self,
        probe: &Probe,
        d: DVec3,
        points: impl Iterator<Item = Candidate>,
    ) -> Option<Hit> {
        points
            .filter_map(|c| {
                let point = c.point;
                let depth = (point - probe.origin).dot(d);
                let pixel = (probe.project)(point)?;
                let screen = pixel.distance(probe.cursor);
                let owner = self.places[c.place].owner;
                let rank = (screen, depth, owner, c.place, c.id, c.other);
                (depth > 0.0 && pixel.is_finite() && screen <= probe.radius).then_some(Hit {
                    snap: c.snap,
                    point,
                    rank,
                    touching: c.touching,
                })
            })
            .filter(|hit| !self.hidden(probe, d, hit))
            .min_by(|a, b| a.rank.partial_cmp(&b.rank).expect("no NaN"))
    }

    fn point_snap(&self, probe: &Probe, d: DVec3) -> Option<Hit> {
        let corners = self.places.iter().enumerate().flat_map(|(place, p)| {
            p.ctx.vertices().map(move |(id, v)| {
                let edges = p.ctx.edges_of_vertex(id).into_iter();
                let touching = edges.flat_map(|e| p.ctx.faces_of_edge(e)).collect();
                let at = p.xform.transform_point3(v.position);
                Candidate::new(Snap::Endpoint(id), at, place, id.0, touching)
            })
        });
        let middles = self.edges().map(|(place, id, a, b, faces)| {
            Candidate::new(Snap::Midpoint(id), (a + b) / 2.0, place, id.0, faces)
        });
        let centers = probe.centers.iter().enumerate();
        self.best(probe, d, corners)
            .or_else(|| self.best(probe, d, middles))
            .or_else(|| {
                let points = centers
                    .map(|(i, &p)| Candidate::new(Snap::Center(i), p, 0, i as u64, Vec::new()));
                self.best(probe, d, points)
            })
            .or_else(|| self.best(probe, d, self.intersections().iter().cloned()))
    }

    /// Where two edges cross, for every pair of edges.
    fn intersections(&self) -> &[Candidate] {
        self.intersections.get_or_init(|| self.find_intersections())
    }

    fn find_intersections(&self) -> Vec<Candidate> {
        let edges: Vec<_> = self.edges().collect();
        let mut out = Vec::new();
        for (i, (place, id, a, b, faces)) in edges.iter().enumerate() {
            for (place2, id2, a2, b2, faces2) in &edges[i + 1..] {
                let Some(point) = edge_crossing([*a, *b], [*a2, *b2]) else {
                    continue;
                };
                let snap = Snap::Intersection(*id, *id2);
                let mut c = Candidate::new(snap, point, *place, id.0, faces.clone());
                c.other = (*place2, id2.0);
                c.touching.extend(faces2.iter().map(|&f| (*place2, f)));
                out.push(c);
            }
        }
        out
    }

    /// Where two edges cross: more points worth aiming at.
    pub fn intersection_aims(&self) -> Vec<DVec3> {
        self.intersections().iter().map(|c| c.point).collect()
    }

    /// The point of every edge nearest to the ray.
    fn on_edges(&self, probe: &Probe, d: DVec3) -> impl Iterator<Item = Candidate> {
        let origin = probe.origin;
        self.edges().filter_map(move |(place, id, a, b, faces)| {
            let p = segment_point(a, b, origin, d)?;
            Some(Candidate::new(Snap::OnEdge(id), p, place, id.0, faces))
        })
    }

    fn edge_snap(&self, probe: &Probe, d: DVec3) -> Option<Hit> {
        self.best(probe, d, self.on_edges(probe, d))
    }

    /// Every crossing of an axis through `anchor` with an edge, and the axis it is on.
    fn crossings(
        &self,
        anchor: DVec3,
        axes: [DVec3; 3],
    ) -> impl Iterator<Item = (usize, Candidate)> {
        self.edges().flat_map(move |(place, id, a, b, faces)| {
            (0..3).filter_map(move |i| {
                let p = axis_crossing(a, b, anchor, axes[i])?;
                let snap = Snap::OnEdge(id);
                Some((i, Candidate::new(snap, p, place, id.0, faces.clone())))
            })
        })
    }

    /// Where the axes through `anchor` cross edges: more points worth aiming at.
    pub fn crossing_aims(&self, anchor: DVec3, axes: [DVec3; 3]) -> Vec<DVec3> {
        self.crossings(anchor, axes).map(|c| c.1.point).collect()
    }

    /// The best crossing of an axis with an edge. The lowest axis wins a tie on one edge.
    fn crossing_snap(&self, probe: &Probe, d: DVec3) -> Option<(Inference, f64)> {
        let anchor = probe.anchor?;
        let on_axis = |i: usize| {
            let points = self
                .crossings(anchor, probe.axes)
                .filter(move |c| c.0 == i && d.cross(probe.axes[i]).length() >= 1e-9)
                .map(|(_, c)| c);
            Some((i, self.best(probe, d, points)?))
        };
        let (i, hit) = (0..3)
            .filter_map(on_axis)
            .min_by(|(_, a), (_, b)| a.rank.partial_cmp(&b.rank).expect("no NaN"))?;
        let crossing = Inference {
            point: hit.point,
            snap: hit.snap,
            axis: Some(i),
            relation: None,
        };
        Some((crossing, hit.rank.0))
    }

    fn axis_snap(&self, probe: &Probe, d: DVec3) -> Option<Hit> {
        let anchor = probe.anchor?;
        let points = probe.axes.iter().enumerate().filter_map(|(i, &axis)| {
            if d.cross(axis).length() < 1e-9 {
                return None;
            }
            let p = anchor + axis * line_param(anchor, axis, probe.origin, d)?;
            Some(Candidate::new(Snap::OnAxis(i), p, 0, i as u64, Vec::new()))
        });
        self.best(probe, d, points)
    }

    fn first_face(&self, origin: DVec3, d: DVec3) -> Option<(&Polygon, f64)> {
        self.polygons
            .iter()
            .filter_map(|f| Some((f, ray_polygon(f, origin, d)?)))
            .min_by(|(f, t), (g, u)| (t, f.rank).partial_cmp(&(u, g.rank)).expect("no NaN"))
    }

    pub fn ray_face(&self, origin: DVec3, dir: DVec3) -> Option<(FaceId, f64)> {
        self.first_face(origin, unit(dir)?)
            .map(|(f, t)| (f.rank.2, t))
    }

    /// Every place where the line through `anchor` along `a` crosses an edge.
    fn edge_meetings(&self, anchor: DVec3, a: DVec3) -> Vec<Candidate> {
        let edges = self.edges().filter_map(|(place, id, from, to, faces)| {
            let p = axis_crossing(from, to, anchor, a)?;
            Some(Candidate::new(Snap::OnEdge(id), p, place, id.0, faces))
        });
        edges.collect()
    }

    /// Every place where the line through `anchor` along `a` passes through a face.
    fn face_meetings(&self, anchor: DVec3, a: DVec3) -> Vec<Candidate> {
        let faces = self.polygons.iter().filter_map(|f| {
            let p = face_meeting(f, anchor, a)?;
            let (_, place, id) = f.rank;
            Some(Candidate::new(Snap::OnFace(id), p, place, id.0, vec![id]))
        });
        faces.collect()
    }

    /// Where a line through `anchor` along `a` meets edges and faces: more points worth aiming
    /// at.
    pub fn lock_aims(&self, anchor: DVec3, a: DVec3) -> Vec<DVec3> {
        let a = unit(a).expect("a direction");
        let (edges, faces) = (self.edge_meetings(anchor, a), self.face_meetings(anchor, a));
        edges.iter().chain(&faces).map(|c| c.point).collect()
    }

    /// Under a lock with no point in reach: what the line through `anchor` along `a` meets.
    fn lock_meeting(&self, probe: &Probe, d: DVec3, anchor: DVec3, a: DVec3) -> (Snap, DVec3) {
        let to_viewer = d.cross(a).length() < 1e-9;
        let along = match line_param(anchor, a, probe.origin, d) {
            Some(s) if !to_viewer => anchor + a * s,
            _ => anchor,
        };
        let edges = self.edge_meetings(anchor, a);
        if !to_viewer {
            let near = self
                .best(probe, d, edges.iter().cloned())
                .or_else(|| self.best(probe, d, self.face_meetings(anchor, a).into_iter()));
            if let Some(hit) = near {
                return (hit.snap, hit.point);
            }
        }
        let met = |place: usize, id: u64| edges.iter().find(|m| (m.place, m.id) == (place, id));
        let crossed = self
            .on_edges(probe, d)
            .filter(|c| met(c.place, c.id).is_some());
        if let Some(hit) = self.best(probe, d, crossed) {
            let crossing = met(hit.rank.3, hit.rank.4).expect("kept above");
            return (hit.snap, crossing.point);
        }
        let on_line = Candidate::new(Snap::Along, along, 0, 0, Vec::new());
        if !to_viewer && self.best(probe, d, std::iter::once(on_line)).is_some() {
            return (Snap::Along, along);
        }
        if let Some((f, _)) = self.first_face(probe.origin, d)
            && let Some(p) = face_meeting(f, anchor, a)
        {
            return (Snap::OnFace(f.rank.2), p);
        }
        (Snap::Along, along)
    }

    /// The direction of a reference edge in the world.
    fn run(&self, [a, b]: [DVec3; 2]) -> Option<DVec3> {
        unit(self.world * (b - a))
    }

    /// The directions in the open body that are perpendicular to the edge in the world, when
    /// `normal` is the drawing plane's in the world, or when there is none.
    fn perpendiculars(
        &self,
        edge: [DVec3; 2],
        anchor: DVec3,
        up: DVec3,
        normal: Option<DVec3>,
    ) -> Vec<DVec3> {
        let (Some(r), Some(up)) = (self.run(edge), unit(self.world * up)) else {
            return Vec::new();
        };
        let in_world = match normal {
            Some(n) if !same_line(n, r) => vec![n.cross(r)],
            _ if !same_line(up, r) => {
                let level = up.cross(r);
                vec![level, r.cross(level)]
            }
            _ => {
                let w = self.world * (edge[0] - anchor);
                let foot = w - r * w.dot(r);
                Vec::from_iter((foot.length() > LINEAR_TOL).then_some(foot))
            }
        };
        let back = self.world.inverse();
        in_world.into_iter().map(|p| back * p).collect()
    }

    /// The lines through the anchor to snap to for a reference edge, in the order that decides
    /// between lines that look the same.
    fn lines(&self, probe: &Probe, d: DVec3, edge: [DVec3; 2]) -> Vec<(Relation, DVec3)> {
        let Some(anchor) = probe.anchor else {
            return Vec::new();
        };
        let normal = self
            .first_face(probe.origin, d)
            .map(|(f, _)| f.plane)
            .filter(|plane| plane.signed_distance(anchor).abs() <= LINEAR_TOL)
            .and_then(|plane| unit(self.world.inverse().transpose() * plane.normal));
        let across = self.perpendiculars(edge, anchor, probe.axes[2], normal);
        std::iter::once((Relation::Parallel, edge[1] - edge[0]))
            .chain(across.into_iter().map(|p| (Relation::Perpendicular, p)))
            .filter_map(|(relation, p)| Some((relation, unit(p)?)))
            .filter(|(_, p)| !probe.axes.iter().any(|&axis| same_line(*p, axis)))
            .collect()
    }

    /// Ends of every edge.
    pub fn edge_ends(&self) -> Vec<[DVec3; 2]> {
        self.edges().map(|(_, _, a, b, _)| [a, b]).collect()
    }

    /// On the lines a reference edge gives, and where those cross edges: more points worth
    /// aiming at.
    pub fn line_aims(&self, anchor: DVec3, edge: [DVec3; 2], up: DVec3) -> Vec<DVec3> {
        let mut directions = self.perpendiculars(edge, anchor, up, None);
        directions.push(edge[1] - edge[0]);
        let mut out = Vec::new();
        for a in directions.into_iter().filter_map(unit) {
            out.extend([anchor + a * 1.7, anchor - a * 2.3]);
            out.extend(self.edge_meetings(anchor, a).iter().map(|c| c.point));
        }
        out
    }

    /// The ends of the edge under the cursor.
    pub fn edge_under(&self, probe: &Probe) -> Option<[DVec3; 2]> {
        if !probe.origin.is_finite() || !probe.cursor.is_finite() {
            return None;
        }
        let hit = self.edge_snap(probe, unit(probe.dir)?)?;
        let (_, _, a, b, _) = self
            .edges()
            .find(|(place, id, ..)| (*place, id.0) == (hit.rank.3, hit.rank.4))?;
        Some([a, b])
    }

    /// The answer with a reference edge.
    pub fn infer_with_edge(&self, probe: &Probe, edge: [DVec3; 2]) -> Option<Inference> {
        let plain = self.infer(probe);
        let (Some(anchor), Some(r), Some(d)) = (probe.anchor, self.run(edge), unit(probe.dir))
        else {
            return plain;
        };
        let along_axis_or_nowhere =
            |i: &Inference| i.axis.is_some() || (i.point - anchor).length() <= LINEAR_TOL;
        if let Some(a) = probe.lock.and_then(unit) {
            let c = unit(self.world * a)?.dot(r);
            let plain = plain?;
            let relation = match () {
                _ if along_axis_or_nowhere(&plain) => None,
                _ if c.abs() >= 1.0 - 1e-9 => Some(Relation::Parallel),
                _ if c * c <= 2e-9 => Some(Relation::Perpendicular),
                _ => None,
            };
            return Some(Inference { relation, ..plain });
        }
        let lines = self.lines(probe, d, edge);
        // The axes come first, then each line that is nearer by more than a hundredth of a pixel.
        let nearest = |axis: Option<f64>, find: &dyn Fn(DVec3) -> Option<Hit>| {
            let mut screen = axis;
            let mut best = None;
            for &(relation, a) in lines.iter().filter(|(_, a)| d.cross(*a).length() >= 1e-9) {
                if let Some(hit) = find(a)
                    && screen.is_none_or(|s| hit.rank.0 < s - 0.01)
                {
                    screen = Some(hit.rank.0);
                    best = Some(Inference {
                        point: hit.point,
                        snap: hit.snap,
                        axis: None,
                        relation: Some(relation),
                    });
                }
            }
            best
        };
        if self.point_snap(probe, d).is_none() {
            let axis = self.crossing_snap(probe, d).map(|(_, screen)| screen);
            let crossing = nearest(axis, &|a| {
                self.best(probe, d, self.edge_meetings(anchor, a).into_iter())
            });
            if crossing.is_some() {
                return crossing;
            }
            if axis.is_none() && self.edge_snap(probe, d).is_none() {
                let axis = self.axis_snap(probe, d).map(|hit| hit.rank.0);
                let on_line = nearest(axis, &|a| {
                    let p = anchor + a * line_param(anchor, a, probe.origin, d)?;
                    let c = Candidate::new(Snap::Along, p, 0, 0, Vec::new());
                    self.best(probe, d, std::iter::once(c))
                });
                if on_line.is_some() {
                    return on_line;
                }
            }
        }
        let plain = plain?;
        let u = unit(plain.point - anchor).filter(|_| !along_axis_or_nowhere(&plain));
        let line = lines
            .iter()
            .find(|(_, a)| u.is_some_and(|u| same_line(u, *a)));
        Some(Inference {
            relation: line.map(|l| l.0),
            ..plain
        })
    }

    pub fn infer(&self, probe: &Probe) -> Option<Inference> {
        if !probe.origin.is_finite() || !probe.cursor.is_finite() {
            return None;
        }
        let d = unit(probe.dir)?;
        if let (Some(anchor), Some(a)) = (probe.anchor, probe.lock.and_then(unit)) {
            if let Some(hit) = self.point_snap(probe, d) {
                let point = anchor + a * ((hit.point - anchor).dot(a));
                return inference(probe, hit.snap, point);
            }
            let (snap, point) = self.lock_meeting(probe, d, anchor, a);
            return inference(probe, snap, point);
        }
        let point = self.point_snap(probe, d);
        if point.is_none()
            && let Some((crossing, _)) = self.crossing_snap(probe, d)
        {
            return Some(crossing);
        }
        let hit = point
            .or_else(|| self.edge_snap(probe, d))
            .or_else(|| self.axis_snap(probe, d));
        if let Some(hit) = hit {
            return inference(probe, hit.snap, hit.point);
        }
        if let Some((f, t)) = self.first_face(probe.origin, unit(d)?) {
            return inference(probe, Snap::OnFace(f.rank.2), probe.origin + d * t);
        }
        let up = probe.axes[2];
        let base = probe.anchor.unwrap_or(DVec3::ZERO);
        let denom = d.dot(up);
        let t = -up.dot(probe.origin - base) / denom;
        if denom.abs() < 1e-12 || t.is_nan() || t < 0.0 {
            return None;
        }
        inference(probe, Snap::Ground, probe.origin + d * t)
    }

    pub fn pick(&self, probe: &Probe) -> Option<Entity> {
        if !probe.origin.is_finite() || !probe.cursor.is_finite() {
            return None;
        }
        let d = unit(probe.dir)?;
        let (owner, entity) = match self.edge_snap(probe, d) {
            Some(Hit {
                snap: Snap::OnEdge(edge),
                rank,
                ..
            }) => (rank.2, Entity::Edge(edge)),
            _ => {
                let (f, _) = self.first_face(probe.origin, unit(d)?)?;
                (f.rank.0, Entity::Face(f.rank.2))
            }
        };
        match owner {
            Owner::Root => Some(entity),
            Owner::Instance(id) => Some(Entity::Instance(id)),
            Owner::Rest => None,
        }
    }
}
