// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Inference answers exactly what the plain search in `infer_reference` answers
//! (`docs/specs/m17-infer-speed.md`): same snap, same ids, same point to the last bit. And
//! `ray_face_in` what `ray_face` answers on the open body (`docs/specs/m17-hover-face.md`). Half
//! the questions are also asked with a reference edge (`docs/specs/m22-snap-parallel-kernel.md`),
//! and half with a reference point (`docs/specs/m22-snap-from-point-kernel.md`).

mod infer_reference;

use drydock_kernel::editpath::EditPath;
use drydock_kernel::infer::*;
use drydock_kernel::model::*;
use drydock_kernel::topology::*;
use glam::{DMat4, DQuat, DVec2, DVec3};
use infer_reference::Scene;
use proptest::prelude::*;
use proptest::sample::select;

// -- models ------------------------------------------------------------------------

/// A piece of geometry that shares nothing with the other pieces, though it may lie on them.
#[derive(Clone, Debug)]
struct Patch {
    kind: Kind,
    /// Corner, in half meters.
    at: (i32, i32, i32),
    /// Which two axes it spans.
    turn: usize,
    cells: (usize, usize),
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// Cells that share their edges.
    Grid,
    /// The same, with every other corner this far off the plane.
    Bent(f64),
    /// A square with a square hole.
    Ring,
    /// A face with a notch.
    Notched,
    /// Edges without faces.
    Wires,
}

fn patch() -> impl Strategy<Value = Patch> {
    let kind = select(vec![
        Kind::Grid,
        Kind::Grid,
        Kind::Grid,
        Kind::Bent(1e-6),
        Kind::Bent(0.004),
        Kind::Bent(0.3),
        Kind::Ring,
        Kind::Notched,
        Kind::Wires,
    ]);
    let at = (-4i32..=4, -4i32..=4, 0i32..=4);
    (kind, at, 0usize..3, (1usize..=5, 1usize..=4)).prop_map(|(kind, at, turn, cells)| Patch {
        kind,
        at,
        turn,
        cells,
    })
}

fn polygon(ctx: &mut Context, points: &[DVec3], log: &mut Edit) -> Loop {
    let corners: Vec<_> = points.iter().map(|&p| ctx.insert_vertex(p, log)).collect();
    let uses = (0..corners.len()).map(|i| {
        let next = corners[(i + 1) % corners.len()];
        EdgeUse::forward(ctx.insert_edge(corners[i], next, log).unwrap())
    });
    Loop {
        uses: uses.collect(),
    }
}

