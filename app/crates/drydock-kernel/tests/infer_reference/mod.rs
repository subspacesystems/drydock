// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What inference must answer, worked out the plain way: every candidate and every face, no
//! cache, no tree. `infer.rs` agreed with it before `docs/specs/m17-infer-speed.md` and must
//! still agree. Don't speed it up or change it to fit the kernel. Where an axis crosses an edge
//! was added to both with `docs/specs/m22-snap-axis-edge.md`.

use drydock_kernel::editpath::EditPath;
use drydock_kernel::geom::{self, Containment, LINEAR_TOL, Plane};
use drydock_kernel::infer::{Inference, Probe, Snap};
use drydock_kernel::model::{BodyId, DefinitionId, InstanceId, Model};
use drydock_kernel::select::Entity;
use drydock_kernel::topology::{Context, FaceId};
use glam::{DMat4, DVec3};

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
}

#[derive(Clone)]
struct Hit {
    snap: Snap,
    point: DVec3,
    /// Distance on screen, depth, owner, index of the place, id: smallest wins.
    rank: (f64, f64, Owner, usize, u64),
    touching: Vec<FaceId>,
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
    Some(Inference { point, snap, axis })
}

impl<'a> Scene<'a> {
    pub fn of_context(ctx: &'a Context) -> Scene<'a> {
        let mut scene = Scene {
            places: Vec::new(),
            polygons: Vec::new(),
        };
        scene.add(ctx, DMat4::IDENTITY, Owner::Root);
        scene
    }

    /// The body open at `path` with, for `rest`, the rest of the model around it.
    pub fn of_model(model: &'a Model, path: &EditPath, rest: bool) -> Option<Scene<'a>> {
        let mut scene = Scene {
            places: Vec::new(),
            polygons: Vec::new(),
        };
        let open = path.transform(model)?;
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
    fn edges(
        &self,
    ) -> impl Iterator<
        Item = (
            usize,
            drydock_kernel::topology::EdgeId,
            DVec3,
            DVec3,
            Vec<FaceId>,
        ),
    > {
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
            let own = f.rank.1 == hit.rank.3 && hit.touching.contains(&f.rank.2);
            !own && ray_polygon(f, from, view).is_some_and(|t| t < length - LINEAR_TOL)
        })
    }

    /// The best of the points that are in front, in range and not hidden.
    fn best(
        &self,
        probe: &Probe,
        d: DVec3,
        points: impl Iterator<Item = (Snap, DVec3, usize, u64, Vec<FaceId>)>,
    ) -> Option<Hit> {
        points
            .filter_map(|(snap, point, place, id, touching)| {
                let depth = (point - probe.origin).dot(d);
                let pixel = (probe.project)(point)?;
                let screen = pixel.distance(probe.cursor);
                let rank = (screen, depth, self.places[place].owner, place, id);
                (depth > 0.0 && pixel.is_finite() && screen <= probe.radius).then_some(Hit {
                    snap,
                    point,
                    rank,
                    touching,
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
                (Snap::Endpoint(id), at, place, id.0, touching)
            })
        });
        let middles = self.edges().map(|(place, id, a, b, faces)| {
            (Snap::Midpoint(id), (a + b) / 2.0, place, id.0, faces)
        });
        let centers = probe.centers.iter().enumerate();
        self.best(probe, d, corners)
            .or_else(|| self.best(probe, d, middles))
            .or_else(|| {
                let points = centers.map(|(i, &p)| (Snap::Center(i), p, 0, i as u64, Vec::new()));
                self.best(probe, d, points)
            })
    }

    fn edge_snap(&self, probe: &Probe, d: DVec3) -> Option<Hit> {
        let points = self.edges().filter_map(|(place, id, a, b, faces)| {
            let p = segment_point(a, b, probe.origin, d)?;
            Some((Snap::OnEdge(id), p, place, id.0, faces))
        });
        self.best(probe, d, points)
    }

    /// Every crossing of an axis through `anchor` with an edge, and the axis it is on.
    fn crossings(
        &self,
        anchor: DVec3,
        axes: [DVec3; 3],
    ) -> impl Iterator<Item = (usize, Snap, DVec3, usize, u64, Vec<FaceId>)> {
        self.edges().flat_map(move |(place, id, a, b, faces)| {
            (0..3).filter_map(move |i| {
                let p = axis_crossing(a, b, anchor, axes[i])?;
                Some((i, Snap::OnEdge(id), p, place, id.0, faces.clone()))
            })
        })
    }

    /// Where the axes through `anchor` cross edges: more points worth aiming at.
    pub fn crossing_aims(&self, anchor: DVec3, axes: [DVec3; 3]) -> Vec<DVec3> {
        self.crossings(anchor, axes).map(|c| c.2).collect()
    }

    /// The best crossing of an axis with an edge. The lowest axis wins a tie on one edge.
    fn crossing_snap(&self, probe: &Probe, d: DVec3) -> Option<Inference> {
        let anchor = probe.anchor?;
        let on_axis = |i: usize| {
            let points = self
                .crossings(anchor, probe.axes)
                .filter(move |c| c.0 == i && d.cross(probe.axes[i]).length() >= 1e-9)
                .map(|(_, snap, p, place, id, faces)| (snap, p, place, id, faces));
            Some((i, self.best(probe, d, points)?))
        };
        let (i, hit) = (0..3)
            .filter_map(on_axis)
            .min_by(|(_, a), (_, b)| a.rank.partial_cmp(&b.rank).expect("no NaN"))?;
        Some(Inference {
            point: hit.point,
            snap: hit.snap,
            axis: Some(i),
        })
    }

    fn axis_snap(&self, probe: &Probe, d: DVec3) -> Option<Hit> {
        let anchor = probe.anchor?;
        let points = probe.axes.iter().enumerate().filter_map(|(i, &axis)| {
            if d.cross(axis).length() < 1e-9 {
                return None;
            }
            let p = anchor + axis * line_param(anchor, axis, probe.origin, d)?;
            Some((Snap::OnAxis(i), p, 0, i as u64, Vec::new()))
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
            let point = match line_param(anchor, a, probe.origin, d) {
                Some(s) if d.cross(a).length() >= 1e-9 => anchor + a * s,
                _ => anchor,
            };
            return inference(probe, Snap::Along, point);
        }
        let point = self.point_snap(probe, d);
        if point.is_none()
            && let Some(crossing) = self.crossing_snap(probe, d)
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
