// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Inference: where the cursor's point lands while a drawing tool runs, what it snapped to,
//! and what entity is under the cursor.
//!
//! Behaviour: `docs/specs/m2-inference.md`. Works on one context, in its own coordinates;
//! instances are not entered.

use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::ops::{ControlFlow, Range};
use std::rc::Rc;

use crate::boxtree::BoxTree;
use crate::editpath::EditPath;
use crate::geom::{self, Containment};
use crate::model::{BodyId, DefinitionId, InstanceId, MaterialId, Model};
use crate::select::Entity;
use crate::topology::{Context, EdgeId, FaceId, VertexId};
use glam::{DMat3, DMat4, DVec2, DVec3};

const TOL: f64 = geom::LINEAR_TOL;

/// The cursor, the view and what the running tool knows. Points are in the context's
/// coordinates.
pub struct Probe<'a> {
    /// Cursor, screen pixels.
    pub cursor: DVec2,
    /// Start of the ray through the cursor (the eye for a perspective view).
    pub origin: DVec3,
    /// Direction of the ray through the cursor. Need not be unit length.
    pub dir: DVec3,
    /// True for a parallel view: every pixel's ray has direction `dir`.
    pub parallel: bool,
    /// Maps a point to screen pixels; `None` when it can't be seen.
    pub project: &'a dyn Fn(DVec3) -> Option<DVec2>,
    /// Snap radius, pixels.
    pub radius: f64,
    /// The tool's last placed point, for axis inference and the direction lock.
    pub anchor: Option<DVec3>,
    /// Axis directions in red, green, blue order (unit length, orthogonal).
    pub axes: [DVec3; 3],
    /// Extra points that snap as centers (arc and circle centers known to the tool).
    pub centers: &'a [DVec3],
    /// Direction lock: the result stays on the line through `anchor` along this direction, and
    /// ends where that line meets the edge or face pointed at.
    pub lock: Option<DVec3>,
}

/// What the inferred point snapped to, highest priority first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snap {
    Endpoint(VertexId),
    Midpoint(EdgeId),
    /// Index into `Probe::centers`.
    Center(usize),
    /// Where two edges cross between their ends. They need not be in the same body; the first is
    /// the open body's own, when one of them is.
    Intersection(EdgeId, EdgeId),
    /// On an edge, under the cursor, where an axis from the anchor crosses it, or where the
    /// lock line crosses it.
    OnEdge(EdgeId),
    /// Index into `Probe::axes`.
    OnAxis(usize),
    /// On a face, under the cursor or where the lock line passes through it.
    OnFace(FaceId),
    /// On the ground plane, or the horizontal plane through the anchor.
    Ground,
    /// On the lock line, or on a line that a [`Reference`] gives (`Inference::relation` and
    /// `Inference::from_point` say which), nothing else snapped.
    Along,
}

/// How a direction from the anchor lies to the reference edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Parallel,
    Perpendicular,
}

/// What the user pointed at before, to take directions from. Only for the question it is passed
/// with: nothing keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reference {
    /// The ends of an edge, from [`edge_under`], in the open body's coordinates.
    pub edge: Option<[DVec3; 2]>,
    /// A point whose axis lines are offered, in the open body's coordinates. Any point will do:
    /// the `Inference::point` of an earlier answer, say, on a corner deep in a component.
    pub point: Option<DVec3>,
    /// Index into `Probe::axes`: the result stays on the line through `point` along that axis,
    /// as `Probe::lock` keeps it on a line through the anchor. Needs no anchor. An active
    /// `Probe::lock` goes first.
    pub point_lock: Option<usize>,
}

/// The point a tool should use, and the hint to draw for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inference {
    pub point: DVec3,
    pub snap: Snap,
    /// Index into `Probe::axes` when `point - anchor` runs along that axis, including a
    /// crossing where an axis from the anchor meets an edge.
    pub axis: Option<usize>,
    /// How `point - anchor` lies to the reference edge, when it runs along a line that edge
    /// gives and not along an axis.
    pub relation: Option<Relation>,
    /// Index into `Probe::axes` when the point is on the line through [`Reference::point`] along
    /// that axis, and the anchor is not on that line.
    pub from_point: Option<usize>,
}

/// The nearest face the ray from `origin` along `dir` passes through, and the distance to
/// it along the unit ray.
pub fn ray_face(ctx: &Context, origin: DVec3, dir: DVec3) -> Option<(FaceId, f64)> {
    let d = unit(dir)?;
    let mut best: Option<(FaceId, f64)> = None;
    for (id, _) in ctx.faces() {
        let Some(t) = face_t(ctx, id, origin, d) else {
            continue;
        };
        let better = match best {
            None => true,
            Some((best_id, best_t)) => t < best_t || (t == best_t && id < best_id),
        };
        if better {
            best = Some((id, t));
        }
    }
    best
}

/// The inferred point for the cursor.
pub fn infer(ctx: &Context, probe: &Probe) -> Option<Inference> {
    let d = valid_probe(probe)?;
    let flat = flatten_context(ctx);
    infer_flat(&flat, &Source::Bare(ctx), probe, d, None)
}

/// The entity under the cursor: a visible edge within the snap radius, else the face the
/// ray hits first.
pub fn pick(ctx: &Context, probe: &Probe) -> Option<Entity> {
    let d = valid_probe(probe)?;
    let flat = flatten_context(ctx);
    pick_flat(&flat, &Source::Bare(ctx), probe, d)
}

// -- input -------------------------------------------------------------------------

fn unit(v: DVec3) -> Option<DVec3> {
    if !v.is_finite() {
        return None;
    }
    let len = v.length();
    if len > 0.0 && len.is_finite() {
        Some(v / len)
    } else {
        None
    }
}

fn valid_probe(probe: &Probe) -> Option<DVec3> {
    if !probe.origin.is_finite() || !probe.cursor.is_finite() {
        return None;
    }
    unit(probe.dir)
}

fn depth(probe: &Probe, p: DVec3, d: DVec3) -> f64 {
    (p - probe.origin).dot(d)
}

fn screen_distance(probe: &Probe, p: DVec3) -> Option<f64> {
    let s = (probe.project)(p)?;
    if !s.is_finite() {
        return None;
    }
    Some(s.distance(probe.cursor))
}

fn in_range(probe: &Probe, p: DVec3) -> Option<f64> {
    let d = screen_distance(probe, p)?;
    if d <= probe.radius { Some(d) } else { None }
}

// -- ray/face ----------------------------------------------------------------------

/// Distance from `origin` along the unit ray `d` to the polygon on `plane`, when the ray hits
/// its interior or boundary.
fn polygon_ray_t(
    plane: geom::Plane,
    outer: &[DVec3],
    inner: &[Vec<DVec3>],
    origin: DVec3,
    d: DVec3,
) -> Option<f64> {
    let denom = d.dot(plane.normal);
    if denom.abs() < 1e-12 {
        return None;
    }
    let t = -plane.signed_distance(origin) / denom;
    if !t.is_finite() || t <= 1e-9 {
        return None;
    }

    let hit = origin + d * t;
    let hit2 = geom::to_plane_2d(&[hit], plane.normal)[0];
    let outer = geom::to_plane_2d(outer, plane.normal);
    if !matches!(
        geom::point_in_polygon_2d(hit2, &outer, 1e-9),
        Containment::Inside | Containment::Boundary
    ) {
        return None;
    }

    for hole in inner {
        let points = geom::to_plane_2d(hole, plane.normal);
        if geom::point_in_polygon_2d(hit2, &points, 1e-9) == Containment::Inside {
            return None;
        }
    }

    Some(t)
}

/// Distance along the unit ray to `face`, when the ray hits its interior or boundary.
fn face_t(ctx: &Context, face_id: FaceId, origin: DVec3, d: DVec3) -> Option<f64> {
    let face = ctx.face(face_id)?;
    let outer = ctx.loop_points(&face.outer);
    let plane = geom::fit_plane(&outer)?;
    let inner: Vec<Vec<DVec3>> = face
        .inner
        .iter()
        .map(|loop_| ctx.loop_points(loop_))
        .collect();
    polygon_ray_t(plane, &outer, &inner, origin, d)
}

// -- candidates --------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Root,
    Instance(InstanceId),
    Rest,
}

impl Owner {
    fn rank(self) -> (u8, u64) {
        match self {
            Owner::Root => (0, 0),
            Owner::Instance(id) => (1, id.0),
            Owner::Rest => (2, 0),
        }
    }
}