impl Patch {
    fn add(&self, ctx: &mut Context, log: &mut Edit) {
        let at = DVec3::new(self.at.0.into(), self.at.1.into(), self.at.2.into()) / 2.0;
        let axes = [
            (DVec3::X, DVec3::Y),
            (DVec3::Y, DVec3::Z),
            (DVec3::Z, DVec3::X),
        ];
        let (u, v) = axes[self.turn];
        let p = |x: f64, y: f64| at + u * x + v * y;
        let bend = match self.kind {
            Kind::Bent(by) => by,
            _ => 0.0,
        };
        let square = |lo: f64, hi: f64| [p(lo, lo), p(hi, lo), p(hi, hi), p(lo, hi)];
        match self.kind {
            Kind::Ring => {
                let outer = polygon(ctx, &square(0.0, 3.0), log);
                let mut hole = square(1.0, 2.0);
                hole.reverse();
                let inner = vec![polygon(ctx, &hole, log)];
                ctx.insert_face(Face { outer, inner }, log).unwrap();
            }
            Kind::Notched => {
                let points = [
                    (0, 0),
                    (3, 0),
                    (3, 3),
                    (2, 3),
                    (2, 1),
                    (1, 1),
                    (1, 3),
                    (0, 3),
                ];
                let points = points.map(|(x, y)| p(x.into(), y.into()));
                let outer = polygon(ctx, &points, log);
                let inner = Vec::new();
                ctx.insert_face(Face { outer, inner }, log).unwrap();
            }
            Kind::Wires => {
                for i in 0..self.cells.0 {
                    let i = i as f64;
                    let a = ctx.insert_vertex(p(i, 0.0), log);
                    let b = ctx.insert_vertex(p(0.0, i + 1.0) + u.cross(v) * 0.5, log);
                    ctx.insert_edge(a, b, log).unwrap();
                }
            }
            Kind::Grid | Kind::Bent(_) => {
                let (nx, ny) = self.cells;
                let mut corners = Vec::new();
                for y in 0..=ny {
                    for x in 0..=nx {
                        let off = u.cross(v) * if (x + y) % 2 == 0 { 0.0 } else { bend };
                        corners.push(ctx.insert_vertex(p(x as f64, y as f64) + off, log));
                    }
                }
                let corner = |x: usize, y: usize| corners[y * (nx + 1) + x];
                let mut side =
                    |a: VertexId, b: VertexId, log: &mut Edit| match ctx.edge_between(a, b) {
                        Some(e) if ctx.edge(e).unwrap().ends[0] == a => EdgeUse::forward(e),
                        Some(e) => EdgeUse::backward(e),
                        None => EdgeUse::forward(ctx.insert_edge(a, b, log).unwrap()),
                    };
                let mut loops = Vec::new();
                for y in 0..ny {
                    for x in 0..nx {
                        let ring = [
                            corner(x, y),
                            corner(x + 1, y),
                            corner(x + 1, y + 1),
                            corner(x, y + 1),
                        ];
                        let uses = (0..4).map(|i| side(ring[i], ring[(i + 1) % 4], log));
                        loops.push(Loop {
                            uses: uses.collect(),
                        });
                    }
                }
                for outer in loops {
                    let inner = Vec::new();
                    ctx.insert_face(Face { outer, inner }, log).unwrap();
                }
            }
        }
    }
}

/// Where an instance sits: offset in half meters, turn, scale.
type Put = ((i32, i32, i32), usize, usize);

fn put() -> impl Strategy<Value = Put> {
    ((-6i32..=6, -6i32..=6, -1i32..=3), 0usize..5, 0usize..5)
}

fn transform(&(at, turn, scale): &Put) -> DMat4 {
    let turns = [
        DQuat::IDENTITY,
        DQuat::IDENTITY,
        DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
        DQuat::from_rotation_x(0.7),
        DQuat::from_rotation_y(1.1) * DQuat::from_rotation_z(0.4),
    ];
    let scales = [
        DVec3::ONE,
        DVec3::ONE,
        DVec3::new(-1.0, 1.0, 1.0),
        DVec3::new(2.0, 0.5, 1.0),
        DVec3::splat(0.3),
    ];
    let at = DVec3::new(at.0.into(), at.1.into(), at.2.into()) / 2.0;
    DMat4::from_scale_rotation_translation(scales[scale], turns[turn], at)
}

#[derive(Clone, Debug)]
struct Build {
    root: Vec<Patch>,
    /// The patches of three components. The second holds the first, the third both.
    parts: Vec<Vec<Patch>>,
    inner: [Put; 3],
    placed: Vec<(usize, Put)>,
    /// Put every instance of the root in twice, at the same place.
    twice: bool,
    hide_first: bool,
    /// Shift of the whole model, to try large coordinates.
    far: f64,
}

fn build() -> impl Strategy<Value = Build> {
    (
        prop::collection::vec(patch(), 0..5),
        prop::collection::vec(prop::collection::vec(patch(), 1..4), 3),
        [put(), put(), put()],
        prop::collection::vec((0usize..3, put()), 0..5),
        prop::bool::weighted(0.2),
        prop::bool::weighted(0.2),
        select(vec![0.0, 0.0, 0.0, 1234.5, 80_000.0]),
    )
        .prop_map(
            |(root, parts, inner, placed, twice, hide_first, far)| Build {
                root,
                parts,
                inner,
                placed,
                twice,
                hide_first,
                far,
            },
        )
}

fn place(model: &mut Model, body: BodyId, definition: DefinitionId, transform: DMat4) {
    let instance = Instance {
        definition,
        transform,
        name: String::new(),
        material: None,
    };
    model
        .add_instance(body, instance, &mut ModelEdit::new())
        .unwrap();
}