#[derive(Clone, Copy)]
struct Hit {
    snap: Snap,
    point: DVec3,
    screen: f64,
    depth: f64,
    owner: Owner,
    context: u64,
    id: u64,
    other: (u64, u64),
    axis: Option<usize>,
}

fn better(a: &Hit, b: &Hit) -> bool {
    if a.screen != b.screen {
        a.screen < b.screen
    } else if a.depth != b.depth {
        a.depth < b.depth
    } else if a.owner != b.owner {
        a.owner.rank() < b.owner.rank()
    } else if a.context != b.context {
        a.context < b.context
    } else if a.id != b.id {
        a.id < b.id
    } else {
        a.other < b.other
    }
}

// -- ground and axis ---------------------------------------------------------------

fn ground_point(probe: &Probe, d: DVec3) -> Option<DVec3> {
    let base = probe.anchor.unwrap_or(DVec3::ZERO);
    let normal = probe.axes[2];
    let denom = d.dot(normal);
    if denom.abs() < 1e-12 {
        return None;
    }
    let t = -normal.dot(probe.origin - base) / denom;
    if t >= 0.0 {
        Some(probe.origin + d * t)
    } else {
        None
    }
}

fn inference(probe: &Probe, snap: Snap, point: DVec3) -> Inference {
    let axis = match snap {
        Snap::OnAxis(i) => Some(i),
        _ => axis_for(probe, point),
    };
    Inference {
        point,
        snap,
        axis,
        relation: None,
        from_point: None,
    }
}

fn same_line(u: DVec3, v: DVec3) -> bool {
    u.dot(v).abs() >= 1.0 - 1e-9
}

fn axis_for(probe: &Probe, point: DVec3) -> Option<usize> {
    let anchor = probe.anchor?;
    let delta = point - anchor;
    let length = delta.length();
    if !length.is_finite() || length <= TOL {
        return None;
    }
    let u = delta / length;
    for (i, &axis) in probe.axes.iter().enumerate() {
        if u.dot(axis).abs() >= 1.0 - 1e-9 {
            return Some(i);
        }
    }
    None
}

// -- lines and segments ------------------------------------------------------------

/// Parameter `s` on the line `a + s*u` at the point closest to the line `b + t*v`.
fn line_param(a: DVec3, u: DVec3, b: DVec3, v: DVec3) -> Option<f64> {
    let w = a - b;
    let uu = u.dot(u);
    let uv = u.dot(v);
    let vv = v.dot(v);
    let uw = u.dot(w);
    let vw = v.dot(w);
    let denom = uu * vv - uv * uv;
    if !denom.is_finite() || denom == 0.0 {
        return None;
    }
    let s = (uv * vw - vv * uw) / denom;
    if s.is_finite() { Some(s) } else { None }
}

fn segment_point_nearest_ray(a: DVec3, b: DVec3, origin: DVec3, d: DVec3) -> Option<DVec3> {
    let u = b - a;
    let length = u.length();
    if length == 0.0 || !length.is_finite() {
        return Some(a);
    }
    if d.cross(u).length() <= 1e-12 * length {
        let da = (a - origin).dot(d);
        let db = (b - origin).dot(d);
        return Some(if da <= db { a } else { b });
    }
    let s = line_param(a, u, origin, d)?;
    Some(a + u * s.clamp(0.0, 1.0))
}

// -- flattened geometry ------------------------------------------------------------

struct FlatVertex {
    id: VertexId,
    pos: DVec3,
    context: u64,
}

struct FlatEdge {
    id: EdgeId,
    a: DVec3,
    b: DVec3,
    context: u64,
}

struct FlatFace {
    id: FaceId,
    context: u64,
    plane: geom::Plane,
    outer: Vec<DVec3>,
    inner: Vec<Vec<DVec3>>,
}

#[derive(Clone, Copy)]
struct FlatContext {
    owner: Owner,
    body: BodyId,
}

struct FlatIntersection {
    point: DVec3,
    context: u64,
    id: EdgeId,
    other_context: u64,
    other_id: EdgeId,
}

#[derive(Default)]
struct Flat {
    vertices: Vec<FlatVertex>,
    edges: Vec<FlatEdge>,
    faces: Vec<FlatFace>,
    contexts: Vec<FlatContext>,
    tree: BoxTree,
    intersections: OnceCell<Vec<FlatIntersection>>,
}

impl Flat {
    fn owner(&self, context: u64) -> Owner {
        self.contexts
            .get(context as usize)
            .map_or(Owner::Root, |c| c.owner)
    }

    fn intersections(&self) -> &[FlatIntersection] {
        self.intersections.get_or_init(|| {
            let edge_boxes = self
                .edges
                .iter()
                .map(|edge| {
                    (
                        edge.a.min(edge.b) - DVec3::splat(TOL),
                        edge.a.max(edge.b) + DVec3::splat(TOL),
                    )
                })
                .collect();
            let edge_tree = BoxTree::new(edge_boxes);
            let mut out = Vec::new();
            edge_tree.overlapping_pairs(|i, j| {
                let e = &self.edges[i];
                let f = &self.edges[j];
                if e.a == f.a || e.a == f.b || e.b == f.a || e.b == f.b {
                    return;
                }
                let hit = geom::segment_intersection(e.a, e.b, f.a, f.b, TOL);
                let geom::SegmentHit::Point { ta, tb } = hit else {
                    return;
                };
                if ta > 0.0 && ta < 1.0 && tb > 0.0 && tb < 1.0 {
                    out.push(FlatIntersection {
                        point: e.a + (e.b - e.a) * ta,
                        context: e.context,
                        id: e.id,
                        other_context: f.context,
                        other_id: f.id,
                    });
                }
            });
            out
        })
    }
}

struct SourceFace {
    id: FaceId,
    outer: Range<usize>,
    inner: Vec<Range<usize>>,
}

struct SourceBody {
    vertices: Vec<(VertexId, DVec3)>,
    edges: Vec<(EdgeId, usize, usize)>,
    faces: Vec<SourceFace>,
    points: Vec<DVec3>,
}

impl SourceBody {
    fn read(ctx: &Context) -> SourceBody {
        let mut vertices = Vec::new();
        let mut index = HashMap::new();
        for (id, vertex) in ctx.vertices() {
            index.insert(id, vertices.len());
            vertices.push((id, vertex.position));
        }

        let mut edges = Vec::new();
        for (id, edge) in ctx.edges() {
            let (Some(&a), Some(&b)) = (index.get(&edge.ends[0]), index.get(&edge.ends[1])) else {
                continue;
            };
            edges.push((id, a, b));
        }

        let mut points = Vec::new();
        let mut faces = Vec::new();
        for (id, face) in ctx.faces() {
            let start = points.len();
            points.extend(ctx.loop_points(&face.outer));
            let outer = start..points.len();
            let mut inner = Vec::with_capacity(face.inner.len());
            for loop_ in &face.inner {
                let start = points.len();
                points.extend(ctx.loop_points(loop_));
                inner.push(start..points.len());
            }
            faces.push(SourceFace { id, outer, inner });
        }

        SourceBody {
            vertices,
            edges,
            faces,
            points,
        }
    }
}

struct Flattener {
    flat: Flat,
    boxes: Vec<(DVec3, DVec3)>,
    sources: HashMap<BodyId, Rc<SourceBody>>,
}

impl Flattener {
    fn new() -> Flattener {
        Flattener {
            flat: Flat::default(),
            boxes: Vec::new(),
            sources: HashMap::new(),
        }
    }

    fn add_context(&mut self, owner: Owner, body: BodyId) -> u64 {
        let context = self.flat.contexts.len() as u64;
        self.flat.contexts.push(FlatContext { owner, body });
        context
    }

    fn source(&mut self, model: &Model, body: BodyId) -> Option<Rc<SourceBody>> {
        if let Some(source) = self.sources.get(&body) {
            return Some(Rc::clone(source));
        }
        let ctx = model.body(body)?.geometry();
        let source = Rc::new(SourceBody::read(ctx));
        self.sources.insert(body, Rc::clone(&source));
        Some(source)
    }

    fn source_of(&mut self, body: BodyId, ctx: &Context) -> Rc<SourceBody> {
        if let Some(source) = self.sources.get(&body) {
            return Rc::clone(source);
        }
        let source = Rc::new(SourceBody::read(ctx));
        self.sources.insert(body, Rc::clone(&source));
        source
    }

    fn add_geometry(&mut self, source: &SourceBody, xform: DMat4, context: u64) {
        let positions: Vec<DVec3> = source
            .vertices
            .iter()
            .map(|(_, p)| xform.transform_point3(*p))
            .collect();
        let points: Vec<DVec3> = source
            .points
            .iter()
            .map(|p| xform.transform_point3(*p))
            .collect();

        for face in &source.faces {
            let outer: Vec<DVec3> = points[face.outer.clone()].to_vec();
            let Some(plane) = geom::fit_plane(&outer) else {
                continue;
            };
            let inner: Vec<Vec<DVec3>> = face
                .inner
                .iter()
                .map(|range| points[range.clone()].to_vec())
                .collect();
            let mut lo = DVec3::splat(f64::INFINITY);
            let mut hi = DVec3::splat(f64::NEG_INFINITY);
            for &p in &outer {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let grow = DVec3::splat(TOL + geom::max_plane_deviation(&outer, &plane));
            self.boxes.push((lo - grow, hi + grow));
            self.flat.faces.push(FlatFace {
                id: face.id,
                context,
                plane,
                outer,
                inner,
            });
        }

        for &(id, a, b) in &source.edges {
            self.flat.edges.push(FlatEdge {
                id,
                a: positions[a],
                b: positions[b],
                context,
            });
        }

        for (i, &(id, _)) in source.vertices.iter().enumerate() {
            self.flat.vertices.push(FlatVertex {
                id,
                pos: positions[i],
                context,
            });
        }
    }

    fn gather_body(
        &mut self,
        model: &Model,
        body: BodyId,
        xform: DMat4,
        owner: Owner,
        context: u64,
        path: &mut Vec<DefinitionId>,
    ) {
        if let Some(source) = self.source(model, body) {
            self.add_geometry(&source, xform, context);
        }
        for (id, instance) in model.visible_instances(body) {
            let definition = instance.definition;
            if path.contains(&definition) {
                continue;
            }
            path.push(definition);
            let child_owner = match owner {
                Owner::Root => Owner::Instance(id),
                Owner::Instance(root) => Owner::Instance(root),
                Owner::Rest => Owner::Rest,
            };
            let child_body = BodyId::Definition(definition);
            let child_context = self.add_context(child_owner, child_body);
            let transform = xform * instance.transform;
            self.gather_body(
                model,
                child_body,
                transform,
                child_owner,
                child_context,
                path,
            );
            path.pop();
        }
    }

    fn gather_rest(
        &mut self,
        model: &Model,
        body: BodyId,
        xform: DMat4,
        context: u64,
        path: &mut Vec<DefinitionId>,
    ) {
        if let Some(source) = self.source(model, body) {
            self.add_geometry(&source, xform, context);
        }
        for (_, instance) in model.visible_instances(body) {
            let definition = instance.definition;
            if path.contains(&definition) {
                continue;
            }
            path.push(definition);
            let child_body = BodyId::Definition(definition);
            let child_context = self.add_context(Owner::Rest, child_body);
            let transform = xform * instance.transform;
            self.gather_rest(model, child_body, transform, child_context, path);
            path.pop();
        }
    }

    fn finish(mut self) -> Flat {
        self.flat.tree = BoxTree::new(self.boxes);
        self.flat
    }
}

fn flatten_context(ctx: &Context) -> Flat {
    let mut flattener = Flattener::new();
    let context = flattener.add_context(Owner::Root, BodyId::Root);
    let source = flattener.source_of(BodyId::Root, ctx);
    flattener.add_geometry(&source, DMat4::IDENTITY, context);
    flattener.finish()
}

fn flatten_in(model: &Model, path: &EditPath, rest: bool) -> Option<Flat> {
    let open_body = path.body(model)?;
    let open_xform = path.transform(model)?;
    let mut flattener = Flattener::new();
    let context = flattener.add_context(Owner::Root, open_body);
    flattener.gather_body(
        model,
        open_body,
        DMat4::IDENTITY,
        Owner::Root,
        context,
        &mut Vec::new(),
    );
    if rest {
        let to_local = open_xform.inverse();
        if !to_local.is_finite() {
            return None;
        }
        let mut body = BodyId::Root;
        let mut world = DMat4::IDENTITY;
        for &step in &path.steps {
            let context = flattener.add_context(Owner::Rest, body);
            if let Some(source) = flattener.source(model, body) {
                flattener.add_geometry(&source, to_local * world, context);
            }
            let b = model.body(body)?;
            for (id, instance) in model.visible_instances(body) {
                if id == step {
                    continue;
                }
                let child_body = BodyId::Definition(instance.definition);
                let child_context = flattener.add_context(Owner::Rest, child_body);
                let transform = to_local * world * instance.transform;
                flattener.gather_rest(model, child_body, transform, child_context, &mut Vec::new());
            }
            let instance = b.instance(step)?;
            world *= instance.transform;
            body = BodyId::Definition(instance.definition);
        }
    }
    Some(flattener.finish())
}

struct CachedFlatIn {
    key: (u64, u64, Vec<InstanceId>, bool),
    flat: Rc<Flat>,
}

thread_local! {
    static FLAT_IN_CACHE: RefCell<Option<CachedFlatIn>> = const { RefCell::new(None) };
}

fn cached_flat_in(model: &Model, path: &EditPath, rest: bool) -> Option<Rc<Flat>> {
    let (id, revision) = model.cache_key();
    let key = (id, revision, path.steps.clone(), rest);
    FLAT_IN_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(cached) = cache.as_ref()
            && cached.key == key
        {
            return Some(Rc::clone(&cached.flat));
        }
        let flat = Rc::new(flatten_in(model, path, rest)?);
        *cache = Some(CachedFlatIn {
            key,
            flat: Rc::clone(&flat),
        });
        Some(flat)
    })
}

fn flat_face_t(face: &FlatFace, origin: DVec3, d: DVec3) -> Option<f64> {
    polygon_ray_t(face.plane, &face.outer, &face.inner, origin, d)
}

/// Where the line through `anchor` along `a`, both ways, passes through `face`.
fn flat_face_meeting(face: &FlatFace, anchor: DVec3, a: DVec3) -> Option<DVec3> {
    if face.plane.signed_distance(anchor).abs() <= TOL {
        return None;
    }
    if let Some(t) = flat_face_t(face, anchor, a) {
        return Some(anchor + a * t);
    }
    flat_face_t(face, anchor, -a).map(|t| anchor - a * t)
}

enum Source<'a> {
    Model(&'a Model),
    Bare(&'a Context),
}

impl<'a> Source<'a> {
    fn context(&self, flat: &Flat, context: u64) -> Option<&'a Context> {
        match *self {
            Source::Model(model) => flat
                .contexts
                .get(context as usize)
                .and_then(|c| model.body(c.body))
                .map(|b| b.geometry()),
            Source::Bare(ctx) => (context == 0).then_some(ctx),
        }
    }
}

fn flat_ray_face(
    flat: &Flat,
    origin: DVec3,
    dir: DVec3,
    own_only: bool,
) -> Option<(&FlatFace, f64)> {
    let d = unit(dir)?;
    let mut best: Option<(usize, f64)> = None;
    flat.tree.along_ray(origin, d, f64::INFINITY, |index| {
        let face = &flat.faces[index];
        if own_only && face.context != 0 {
            return ControlFlow::Continue(best.map_or(f64::INFINITY, |(_, bt)| bt));
        }
        let Some(t) = flat_face_t(face, origin, d) else {
            return ControlFlow::Continue(best.map_or(f64::INFINITY, |(_, bt)| bt));
        };
        let better = match best {
            None => true,
            Some((best_index, best_t)) => {
                let best_face = &flat.faces[best_index];
                t < best_t
                    || (t == best_t
                        && (flat.owner(face.context), face.context, face.id)
                            < (
                                flat.owner(best_face.context),
                                best_face.context,
                                best_face.id,
                            ))
            }
        };
        if better {
            best = Some((index, t));
        }
        ControlFlow::Continue(best.map_or(f64::INFINITY, |(_, bt)| bt))
    });
    best.map(|(index, t)| (&flat.faces[index], t))
}