impl Build {
    fn model(&self) -> Model {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        let mut fill = |model: &mut Model, body, patches: &[Patch], far: f64| {
            model
                .edit_geometry(body, &mut log, |ctx, log| {
                    for patch in patches {
                        patch.add(ctx, log);
                    }
                    let all: Vec<_> = ctx.vertices().map(|(id, v)| (id, v.position)).collect();
                    for (id, p) in all.into_iter().filter(|_| far != 0.0) {
                        let to = p + DVec3::new(far, -far, 0.0);
                        ctx.set_vertex_position(id, to, log).unwrap();
                    }
                })
                .unwrap();
        };
        fill(&mut model, BodyId::Root, &self.root, self.far);
        let mut parts = Vec::new();
        for patches in &self.parts {
            let info = DefinitionInfo {
                name: "part".to_string(),
                group: false,
            };
            let id = model.add_definition(info, &mut ModelEdit::new());
            fill(&mut model, BodyId::Definition(id), patches, 0.0);
            parts.push(id);
        }
        let holds = [(1, 0), (2, 0), (2, 1)];
        for ((outer, inner), put) in holds.into_iter().zip(&self.inner) {
            let body = BodyId::Definition(parts[outer]);
            place(&mut model, body, parts[inner], transform(put));
        }
        let shift = DMat4::from_translation(DVec3::new(self.far, -self.far, 0.0));
        for (part, put) in &self.placed {
            for _ in 0..if self.twice { 2 } else { 1 } {
                let at = shift * transform(put);
                place(&mut model, BodyId::Root, parts[*part], at);
            }
        }
        if self.hide_first {
            hide_first(&mut model);
        }
        model
    }
}

/// Hides the first instance of the root with a tag.
fn hide_first(model: &mut Model) {
    let Some((id, _)) = model.root().instances().next() else {
        return;
    };
    let mut log = ModelEdit::new();
    let tag = model.add_tag("Hidden", &mut log).unwrap();
    model.assign_tag(id, Some(tag), &mut log).unwrap();
    model.set_tag_visible(tag, false, &mut log).unwrap();
}

/// The open paths to try: the root, the root's instances, an instance inside each.
fn paths(model: &Model) -> Vec<EditPath> {
    let mut out = vec![EditPath::root()];
    for (id, _) in model.root().instances() {
        let open = EditPath::root().open(model, id).unwrap();
        let inside = model.body(open.body(model).unwrap()).unwrap();
        let deeper = inside.instances().last().map(|(id, _)| id);
        out.extend(deeper.and_then(|id| open.open(model, id)));
        out.push(open);
    }
    out
}

const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

// -- views -------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Look {
    /// Which point to aim at, and which one is the anchor and a center.
    aims: (prop::sample::Index, prop::sample::Index),
    /// How far the cursor is off the aim, pixels.
    off: (f64, f64),
    dir: DVec3,
    parallel: bool,
    /// Meters from the start of the ray to the aim.
    back: f64,
    /// Pixels per meter at the aim.
    zoom: f64,
    anchor: bool,
    /// Aim where an axis through the anchor crosses an edge, if one does.
    crossing: bool,
    /// Aim where two edges cross, if any do.
    intersection: bool,
    lock: Option<DVec3>,
    /// Aim where the lock line meets an edge or a face, if it meets any.
    meeting: bool,
    center: bool,
    /// Project straight down whatever the ray does: the kernel can't assume the two agree.
    skewed: bool,
    /// Which edge is the reference, if any, and whether to aim at a line it gives.
    reference: Option<(prop::sample::Index, bool)>,
    point: Option<FromPoint>,
}

/// A reference point.
#[derive(Clone, Debug)]
struct FromPoint {
    /// One of the aims, moved by `off`: some on corners, some in the air.
    at: prop::sample::Index,
    off: DVec3,
    /// Move the anchor to the same height, so that the axes through both meet.
    level: bool,
    lock: Option<usize>,
    /// Aim at a line through the point, or at where one crosses an edge or a line through the
    /// anchor.
    aimed: bool,
}