fn flat_is_hidden(
    flat: &Flat,
    probe: &Probe,
    d: DVec3,
    p: DVec3,
    touching: &BTreeSet<(u64, FaceId)>,
) -> bool {
    let s = if probe.parallel {
        p - d * depth(probe, p, d)
    } else {
        probe.origin
    };
    let diff = p - s;
    let length = diff.length();
    if length <= TOL {
        return false;
    }
    let Some(view) = unit(diff) else {
        return false;
    };
    let limit = length - TOL;
    let mut hidden = false;
    flat.tree.along_ray(s, view, limit, |index| {
        let face = &flat.faces[index];
        if touching.contains(&(face.context, face.id)) {
            return ControlFlow::Continue(limit);
        }
        if flat_face_t(face, s, view).is_some_and(|t| t < limit) {
            hidden = true;
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(limit)
    });
    hidden
}

fn touching_faces(flat: &Flat, source: &Source, hit: &Hit) -> BTreeSet<(u64, FaceId)> {
    match hit.snap {
        Snap::Endpoint(vertex) => {
            let mut faces = BTreeSet::new();
            if let Some(ctx) = source.context(flat, hit.context) {
                for edge in ctx.edges_of_vertex(vertex) {
                    for face in ctx.faces_of_edge(edge) {
                        faces.insert((hit.context, face));
                    }
                }
            }
            faces
        }
        Snap::Midpoint(edge) | Snap::OnEdge(edge) => source
            .context(flat, hit.context)
            .map(|ctx| {
                ctx.faces_of_edge(edge)
                    .into_iter()
                    .map(|face| (hit.context, face))
                    .collect()
            })
            .unwrap_or_default(),
        Snap::Intersection(edge, other) => {
            let mut faces = BTreeSet::new();
            let other_context = hit.other.0;
            for (context, edge) in [(hit.context, edge), (other_context, other)] {
                if let Some(ctx) = source.context(flat, context) {
                    for face in ctx.faces_of_edge(edge) {
                        faces.insert((context, face));
                    }
                }
            }
            faces
        }
        Snap::OnFace(face) => BTreeSet::from([(hit.context, face)]),
        Snap::Center(_) | Snap::OnAxis(_) | Snap::Ground | Snap::Along => BTreeSet::new(),
    }
}

fn hit_order(a: &Hit, b: &Hit) -> Ordering {
    if better(a, b) {
        Ordering::Less
    } else if better(b, a) {
        Ordering::Greater
    } else {
        a.axis.cmp(&b.axis)
    }
}

fn first_visible(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    mut candidates: Vec<Hit>,
) -> Option<Hit> {
    candidates.sort_by(hit_order);
    for hit in candidates {
        let touching = touching_faces(flat, source, &hit);
        if !flat_is_hidden(flat, probe, d, hit.point, &touching) {
            return Some(hit);
        }
    }
    None
}

fn flat_endpoint_best(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    let mut candidates = Vec::new();
    for vertex in &flat.vertices {
        let p = vertex.pos;
        let dep = depth(probe, p, d);
        if dep.is_nan() || dep <= 0.0 {
            continue;
        }
        let Some(screen) = in_range(probe, p) else {
            continue;
        };
        candidates.push(Hit {
            snap: Snap::Endpoint(vertex.id),
            point: p,
            screen,
            depth: dep,
            owner: flat.owner(vertex.context),
            context: vertex.context,
            id: vertex.id.0,
            other: (0, 0),
            axis: None,
        });
    }
    first_visible(flat, source, probe, d, candidates)
}

fn flat_midpoint_best(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    let mut candidates = Vec::new();
    for edge in &flat.edges {
        let p = (edge.a + edge.b) / 2.0;
        let dep = depth(probe, p, d);
        if dep.is_nan() || dep <= 0.0 {
            continue;
        }
        let Some(screen) = in_range(probe, p) else {
            continue;
        };
        candidates.push(Hit {
            snap: Snap::Midpoint(edge.id),
            point: p,
            screen,
            depth: dep,
            owner: flat.owner(edge.context),
            context: edge.context,
            id: edge.id.0,
            other: (0, 0),
            axis: None,
        });
    }
    first_visible(flat, source, probe, d, candidates)
}

fn flat_center_best(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    let mut candidates = Vec::new();
    for (i, &p) in probe.centers.iter().enumerate() {
        let dep = depth(probe, p, d);
        if dep.is_nan() || dep <= 0.0 {
            continue;
        }
        let Some(screen) = in_range(probe, p) else {
            continue;
        };
        candidates.push(Hit {
            snap: Snap::Center(i),
            point: p,
            screen,
            depth: dep,
            owner: Owner::Root,
            context: 0,
            id: i as u64,
            other: (0, 0),
            axis: None,
        });
    }
    first_visible(flat, source, probe, d, candidates)
}

fn flat_intersection_best(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    let mut candidates = Vec::new();
    for crossing in flat.intersections() {
        let p = crossing.point;
        let dep = depth(probe, p, d);
        if dep.is_nan() || dep <= 0.0 {
            continue;
        }
        let Some(screen) = in_range(probe, p) else {
            continue;
        };
        candidates.push(Hit {
            snap: Snap::Intersection(crossing.id, crossing.other_id),
            point: p,
            screen,
            depth: dep,
            owner: flat.owner(crossing.context),
            context: crossing.context,
            id: crossing.id.0,
            other: (crossing.other_context, crossing.other_id.0),
            axis: None,
        });
    }
    first_visible(flat, source, probe, d, candidates)
}

/// Where the axis line through `anchor` crosses the edge `a`-`b`: the point of the axis, if
/// the two come within `TOL` of each other. None for an edge that runs along the axis and for a
/// crossing at the anchor itself.
fn axis_crossing(a: DVec3, b: DVec3, anchor: DVec3, axis: DVec3) -> Option<DVec3> {
    let across = |p: DVec3| {
        let q = p - anchor;
        q - axis * q.dot(axis)
    };
    let ra = across(a);
    let rb = across(b);
    if ra.length() <= TOL && rb.length() <= TOL {
        return None;
    }
    let run = rb - ra;
    let s = (-(ra.dot(run)) / run.dot(run)).clamp(0.0, 1.0);
    if !s.is_finite() || (ra + run * s).length() > TOL {
        return None;
    }
    let along = (a + (b - a) * s - anchor).dot(axis);
    (along.abs() > TOL).then(|| anchor + axis * along)
}

fn flat_crossing_best(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    let anchor = probe.anchor?;
    let mut candidates = Vec::new();
    for edge in &flat.edges {
        for (i, &axis) in probe.axes.iter().enumerate() {
            if d.cross(axis).length() < 1e-9 {
                continue;
            }
            let Some(p) = axis_crossing(edge.a, edge.b, anchor, axis) else {
                continue;
            };
            let dep = depth(probe, p, d);
            if dep.is_nan() || dep <= 0.0 {
                continue;
            }
            let Some(screen) = in_range(probe, p) else {
                continue;
            };
            candidates.push(Hit {
                snap: Snap::OnEdge(edge.id),
                point: p,
                screen,
                depth: dep,
                owner: flat.owner(edge.context),
                context: edge.context,
                id: edge.id.0,
                other: (0, 0),
                axis: Some(i),
            });
        }
    }
    first_visible(flat, source, probe, d, candidates)
}

fn flat_on_edge_candidates(flat: &Flat, probe: &Probe, d: DVec3) -> Vec<Hit> {
    let mut candidates = Vec::new();
    for edge in &flat.edges {
        let Some(p) = segment_point_nearest_ray(edge.a, edge.b, probe.origin, d) else {
            continue;
        };
        let dep = depth(probe, p, d);
        if dep.is_nan() || dep <= 0.0 {
            continue;
        }
        let Some(screen) = in_range(probe, p) else {
            continue;
        };
        candidates.push(Hit {
            snap: Snap::OnEdge(edge.id),
            point: p,
            screen,
            depth: dep,
            owner: flat.owner(edge.context),
            context: edge.context,
            id: edge.id.0,
            other: (0, 0),
            axis: None,
        });
    }
    candidates
}

fn flat_on_edge_best(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    let candidates = flat_on_edge_candidates(flat, probe, d);
    first_visible(flat, source, probe, d, candidates)
}

fn flat_on_axis_best(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    let anchor = probe.anchor?;
    let mut candidates = Vec::new();
    for (i, &axis) in probe.axes.iter().enumerate() {
        if d.cross(axis).length() < 1e-9 {
            continue;
        }
        let Some(s) = line_param(anchor, axis, probe.origin, d) else {
            continue;
        };
        let p = anchor + axis * s;
        let dep = depth(probe, p, d);
        if dep.is_nan() || dep <= 0.0 {
            continue;
        }
        let Some(screen) = in_range(probe, p) else {
            continue;
        };
        candidates.push(Hit {
            snap: Snap::OnAxis(i),
            point: p,
            screen,
            depth: dep,
            owner: Owner::Root,
            context: 0,
            id: i as u64,
            other: (0, 0),
            axis: None,
        });
    }
    first_visible(flat, source, probe, d, candidates)
}

fn flat_point_categories(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Hit> {
    flat_endpoint_best(flat, source, probe, d)
        .or_else(|| flat_midpoint_best(flat, source, probe, d))
        .or_else(|| flat_center_best(flat, source, probe, d))
        .or_else(|| flat_intersection_best(flat, source, probe, d))
}

/// The best crossing of the line through `anchor` along `a` with an edge near the cursor.
fn flat_line_edge_best(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    anchor: DVec3,
    a: DVec3,
) -> Option<Hit> {
    let mut candidates = Vec::new();
    for edge in &flat.edges {
        let Some(p) = axis_crossing(edge.a, edge.b, anchor, a) else {
            continue;
        };
        let dep = depth(probe, p, d);
        if dep.is_nan() || dep <= 0.0 {
            continue;
        }
        let Some(screen) = in_range(probe, p) else {
            continue;
        };
        candidates.push(Hit {
            snap: Snap::OnEdge(edge.id),
            point: p,
            screen,
            depth: dep,
            owner: flat.owner(edge.context),
            context: edge.context,
            id: edge.id.0,
            other: (0, 0),
            axis: None,
        });
    }
    first_visible(flat, source, probe, d, candidates)
}

/// The best meeting of the lock line near the cursor: a crossing with an edge, or, when no
/// edge answers, a point where the line passes through a face.
fn flat_lock_meeting_best(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    anchor: DVec3,
    a: DVec3,
    others: &[DVec3],
) -> Option<Hit> {
    let mut near = flat_line_edge_best(flat, source, probe, d, anchor, a);
    for &p in others {
        let Some(hit) = flat_along_point_best(flat, source, probe, d, Snap::Along, p) else {
            continue;
        };
        if near.as_ref().is_none_or(|n| hit.screen < n.screen - 0.01) {
            near = Some(hit);
        }
    }
    if near.is_some() {
        return near;
    }

    let mut faces = Vec::new();
    let mut visit = |index: usize| {
        let face = &flat.faces[index];
        if let Some(p) = flat_face_meeting(face, anchor, a) {
            let dep = depth(probe, p, d);
            if !dep.is_nan()
                && dep > 0.0
                && let Some(screen) = in_range(probe, p)
            {
                faces.push(Hit {
                    snap: Snap::OnFace(face.id),
                    point: p,
                    screen,
                    depth: dep,
                    owner: flat.owner(face.context),
                    context: face.context,
                    id: face.id.0,
                    other: (0, 0),
                    axis: None,
                });
            }
        }
    };
    flat.tree.along_ray(anchor, a, f64::INFINITY, |index| {
        visit(index);
        ControlFlow::Continue(f64::INFINITY)
    });
    flat.tree.along_ray(anchor, -a, f64::INFINITY, |index| {
        visit(index);
        ControlFlow::Continue(f64::INFINITY)
    });
    first_visible(flat, source, probe, d, faces)
}

/// The crossing of the lock line with the edge the cursor points at, however far away it is.
fn flat_lock_edge_best(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    anchor: DVec3,
    a: DVec3,
) -> Option<(Snap, DVec3)> {
    let mut crossings = Vec::new();
    for edge in &flat.edges {
        if let Some(point) = axis_crossing(edge.a, edge.b, anchor, a) {
            crossings.push((edge.context, edge.id.0, point));
        }
    }
    let find = |context: u64, id: u64| {
        crossings
            .iter()
            .find(|(c, i, _)| *c == context && *i == id)
            .map(|(_, _, p)| *p)
    };
    let candidates: Vec<Hit> = flat_on_edge_candidates(flat, probe, d)
        .into_iter()
        .filter(|hit| find(hit.context, hit.id).is_some())
        .collect();
    let hit = first_visible(flat, source, probe, d, candidates)?;
    Some((hit.snap, find(hit.context, hit.id)?))
}

fn flat_lock_along_visible(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    along: DVec3,
) -> bool {
    let dep = depth(probe, along, d);
    if dep.is_nan() || dep <= 0.0 {
        return false;
    }
    let Some(screen) = in_range(probe, along) else {
        return false;
    };
    let hit = Hit {
        snap: Snap::Along,
        point: along,
        screen,
        depth: dep,
        owner: Owner::Root,
        context: 0,
        id: 0,
        other: (0, 0),
        axis: None,
    };
    first_visible(flat, source, probe, d, vec![hit]).is_some()
}

/// What a locked direction meets: the snap and point of a line through `anchor` along `a`.
fn flat_lock_meeting(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    anchor: DVec3,
    a: DVec3,
    others: &[DVec3],
) -> (Snap, DVec3) {
    let to_viewer = d.cross(a).length() < 1e-9;
    let along = match line_param(anchor, a, probe.origin, d) {
        Some(s) if !to_viewer => anchor + a * s,
        _ => anchor,
    };
    if !to_viewer
        && let Some(hit) = flat_lock_meeting_best(flat, source, probe, d, anchor, a, others)
    {
        return (hit.snap, hit.point);
    }
    if let Some((snap, point)) = flat_lock_edge_best(flat, source, probe, d, anchor, a) {
        return (snap, point);
    }
    if !to_viewer && flat_lock_along_visible(flat, source, probe, d, along) {
        return (Snap::Along, along);
    }
    if let Some((face, _)) = flat_ray_face(flat, probe.origin, d, false)
        && let Some(point) = flat_face_meeting(face, anchor, a)
    {
        return (Snap::OnFace(face.id), point);
    }
    (Snap::Along, along)
}

struct RefFrame {
    edge: Option<[DVec3; 2]>,
    world: DMat3,
    point: Option<DVec3>,
    point_lock: Option<usize>,
}

struct ActiveReference {
    edge: [DVec3; 2],
    world: DMat3,
    run: DVec3,
    anchor: DVec3,
}

fn flat_along_point_best(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    snap: Snap,
    point: DVec3,
) -> Option<Hit> {
    let dep = depth(probe, point, d);
    if dep.is_nan() || dep <= 0.0 {
        return None;
    }
    let screen = in_range(probe, point)?;
    let hit = Hit {
        snap,
        point,
        screen,
        depth: dep,
        owner: Owner::Root,
        context: 0,
        id: 0,
        other: (0, 0),
        axis: None,
    };
    first_visible(flat, source, probe, d, vec![hit])
}

fn flat_on_line_best(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    anchor: DVec3,
    line: DVec3,
) -> Option<Hit> {
    let s = line_param(anchor, line, probe.origin, d)?;
    let point = anchor + line * s;
    let dep = depth(probe, point, d);
    if dep.is_nan() || dep <= 0.0 {
        return None;
    }
    let screen = in_range(probe, point)?;
    let hit = Hit {
        snap: Snap::Along,
        point,
        screen,
        depth: dep,
        owner: Owner::Root,
        context: 0,
        id: 0,
        other: (0, 0),
        axis: None,
    };
    first_visible(flat, source, probe, d, vec![hit])
}

fn reference_perpendiculars(
    edge: [DVec3; 2],
    anchor: DVec3,
    up_body: DVec3,
    normal: Option<DVec3>,
    world: DMat3,
) -> Vec<DVec3> {
    let (Some(r), Some(up)) = (unit(world * (edge[1] - edge[0])), unit(world * up_body)) else {
        return Vec::new();
    };
    let in_world = match normal {
        Some(n) if !same_line(n, r) => vec![n.cross(r)],
        _ if !same_line(up, r) => {
            let level = up.cross(r);
            vec![level, r.cross(level)]
        }
        _ => {
            let w = world * (edge[0] - anchor);
            let foot = w - r * w.dot(r);
            Vec::from_iter((foot.length() > TOL).then_some(foot))
        }
    };
    let back = world.inverse();
    in_world.into_iter().map(|p| back * p).collect()
}

fn reference_lines(
    flat: &Flat,
    probe: &Probe,
    d: DVec3,
    edge: [DVec3; 2],
    world: DMat3,
    anchor: DVec3,
) -> Vec<(Relation, DVec3)> {
    let normal = flat_ray_face(flat, probe.origin, d, false)
        .map(|(face, _)| face.plane)
        .filter(|plane| plane.signed_distance(anchor).abs() <= TOL)
        .and_then(|plane| unit(world.inverse().transpose() * plane.normal));
    let across = reference_perpendiculars(edge, anchor, probe.axes[2], normal, world);
    std::iter::once((Relation::Parallel, edge[1] - edge[0]))
        .chain(across.into_iter().map(|p| (Relation::Perpendicular, p)))
        .filter_map(|(relation, p)| Some((relation, unit(p)?)))
        .filter(|(_, p)| !probe.axes.iter().any(|&axis| same_line(*p, axis)))
        .collect()
}

fn along_axis_or_nowhere(result: &Inference, anchor: DVec3) -> bool {
    result.axis.is_some() || (result.point - anchor).length() <= TOL
}

fn on_line(p: DVec3, o: DVec3, u: DVec3) -> bool {
    (p - o).cross(u).length() <= TOL && (p - o).length() > TOL
}

fn line_meeting(o: DVec3, u: DVec3, o2: DVec3, u2: DVec3) -> Option<DVec3> {
    let p = o + u * line_param(o, u, o2, u2)?;
    ((p - o).length() > TOL && on_line(p, o2, u2)).then_some(p)
}

fn lines_through_point(probe: &Probe, q: DVec3) -> Vec<(usize, DVec3)> {
    probe
        .axes
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, a)| {
            let off = probe.anchor.map(|anchor| (q - anchor).cross(a).length());
            !off.is_some_and(|off| off <= TOL)
        })
        .collect()
}