fn from_point() -> impl Strategy<Value = FromPoint> {
    let off = prop_oneof![
        3 => Just(DVec3::ZERO),
        1 => (-2.0f64..2.0, -2.0f64..2.0, -2.0f64..2.0).prop_map(DVec3::from),
    ];
    (
        any::<prop::sample::Index>(),
        off,
        any::<bool>(),
        // 3 is no axis: ignored.
        prop::option::weighted(0.3, 0usize..4),
        prop::bool::weighted(0.8),
    )
        .prop_map(|(at, off, level, lock, aimed)| FromPoint {
            at,
            off,
            level,
            lock,
            aimed,
        })
}

fn look() -> impl Strategy<Value = Look> {
    let any_dir = (-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0)
        .prop_filter("long enough", |d| DVec3::from(*d).length() > 0.1)
        .prop_map(DVec3::from);
    let dir = prop_oneof![
        select(vec![
            DVec3::NEG_Z,
            DVec3::NEG_Z,
            DVec3::Z,
            DVec3::X,
            DVec3::NEG_Y,
            DVec3::new(-1.0, -1.0, -1.0),
            DVec3::new(1.0, 0.0, -1e-7),
        ]),
        any_dir.clone(),
    ];
    let exact = Just((0.0, 0.0));
    let off = prop_oneof![
        exact,
        (-9.0f64..9.0, -9.0f64..9.0),
        (-60.0..60.0, -60.0..60.0)
    ];
    (
        (any::<prop::sample::Index>(), any::<prop::sample::Index>()),
        off,
        dir,
        any::<bool>(),
        select(vec![0.0, 0.5, 3.0, 20.0, 500.0]),
        select(vec![3.0, 20.0, 100.0, 400.0]),
        prop_oneof![
            Just((false, false)),
            Just((true, false)),
            Just((true, true))
        ],
        (
            prop::option::weighted(0.4, prop_oneof![Just(DVec3::X), Just(DVec3::Z), any_dir]),
            any::<bool>(),
        ),
        prop::bool::weighted(0.3),
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.3),
        (
            prop::option::weighted(
                0.6,
                (any::<prop::sample::Index>(), prop::bool::weighted(0.7)),
            ),
            prop::option::of(from_point()),
        ),
    )
        .prop_map(
            |(
                aims,
                off,
                dir,
                parallel,
                back,
                zoom,
                (anchor, crossing),
                (lock, meeting),
                center,
                skewed,
                intersection,
                (reference, point),
            )| {
                Look {
                    aims,
                    off,
                    dir,
                    parallel,
                    back,
                    zoom,
                    anchor,
                    crossing,
                    intersection,
                    lock,
                    meeting,
                    center,
                    skewed,
                    reference,
                    point,
                }
            },
        )
}