fn line_relation(probe: &Probe, lines: &[(Relation, DVec3)], plain: Inference) -> Inference {
    let away = plain.point - probe.anchor.unwrap_or(plain.point);
    if plain.axis.is_some() || away.length() <= TOL {
        return plain;
    }
    let u = unit(away);
    let line = lines
        .iter()
        .find(|(_, a)| u.is_some_and(|u| same_line(u, *a)));
    Inference {
        relation: line.map(|l| l.0),
        ..plain
    }
}

fn finish_plain(mut result: Inference, anchor: DVec3, lines: &[(Relation, DVec3)]) -> Inference {
    if !along_axis_or_nowhere(&result, anchor)
        && let Some(u) = unit(result.point - anchor)
        && let Some((relation, _)) = lines.iter().find(|(_, a)| same_line(u, *a))
    {
        result.relation = Some(*relation);
    }
    result
}

fn apply_lock_relation(
    probe: &Probe,
    active: Option<&ActiveReference>,
    result: Inference,
) -> Option<Inference> {
    let Some(active) = active else {
        return Some(result);
    };
    let a = probe.lock.and_then(unit)?;
    let c = unit(active.world * a)?.dot(active.run);
    let relation = if along_axis_or_nowhere(&result, active.anchor) {
        None
    } else if c.abs() >= 1.0 - 1e-9 {
        Some(Relation::Parallel)
    } else if c * c <= 2e-9 {
        Some(Relation::Perpendicular)
    } else {
        None
    };
    Some(Inference { relation, ..result })
}

fn flat_anchored_crossing(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    lines: &[(Relation, DVec3)],
) -> Option<(Inference, f64)> {
    let anchor = probe.anchor?;
    let axis_hit = flat_crossing_best(flat, source, probe, d);
    let mut best = axis_hit.map(|hit| {
        let mut result = inference(probe, hit.snap, hit.point);
        if let Some(axis) = hit.axis {
            result.axis = Some(axis);
        }
        (result, hit.screen)
    });
    for &(relation, a) in lines {
        if d.cross(a).length() < 1e-9 {
            continue;
        }
        let Some(hit) = flat_line_edge_best(flat, source, probe, d, anchor, a) else {
            continue;
        };
        if best.as_ref().is_none_or(|(_, s)| hit.screen < s - 0.01) {
            best = Some((
                Inference {
                    point: hit.point,
                    snap: hit.snap,
                    axis: None,
                    relation: Some(relation),
                    from_point: None,
                },
                hit.screen,
            ));
        }
    }
    best
}

fn flat_anchored_line(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    lines: &[(Relation, DVec3)],
) -> Option<(Inference, f64)> {
    let anchor = probe.anchor?;
    let axis_hit = flat_on_axis_best(flat, source, probe, d);
    let mut best = axis_hit.map(|hit| (inference(probe, hit.snap, hit.point), hit.screen));
    for &(relation, a) in lines {
        if d.cross(a).length() < 1e-9 {
            continue;
        }
        let Some(hit) = flat_on_line_best(flat, source, probe, d, anchor, a) else {
            continue;
        };
        if best.as_ref().is_none_or(|(_, s)| hit.screen < s - 0.01) {
            best = Some((
                Inference {
                    point: hit.point,
                    snap: Snap::Along,
                    axis: None,
                    relation: Some(relation),
                    from_point: None,
                },
                hit.screen,
            ));
        }
    }
    best
}

fn infer_flat_point(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    active: Option<&ActiveReference>,
    q: DVec3,
    point_lock: Option<usize>,
) -> Option<Inference> {
    let from = lines_through_point(probe, q);
    let named = |result: Inference| {
        let line = from.iter().find(|(_, a)| on_line(result.point, q, *a));
        Inference {
            from_point: line.map(|l| l.0),
            ..result
        }
    };
    let point = flat_point_categories(flat, source, probe, d);

    if let (Some(anchor), Some(a)) = (probe.anchor, probe.lock.and_then(unit)) {
        let result = if let Some(hit) = point {
            let point = anchor + a * ((hit.point - anchor).dot(a));
            inference(probe, hit.snap, point)
        } else {
            let others: Vec<DVec3> = from
                .iter()
                .filter_map(|&(_, b)| line_meeting(anchor, a, q, b))
                .collect();
            let (snap, point) = flat_lock_meeting(flat, source, probe, d, anchor, a, &others);
            inference(probe, snap, point)
        };
        return apply_lock_relation(probe, active, result).map(named);
    }

    let lines = match active {
        Some(active) => reference_lines(flat, probe, d, active.edge, active.world, active.anchor),
        None => Vec::new(),
    };
    let through_anchor: Vec<(Snap, Option<Relation>, DVec3)> = if probe.anchor.is_some() {
        let axes = probe
            .axes
            .iter()
            .enumerate()
            .map(|(j, &u)| (Snap::OnAxis(j), None, u));
        let edge_lines = lines.iter().map(|&(r, u)| (Snap::Along, Some(r), u));
        axes.chain(edge_lines).collect()
    } else {
        Vec::new()
    };
    let anchor = probe.anchor.unwrap_or(DVec3::ZERO);

    let held = point_lock.and_then(|i| unit(*probe.axes.get(i)?));
    if let Some(a) = held {
        let (snap, point) = match point {
            Some(hit) => (hit.snap, q + a * (hit.point - q).dot(a)),
            None => {
                let others: Vec<DVec3> = through_anchor
                    .iter()
                    .filter_map(|l| line_meeting(q, a, anchor, l.2))
                    .collect();
                flat_lock_meeting(flat, source, probe, d, q, a, &others)
            }
        };
        let result = line_relation(probe, &lines, inference(probe, snap, point));
        return Some(named(result));
    }

    if let Some(hit) = point {
        let result = line_relation(probe, &lines, inference(probe, hit.snap, hit.point));
        return Some(named(result));
    }

    let mut near = flat_anchored_crossing(flat, source, probe, d, &lines);
    let clearly = |near: &Option<(Inference, f64)>, hit: &Hit| {
        near.as_ref().is_none_or(|(_, s)| hit.screen < s - 0.01)
    };
    for &(snap, relation, u) in &through_anchor {
        if d.cross(u).length() < 1e-9 {
            continue;
        }
        for &(_, a) in &from {
            let Some(p) = line_meeting(anchor, u, q, a) else {
                continue;
            };
            let Some(hit) = flat_along_point_best(flat, source, probe, d, snap, p) else {
                continue;
            };
            if clearly(&near, &hit) {
                let axis = match snap {
                    Snap::OnAxis(j) => Some(j),
                    _ => None,
                };
                near = Some((
                    Inference {
                        point: p,
                        snap,
                        axis,
                        relation,
                        from_point: None,
                    },
                    hit.screen,
                ));
            }
        }
    }
    let seen = |a: DVec3| d.cross(a).length() >= 1e-9;
    for &(_, a) in from.iter().filter(|l| seen(l.1)) {
        let Some(hit) = flat_line_edge_best(flat, source, probe, d, q, a) else {
            continue;
        };
        if clearly(&near, &hit) {
            let crossing = inference(probe, hit.snap, hit.point);
            near = Some((line_relation(probe, &lines, crossing), hit.screen));
        }
    }
    let mut edge_hit = None;
    if near.is_none() {
        match flat_on_edge_best(flat, source, probe, d) {
            Some(hit) => edge_hit = Some(hit),
            None => {
                near = flat_anchored_line(flat, source, probe, d, &lines);
                for &(_, a) in from.iter().filter(|l| seen(l.1)) {
                    let Some(s) = line_param(q, a, probe.origin, d) else {
                        continue;
                    };
                    let p = q + a * s;
                    if !on_line(p, q, a) {
                        continue;
                    }
                    let Some(hit) = flat_along_point_best(flat, source, probe, d, Snap::Along, p)
                    else {
                        continue;
                    };
                    if clearly(&near, &hit) {
                        let on_line = inference(probe, Snap::Along, p);
                        near = Some((line_relation(probe, &lines, on_line), hit.screen));
                    }
                }
            }
        }
    }
    if let Some((result, _)) = near {
        return Some(named(result));
    }
    if let Some(hit) = edge_hit {
        let result = line_relation(probe, &lines, inference(probe, hit.snap, hit.point));
        return Some(named(result));
    }
    if let Some((face, t)) = flat_ray_face(flat, probe.origin, d, false) {
        let point = probe.origin + d * t;
        let result = inference(probe, Snap::OnFace(face.id), point);
        return Some(named(line_relation(probe, &lines, result)));
    }
    if let Some(point) = ground_point(probe, d) {
        let result = inference(probe, Snap::Ground, point);
        return Some(named(line_relation(probe, &lines, result)));
    }
    None
}