impl Look {
    /// Calls `check` with the probe, aimed at one of `aims` or at a crossing in `scene`, and the
    /// reference.
    fn with_probe<R>(
        &self,
        scene: &Scene,
        aims: &[DVec3],
        check: impl FnOnce(&Probe, &Reference) -> R,
    ) -> R {
        let fallback = [DVec3::ZERO];
        let aims = if aims.is_empty() { &fallback } else { aims };
        let (mut aim, mut other) = (*self.aims.0.get(aims), *self.aims.1.get(aims));
        if self.crossing {
            let crossings = scene.crossing_aims(other, AXES);
            if !crossings.is_empty() {
                aim = *self.aims.0.get(&crossings);
            }
        }
        if self.intersection {
            let intersections = scene.intersection_aims();
            if !intersections.is_empty() {
                aim = *self.aims.0.get(&intersections);
            }
        }
        if let (Some(lock), true) = (self.lock, self.meeting) {
            let meetings = scene.lock_aims(other, lock);
            if !meetings.is_empty() {
                aim = *self.aims.0.get(&meetings);
            }
        }
        let point = self.point.as_ref().map(|p| *p.at.get(aims) + p.off);
        if let (Some(q), Some(FromPoint { level: true, .. })) = (point, &self.point) {
            other.z = q.z;
        }
        let edges = scene.edge_ends();
        let mut edge = None;
        if let Some((index, at_line)) = self.reference.filter(|_| !edges.is_empty()) {
            let ends = *index.get(&edges);
            edge = Some(ends);
            if at_line {
                aim = *self.aims.0.get(&scene.line_aims(other, ends, DVec3::Z));
            }
        }
        if let (Some(q), Some(FromPoint { aimed: true, .. })) = (point, &self.point) {
            let probe = Probe {
                cursor: DVec2::ZERO,
                origin: aim - self.dir,
                dir: self.dir,
                parallel: true,
                project: &|_| None,
                radius: 10.0,
                anchor: self.anchor.then_some(other),
                axes: AXES,
                centers: &[],
                lock: self.lock,
            };
            let points = scene.point_aims(&probe, q, edge);
            if !points.is_empty() {
                aim = *self.aims.0.get(&points);
            }
        }
        let forward = self.dir.normalize();
        let (right, up) = forward.any_orthonormal_pair();
        let eye = aim - forward * self.back;
        let off = DVec2::from(self.off);
        // Straight ahead is pixel (0, 0); `focus` keeps the zoom at the aim.
        let focus = self.zoom * self.back.max(0.1);
        let project = |p: DVec3| {
            let q = p - eye;
            if self.skewed {
                return Some(DVec2::new(q.x, q.y) * self.zoom);
            }
            let across = DVec2::new(q.dot(right), q.dot(up));
            let depth = q.dot(forward);
            match self.parallel {
                true => Some(across * self.zoom),
                false => (depth > 0.0).then(|| across * focus / depth),
            }
        };
        let (origin, dir) = if self.parallel {
            let off = off / self.zoom;
            (eye + right * off.x + up * off.y, forward * 2.0)
        } else {
            let off = off / focus;
            (eye, forward + right * off.x + up * off.y)
        };
        let probe = Probe {
            cursor: off,
            origin,
            dir,
            parallel: self.parallel,
            project: &project,
            radius: 10.0,
            anchor: self.anchor.then_some(other),
            axes: AXES,
            centers: if self.center { &[other] } else { &[] },
            lock: self.lock,
        };
        let reference = Reference {
            edge,
            point,
            point_lock: self.point.as_ref().and_then(|p| p.lock),
        };
        check(&probe, &reference)
    }
}

// -- the checks --------------------------------------------------------------------

fn agree_at(
    model: &Model,
    path: &EditPath,
    rest: bool,
    looks: &[Look],
) -> Result<(), TestCaseError> {
    let scene = Scene::of_model(model, path, rest).expect("the path is good");
    let aims = scene.aims();
    let own = model.body(path.body(model).unwrap()).unwrap().geometry();
    for look in looks {
        look.with_probe(&scene, &aims, |probe, reference| {
            if let Some(edge) = reference.edge {
                let alone = Reference {
                    edge: Some(edge),
                    ..Reference::default()
                };
                let got = infer_with_reference(model, path, rest, probe, &alone);
                let want = scene.infer_with_edge(probe, edge);
                prop_assert_eq!(got, want, "reference {:?} {:?} {}", edge, path, rest);
            }
            if reference.point.is_some() {
                let got = infer_with_reference(model, path, rest, probe, reference);
                let want = scene.infer_with_reference(probe, reference);
                prop_assert_eq!(got, want, "{:?} {:?} {}", reference, path, rest);
            }
            let got = edge_under(model, path, rest, probe);
            prop_assert_eq!(got, scene.edge_under(probe), "edge {:?} {}", path, rest);
            let got = infer_in(model, path, rest, probe);
            prop_assert_eq!(got, scene.infer(probe), "infer {:?} {}", path, rest);
            let none = infer_with_reference(model, path, rest, probe, &Reference::default());
            prop_assert_eq!(none, got, "no reference {:?} {}", path, rest);
            let got = pick_in(model, path, rest, probe);
            prop_assert_eq!(got, scene.pick(probe), "pick {:?} {}", path, rest);
            let got = ray_face_in(model, path, rest, probe.origin, probe.dir);
            let want = ray_face(own, probe.origin, probe.dir);
            prop_assert_eq!(got, want, "face {:?} {}", path, rest);
            Ok(())
        })?;
    }
    Ok(())
}

/// Every look, in every open path, with and without the rest of the model.
fn agree(model: &Model, looks: &[Look]) -> Result<(), TestCaseError> {
    for path in paths(model) {
        agree_at(model, &path, true, looks)?;
        if !path.is_root() {
            agree_at(model, &path, false, looks)?;
        }
    }
    let ctx = model.root().geometry();
    let scene = Scene::of_context(ctx);
    let aims = scene.aims();
    for look in looks {
        look.with_probe(&scene, &aims, |probe, _| {
            prop_assert_eq!(
                infer(ctx, probe),
                scene.infer(probe),
                "infer, root geometry"
            );
            prop_assert_eq!(pick(ctx, probe), scene.pick(probe), "pick, root geometry");
            let got = ray_face(ctx, probe.origin, probe.dir);
            prop_assert_eq!(got, scene.ray_face(probe.origin, probe.dir));
            Ok(())
        })?;
    }
    Ok(())
}

// The same test four times over, so that its 64 cases, which are slow, run side by side.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn answers_are_those_of_the_plain_search(
        build in build(),
        looks in prop::collection::vec(look(), 8),
    ) {
        agree(&build.model(), &looks)?;
    }

    #[test]
    fn answers_are_those_of_the_plain_search_2(
        build in build(),
        looks in prop::collection::vec(look(), 8),
    ) {
        agree(&build.model(), &looks)?;
    }

    #[test]
    fn answers_are_those_of_the_plain_search_3(
        build in build(),
        looks in prop::collection::vec(look(), 8),
    ) {
        agree(&build.model(), &looks)?;
    }

    #[test]
    fn answers_are_those_of_the_plain_search_4(
        build in build(),
        looks in prop::collection::vec(look(), 8),
    ) {
        agree(&build.model(), &looks)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// The same path asked again right after each edit, and then in a clone from before it.
    #[test]
    fn answers_follow_edits(
        build in build(),
        looks in prop::collection::vec(look(), 6),
        extra in patch(),
        by in -2.0f64..2.0,
        path in any::<prop::sample::Index>(),
        rest in any::<bool>(),
    ) {
        let mut model = build.model();
        let before = model.clone();
        let path = path.get(&paths(&model)).clone();
        agree_at(&model, &path, rest, &looks)?;

        let mut log = ModelEdit::new();
        let body = path.body(&model).unwrap();
        model
            .edit_geometry(body, &mut log, |ctx, log| {
                let old: Vec<_> = ctx.faces().map(|(id, _)| id).collect();
                for id in old {
                    ctx.delete_face(id, log).unwrap();
                }
                extra.add(ctx, log);
            })
            .unwrap();
        agree_at(&model, &path, rest, &looks)?;
        agree_at(&before, &path, rest, &looks)?;
        agree_at(&model, &path, rest, &looks)?;

        let first = model.root().instances().next().map(|(id, i)| (id, i.clone()));
        if let Some((id, mut instance)) = first {
            instance.transform = DMat4::from_translation(DVec3::splat(by)) * instance.transform;
            model.set_instance(BodyId::Root, id, instance, &mut log).unwrap();
            agree_at(&model, &path, rest, &looks)?;
        }
        model.apply_edit(&log.inverse()).unwrap();
        agree_at(&model, &path, rest, &looks)?;
        if path.is_root() {
            hide_first(&mut model);
            agree_at(&model, &path, rest, &looks)?;
        }
    }
}

// -- fixed cases -------------------------------------------------------------------

/// Asks for a ray in a parallel view with nothing but faces in reach, and returns the hit.
fn face_hit(model: &Model, scene: &Scene, origin: DVec3, dir: DVec3) -> Option<DVec3> {
    let probe = Probe {
        cursor: DVec2::ZERO,
        origin,
        dir,
        parallel: true,
        project: &|_| None,
        radius: 10.0,
        anchor: None,
        axes: [DVec3::X, DVec3::Y, DVec3::Z],
        centers: &[],
        lock: None,
    };
    let got = infer_in(model, &EditPath::root(), true, &probe);
    assert_eq!(got, scene.infer(&probe), "infer from {origin} along {dir}");
    let picked = pick_in(model, &EditPath::root(), true, &probe);
    assert_eq!(picked, scene.pick(&probe), "pick from {origin} along {dir}");
    let face = ray_face_in(model, &EditPath::root(), true, origin, dir);
    let want = ray_face(model.root().geometry(), origin, dir);
    assert_eq!(face, want, "face from {origin} along {dir}");
    got.filter(|i| matches!(i.snap, Snap::OnFace(_)))
        .map(|i| i.point)
}