fn infer_flat_reference(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    active: &ActiveReference,
) -> Option<Inference> {
    let anchor = active.anchor;
    let lines = reference_lines(flat, probe, d, active.edge, active.world, anchor);

    if let Some(hit) = flat_point_categories(flat, source, probe, d) {
        let result = inference(probe, hit.snap, hit.point);
        return Some(finish_plain(result, anchor, &lines));
    }

    let axis_crossing_hit = flat_crossing_best(flat, source, probe, d);
    let mut screen = axis_crossing_hit.map(|hit| hit.screen);
    let mut best_line = None;
    for &(relation, a) in &lines {
        if d.cross(a).length() < 1e-9 {
            continue;
        }
        let Some(hit) = flat_line_edge_best(flat, source, probe, d, anchor, a) else {
            continue;
        };
        if screen.is_none_or(|s| hit.screen < s - 0.01) {
            screen = Some(hit.screen);
            best_line = Some(Inference {
                point: hit.point,
                snap: hit.snap,
                axis: None,
                relation: Some(relation),
                from_point: None,
            });
        }
    }
    if best_line.is_some() {
        return best_line;
    }
    if let Some(hit) = axis_crossing_hit {
        let mut result = inference(probe, hit.snap, hit.point);
        if let Some(axis) = hit.axis {
            result.axis = Some(axis);
        }
        return Some(result);
    }

    if let Some(hit) = flat_on_edge_best(flat, source, probe, d) {
        let result = inference(probe, hit.snap, hit.point);
        return Some(finish_plain(result, anchor, &lines));
    }

    let axis_hit = flat_on_axis_best(flat, source, probe, d);
    let mut screen = axis_hit.map(|hit| hit.screen);
    let mut best_line = None;
    for &(relation, a) in &lines {
        if d.cross(a).length() < 1e-9 {
            continue;
        }
        let Some(hit) = flat_on_line_best(flat, source, probe, d, anchor, a) else {
            continue;
        };
        if screen.is_none_or(|s| hit.screen < s - 0.01) {
            screen = Some(hit.screen);
            best_line = Some(Inference {
                point: hit.point,
                snap: Snap::Along,
                axis: None,
                relation: Some(relation),
                from_point: None,
            });
        }
    }
    if best_line.is_some() {
        return best_line;
    }
    if let Some(hit) = axis_hit {
        return Some(inference(probe, hit.snap, hit.point));
    }

    if let Some((face, t)) = flat_ray_face(flat, probe.origin, d, false) {
        let point = probe.origin + d * t;
        let result = inference(probe, Snap::OnFace(face.id), point);
        return Some(finish_plain(result, anchor, &lines));
    }

    if let Some(point) = ground_point(probe, d) {
        let result = inference(probe, Snap::Ground, point);
        return Some(finish_plain(result, anchor, &lines));
    }

    None
}

fn infer_flat(
    flat: &Flat,
    source: &Source,
    probe: &Probe,
    d: DVec3,
    reference: Option<&RefFrame>,
) -> Option<Inference> {
    let active = reference.and_then(|frame| {
        let edge = frame.edge?;
        let anchor = probe.anchor?;
        let run = unit(frame.world * (edge[1] - edge[0]))?;
        Some(ActiveReference {
            edge,
            world: frame.world,
            run,
            anchor,
        })
    });

    if let Some(frame) = reference
        && let Some(q) = frame.point
    {
        return infer_flat_point(flat, source, probe, d, active.as_ref(), q, frame.point_lock);
    }

    if let (Some(anchor), Some(a)) = (probe.anchor, probe.lock.and_then(unit)) {
        let result = if let Some(hit) = flat_point_categories(flat, source, probe, d) {
            let point = anchor + a * ((hit.point - anchor).dot(a));
            inference(probe, hit.snap, point)
        } else {
            let (snap, point) = flat_lock_meeting(flat, source, probe, d, anchor, a, &[]);
            inference(probe, snap, point)
        };
        return apply_lock_relation(probe, active.as_ref(), result);
    }

    if let Some(active) = &active {
        return infer_flat_reference(flat, source, probe, d, active);
    }

    if let Some(hit) = flat_point_categories(flat, source, probe, d)
        .or_else(|| flat_crossing_best(flat, source, probe, d))
        .or_else(|| flat_on_edge_best(flat, source, probe, d))
        .or_else(|| flat_on_axis_best(flat, source, probe, d))
    {
        let mut result = inference(probe, hit.snap, hit.point);
        if let Some(axis) = hit.axis {
            result.axis = Some(axis);
        }
        return Some(result);
    }

    if let Some((face, t)) = flat_ray_face(flat, probe.origin, d, false) {
        let point = probe.origin + d * t;
        return Some(inference(probe, Snap::OnFace(face.id), point));
    }

    if let Some(point) = ground_point(probe, d) {
        return Some(inference(probe, Snap::Ground, point));
    }

    None
}

fn pick_flat(flat: &Flat, source: &Source, probe: &Probe, d: DVec3) -> Option<Entity> {
    if let Some(Hit {
        snap: Snap::OnEdge(edge),
        owner,
        ..
    }) = flat_on_edge_best(flat, source, probe, d)
    {
        return match owner {
            Owner::Root => Some(Entity::Edge(edge)),
            Owner::Instance(id) => Some(Entity::Instance(id)),
            Owner::Rest => None,
        };
    }
    flat_ray_face(flat, probe.origin, d, false).and_then(|(face, _)| {
        match flat.owner(face.context) {
            Owner::Root => Some(Entity::Face(face.id)),
            Owner::Instance(id) => Some(Entity::Instance(id)),
            Owner::Rest => None,
        }
    })
}

fn infer_at(
    model: &Model,
    path: &EditPath,
    rest: bool,
    probe: &Probe,
    reference: Option<&Reference>,
) -> Option<Inference> {
    let (_, transform) = open_transform(model, path)?;
    let d = valid_probe(probe)?;
    let flat = cached_flat_in(model, path, rest)?;
    let frame = reference.and_then(|reference| {
        let point = reference.point.filter(|q| q.is_finite());
        if reference.edge.is_none() && point.is_none() {
            return None;
        }
        Some(RefFrame {
            edge: reference.edge,
            world: DMat3::from_mat4(transform),
            point,
            point_lock: reference.point_lock,
        })
    });
    infer_flat(&flat, &Source::Model(model), probe, d, frame.as_ref())
}

fn pick_at(model: &Model, path: &EditPath, rest: bool, probe: &Probe) -> Option<Entity> {
    open_transform(model, path)?;
    let d = valid_probe(probe)?;
    let flat = cached_flat_in(model, path, rest)?;
    pick_flat(&flat, &Source::Model(model), probe, d)
}

/// Like [`pick`], for the root body of `model` including the geometry inside instances (at any
/// depth, with their transforms). A hit inside an instance is reported as the root-level
/// instance that holds it, `Entity::Instance`.
///
/// Behaviour: `docs/specs/m2-pick-imported.md`.
pub fn pick_model(model: &Model, probe: &Probe) -> Option<Entity> {
    pick_at(model, &EditPath::root(), false, probe)
}

/// Like [`infer`], for the root body of `model` including the geometry inside instances:
/// endpoints, midpoints, points on edges and on faces there snap like root geometry. Ids in
/// `Snap` for geometry inside an instance are the ids in the definition's own context; callers
/// use the kind and the point only.
///
/// Behaviour: `docs/specs/m2-pick-imported.md`.
pub fn infer_model(model: &Model, probe: &Probe) -> Option<Inference> {
    infer_at(model, &EditPath::root(), false, probe, None)
}