fn root_model(fill: impl FnOnce(&mut Context, &mut Edit)) -> Model {
    let mut model = Model::new();
    model
        .edit_geometry(BodyId::Root, &mut ModelEdit::new(), fill)
        .unwrap();
    model
}

/// The plane of a face whose corners don't lie in one plane runs past the box around its
/// corners. A ray can meet the face there.
#[test]
fn a_ray_meets_a_bent_face_outside_the_box_of_its_corners() {
    let model = root_model(|ctx, log| {
        for i in 0..20 {
            let at = DVec3::new(0.0, 6.0 * f64::from(i), 0.0);
            let corners = [
                at,
                at + DVec3::new(4.0, 0.0, 0.0),
                at + DVec3::new(4.0, 4.0, 1.0),
                at + DVec3::new(0.0, 4.0, 0.0),
            ];
            let outer = polygon(ctx, &corners, log);
            let inner = Vec::new();
            ctx.insert_face(Face { outer, inner }, log).unwrap();
        }
    });
    let scene = Scene::of_model(&model, &EditPath::root(), true).unwrap();
    let mut outside = 0;
    for face in 0..20 {
        for y in 1..20 {
            for z in -12..=0 {
                let y = 6.0 * f64::from(face) + 0.1 * f64::from(y);
                let origin = DVec3::new(-3.0, y, 0.02 * f64::from(z));
                let hit = face_hit(&model, &scene, origin, DVec3::X);
                outside += usize::from(hit.is_some_and(|p| p.z < -0.01));
            }
        }
    }
    assert!(outside > 100, "{outside} hits below the corners");
}

/// Faces that lie on each other are hit at the same distance: the lowest place and id win,
/// whatever the faces' size and position.
#[test]
fn faces_on_each_other_are_told_apart_by_id() {
    let sizes = [(1.0, 7.0), (0.0, 9.0), (3.0, 4.0), (2.0, 9.0), (0.0, 5.0)];
    let mut model = root_model(|ctx, log| {
        for i in 0..40 {
            let (lo, hi) = sizes[i % 5];
            let shift = (i / 5) as f64 * 0.5;
            let p = |x: f64, y: f64| DVec3::new(x + shift, y - shift, 1.0);
            let outer = polygon(ctx, &[p(lo, lo), p(hi, lo), p(hi, hi), p(lo, hi)], log);
            let inner = Vec::new();
            ctx.insert_face(Face { outer, inner }, log).unwrap();
        }
    });
    let sweep = |model: &Model| {
        let scene = Scene::of_model(model, &EditPath::root(), true).unwrap();
        let mut hits = 0;
        for x in 0..25 {
            for y in 0..25 {
                let at = DVec3::new(f64::from(x) * 0.53, f64::from(y) * 0.53 - 4.0, 5.0);
                hits += usize::from(face_hit(model, &scene, at, DVec3::NEG_Z).is_some());
            }
        }
        assert!(hits > 200, "{hits} hits");
    };
    sweep(&model);
    let geometry = model.root().geometry().clone();
    let info = DefinitionInfo {
        name: "copy".to_string(),
        group: false,
    };
    let copy = model.add_definition(info, &mut ModelEdit::new());
    model
        .edit_geometry(BodyId::Definition(copy), &mut ModelEdit::new(), |ctx, _| {
            *ctx = geometry;
        })
        .unwrap();
    for x in [0.0, -1.0, 1.0] {
        let at = DMat4::from_translation(DVec3::new(x, 0.0, 0.0));
        place(&mut model, BodyId::Root, copy, at);
    }
    sweep(&model);
}