/// [`ray_face`] on the body open at `path`, from the cached copy [`infer_in`] uses: the same face
/// and the same distance to the last bit. Only the open body's own faces count; geometry inside
/// its instances and the rest of the model neither answer nor get in the way. The ray is in the
/// open body's coordinates. `rest` doesn't change the answer: pass what `infer_in` gets, so both
/// share one copy. `None` when nothing is hit or the path doesn't resolve.
///
/// Behaviour: `docs/specs/m17-hover-face.md`.
pub fn ray_face_in(
    model: &Model,
    path: &EditPath,
    rest: bool,
    origin: DVec3,
    dir: DVec3,
) -> Option<(FaceId, f64)> {
    if let Some(flat) = cached_flat_in(model, path, rest) {
        return flat_ray_face(&flat, origin, dir, true).map(|(face, t)| (face.id, t));
    }
    let body = path.body(model)?;
    let ctx = model.body(body)?.geometry();
    ray_face(ctx, origin, dir)
}

/// Like [`pick_model`], for the body open at `path` (`docs/specs/m4-edit-path.md`). The probe
/// is in the open body's coordinates. The open body's edges and faces are reported as
/// themselves and geometry inside its instances as the instance of the open body that holds
/// it. With `rest`, the rest of the model takes part too, and a hit on it gives `None` (a
/// click outside the open instance). `None` when the path doesn't resolve or its transform
/// can't be inverted.
pub fn pick_in(model: &Model, path: &EditPath, rest: bool, probe: &Probe) -> Option<Entity> {
    pick_at(model, path, rest, probe)
}

struct MaterialHit {
    t: f64,
    context: u64,
    face: FaceId,
    material: Option<MaterialId>,
}

struct MaterialWalk<'a> {
    model: &'a Model,
    origin: DVec3,
    dir: DVec3,
    best: Option<MaterialHit>,
    next_context: u64,
}

impl MaterialWalk<'_> {
    fn consider(&mut self, t: f64, context: u64, face: FaceId, material: Option<MaterialId>) {
        let better = match &self.best {
            None => true,
            Some(best) => {
                t < best.t || (t == best.t && (context, face) < (best.context, best.face))
            }
        };
        if better {
            self.best = Some(MaterialHit {
                t,
                context,
                face,
                material,
            });
        }
    }

    fn faces(&mut self, body: BodyId, xform: DMat4, inherited: Option<MaterialId>, context: u64) {
        let model = self.model;
        let Some(b) = model.body(body) else {
            return;
        };
        let inv = xform.inverse();
        if !inv.is_finite() {
            return;
        }
        let origin = inv.transform_point3(self.origin);
        let dir = inv.transform_vector3(self.dir);
        let ctx = b.geometry();
        for (id, _) in ctx.faces() {
            let Some(t) = face_t(ctx, id, origin, dir) else {
                continue;
            };
            let Some(plane) = ctx.face_plane(id) else {
                continue;
            };
            let materials = b.face_materials(id);
            let material = if dir.dot(plane.normal) < 0.0 {
                materials.front
            } else {
                materials.back
            }
            .or(inherited);
            self.consider(t, context, id, material);
        }
    }

    fn body(
        &mut self,
        body: BodyId,
        xform: DMat4,
        inherited: Option<MaterialId>,
        context: u64,
        def_path: &mut Vec<DefinitionId>,
    ) {
        self.faces(body, xform, inherited, context);
        let model = self.model;
        for (_id, instance) in model.visible_instances(body) {
            if def_path.contains(&instance.definition) {
                continue;
            }
            def_path.push(instance.definition);
            let child_context = self.next_context;
            self.next_context += 1;
            self.body(
                BodyId::Definition(instance.definition),
                xform * instance.transform,
                model.effective_material(instance, inherited),
                child_context,
                def_path,
            );
            def_path.pop();
        }
    }

    fn rest(
        &mut self,
        body: BodyId,
        xform: DMat4,
        inherited: Option<MaterialId>,
        context: u64,
        step: usize,
        steps: &[InstanceId],
    ) {
        self.faces(body, xform, inherited, context);
        let model = self.model;
        let Some(b) = model.body(body) else {
            return;
        };
        let Some(&open) = steps.get(step) else {
            return;
        };
        for (id, instance) in model.visible_instances(body) {
            if id == open {
                continue;
            }
            let child_context = self.next_context;
            self.next_context += 1;
            self.body(
                BodyId::Definition(instance.definition),
                xform * instance.transform,
                model.effective_material(instance, inherited),
                child_context,
                &mut Vec::new(),
            );
        }
        let Some(instance) = b.instance(open) else {
            return;
        };
        let child_context = self.next_context;
        self.next_context += 1;
        self.rest(
            BodyId::Definition(instance.definition),
            xform * instance.transform,
            model.effective_material(instance, inherited),
            child_context,
            step + 1,
            steps,
        );
    }
}

/// The material drawn where the ray of `probe` first meets a face, with the body open at
/// `path` and, with `rest`, the rest of the model (`docs/specs/m6-eyedropper-deep.md`). The
/// probe is in the open body's coordinates. Faces at any depth inside instances count. The
/// result is the material on the side of that face the ray sees, or, when that side is
/// unpainted, the material of the innermost painted instance that holds the face (the
/// open path's instances included); `Some(None)` is the default material. `None` when the
/// ray meets no face or the path doesn't resolve. Edges are ignored.
pub fn material_in(
    model: &Model,
    path: &EditPath,
    rest: bool,
    probe: &Probe,
) -> Option<Option<MaterialId>> {
    let (open_body, open_xform) = open_transform(model, path)?;
    let dir = valid_probe(probe)?;
    let mut inherited = None;
    let mut body = BodyId::Root;
    for &step in &path.steps {
        let instance = model.body(body)?.instance(step)?;
        inherited = model.effective_material(instance, inherited);
        body = BodyId::Definition(instance.definition);
    }
    let mut walk = MaterialWalk {
        model,
        origin: probe.origin,
        dir,
        best: None,
        next_context: 1,
    };
    walk.body(open_body, DMat4::IDENTITY, inherited, 0, &mut Vec::new());
    if rest && !path.is_root() {
        let to_open = open_xform.inverse();
        if !to_open.is_finite() {
            return None;
        }
        let rest_context = walk.next_context;
        walk.next_context += 1;
        walk.rest(BodyId::Root, to_open, None, rest_context, 0, &path.steps);
    }
    walk.best.map(|hit| hit.material)
}

/// Like [`infer_model`], for the body open at `path` (`docs/specs/m4-edit-path.md`). The probe
/// and the result are in the open body's coordinates. Snaps to the open body's geometry and
/// the geometry inside its instances and, with `rest`, to every other geometry of the model
/// placed where it shows. `None` when the path doesn't resolve or its transform can't be
/// inverted.
pub fn infer_in(model: &Model, path: &EditPath, rest: bool, probe: &Probe) -> Option<Inference> {
    infer_at(model, path, rest, probe, None)
}

/// Like [`infer_in`], with more lines to snap to: through the anchor, parallel and perpendicular
/// to `reference.edge`, and through `reference.point`, along the axes.
///
/// Behaviour: `docs/specs/m22-snap-parallel-kernel.md` and
/// `docs/specs/m22-snap-from-point-kernel.md`.
pub fn infer_with_reference(
    model: &Model,
    path: &EditPath,
    rest: bool,
    probe: &Probe,
    reference: &Reference,
) -> Option<Inference> {
    infer_at(model, path, rest, probe, Some(reference))
}

/// The ends of the visible edge under the cursor, in the open body's coordinates: an edge of the
/// open body, of a component at any depth in it or, with `rest`, of the rest of the model. For
/// [`Reference::edge`].
///
/// Behaviour: `docs/specs/m22-snap-parallel-kernel.md`.
pub fn edge_under(model: &Model, path: &EditPath, rest: bool, probe: &Probe) -> Option<[DVec3; 2]> {
    open_transform(model, path)?;
    let d = valid_probe(probe)?;
    let flat = cached_flat_in(model, path, rest)?;
    let hit = flat_on_edge_best(&flat, &Source::Model(model), probe, d)?;
    let edge = flat
        .edges
        .iter()
        .find(|edge| edge.context == hit.context && edge.id.0 == hit.id)?;
    Some([edge.a, edge.b])
}

/// The open body and its world transform, unless the path doesn't resolve or the transform
/// can't be used to map between the open body and world coordinates.
fn open_transform(model: &Model, path: &EditPath) -> Option<(BodyId, DMat4)> {
    let body = path.body(model)?;
    let transform = path.transform(model)?;
    if !transform.to_cols_array().iter().all(|v| v.is_finite())
        || transform.determinant().abs() < 1e-12
    {
        return None;
    }
    Some((body, transform))
}
