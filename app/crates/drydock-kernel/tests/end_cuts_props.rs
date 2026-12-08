// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Properties of cut boards (`docs/specs/m14-end-cuts.md`): any good end cuts make a clean
//! solid with flat faces, the analytic volume and the long-point length; mirrored cuts make
//! the mirrored board; cuts that meet are refused and change nothing.

use drydock_kernel::board::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec3};
use proptest::prelude::*;

const T: f64 = 0.0381;
const W: f64 = 0.0889;

fn tan(degrees: f64) -> f64 {
    degrees.to_radians().tan()
}

fn setup() -> (Model, StockId) {
    let mut m = Model::new();
    let b = m
        .add_stock_item(StockItem::board("2x4", T, W), &mut ModelEdit::new())
        .unwrap();
    (m, b)
}

#[derive(Clone, Debug)]
struct Cuts {
    ends: [(f64, f64); 2],
    rip: Option<f64>,
    planed: Option<f64>,
}

impl Cuts {
    fn width(&self) -> f64 {
        self.rip.unwrap_or(W)
    }
    fn thickness(&self) -> f64 {
        self.planed.unwrap_or(T)
    }
    /// The length both cuts take away along the worst of the four long edges.
    fn need(&self) -> f64 {
        let (w, t) = (self.width(), self.thickness());
        let inset = |(m, b): (f64, f64), y: f64, z: f64| {
            let (m, b) = (tan(m), tan(b));
            m * y + b * z - (m * w).min(0.0) - (b * t).min(0.0)
        };
        [(0.0, 0.0), (w, 0.0), (0.0, t), (w, t)]
            .iter()
            .map(|&(y, z)| inset(self.ends[0], y, z) + inset(self.ends[1], y, z))
            .fold(0.0, f64::max)
    }
    fn params(&self, b: StockId, length: f64) -> PartParams {
        let mut p = BoardParams::new(b, length);
        p.rip = self.rip;
        p.planed = self.planed;
        p.ends = [
            EndCut::new(self.ends[0].0, self.ends[0].1),
            EndCut::new(self.ends[1].0, self.ends[1].1),
        ];
        p.into()
    }
    fn volume(&self, l: f64) -> f64 {
        let (w, t) = (self.width(), self.thickness());
        let reach = |(m, b): (f64, f64)| (tan(m).abs() * w + tan(b).abs() * t) / 2.0;
        w * t * (l - reach(self.ends[0]) - reach(self.ends[1]))
    }
    fn swapped(&self) -> Cuts {
        Cuts {
            ends: [self.ends[1], self.ends[0]],
            ..self.clone()
        }
    }
    fn miters_flipped(&self) -> Cuts {
        let f = |(m, b): (f64, f64)| (-m, b);
        Cuts {
            ends: [f(self.ends[0]), f(self.ends[1])],
            ..self.clone()
        }
    }
    fn bevels_flipped(&self) -> Cuts {
        let f = |(m, b): (f64, f64)| (m, -b);
        Cuts {
            ends: [f(self.ends[0]), f(self.ends[1])],
            ..self.clone()
        }
    }
}

fn angle() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.0),
        Just(45.0),
        Just(-45.0),
        Just(80.0),
        Just(-80.0),
        -80.0..=80.0f64,
    ]
}

fn cuts() -> impl Strategy<Value = Cuts> {
    (
        proptest::collection::vec(angle(), 4),
        proptest::option::of(0.01..=W),
        proptest::option::of(0.005..=T),
    )
        .prop_map(|(a, rip, planed)| Cuts {
            ends: [(a[0], a[1]), (a[2], a[3])],
            rip,
            planed,
        })
}

fn corners(m: &Model, d: DefinitionId) -> Vec<DVec3> {
    m.body(BodyId::Definition(d))
        .unwrap()
        .geometry()
        .vertices()
        .map(|(_, v)| v.position)
        .collect()
}

/// Add a board with these cuts; check it and return its corners and volume.
fn build(cuts: &Cuts, l: f64) -> Result<(Vec<DVec3>, f64), TestCaseError> {
    let (mut m, b) = setup();
    let i = m
        .add_board(
            BodyId::Root,
            &cuts.params(b, l),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
    let d = m.root().instance(i).unwrap().definition;
    let g = m.body(BodyId::Definition(d)).unwrap().geometry();
    prop_assert_eq!(
        (g.vertex_count(), g.edge_count(), g.face_count()),
        (8, 12, 6)
    );
    let report = check_body(&m, BodyId::Definition(d)).unwrap();
    prop_assert!(report.is_clean(), "{:?}", report);
    let volume = report.volume.unwrap();
    let want = cuts.volume(l);
    prop_assert!(
        (volume - want).abs() <= 1e-9 * want.max(1e-9),
        "volume {} want {}",
        volume,
        want
    );
    for (id, face) in g.faces() {
        let plane = g.face_plane(id).unwrap();
        for p in g.loop_points(&face.outer) {
            let off = (p - plane.point).dot(plane.normal);
            prop_assert!(off.abs() < 1e-9, "face {:?} off by {}", id, off);
        }
    }
    let p = corners(&m, d);
    let lo = p.iter().fold(DVec3::splat(f64::INFINITY), |a, b| a.min(*b));
    let hi = p
        .iter()
        .fold(DVec3::splat(f64::NEG_INFINITY), |a, b| a.max(*b));
    let size = DVec3::new(l, cuts.width(), cuts.thickness());
    prop_assert!(lo.abs().max_element() <= 1e-9, "min {:?}", lo);
    prop_assert!(
        (hi - size).abs().max_element() <= 1e-9,
        "max {:?} want {:?}",
        hi,
        size
    );
    prop_assert!(m.validate().is_empty(), "{:?}", m.validate());
    Ok((p, volume))
}

/// Every point of `a` has a point of `b`, mapped, within 1e-9 (both have 8 distinct points).
fn same_points(
    a: &[DVec3],
    b: &[DVec3],
    map: impl Fn(DVec3) -> DVec3,
) -> Result<(), TestCaseError> {
    prop_assert_eq!(a.len(), b.len());
    for p in a {
        let q = map(*p);
        prop_assert!(
            b.iter().any(|r| (*r - q).abs().max_element() <= 1e-9),
            "{:?} (mirrored {:?}) not in {:?}",
            p,
            q,
            b
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn good_cuts_make_a_clean_solid_with_the_analytic_volume(
        cuts in cuts(),
        extra in 1e-4..2.0f64,
    ) {
        let l = cuts.need() + extra;
        build(&cuts, l)?;
    }

    #[test]
    fn mirrored_cuts_make_the_mirrored_board(cuts in cuts(), extra in 1e-4..2.0f64) {
        let l = cuts.need() + extra;
        let (w, t) = (cuts.width(), cuts.thickness());
        let (p, volume) = build(&cuts, l)?;
        // Mirrored across x = l/2: the ends swap.
        let (q, v) = build(&cuts.swapped(), l)?;
        prop_assert!((v - volume).abs() <= 1e-9 * volume, "{} {}", v, volume);
        same_points(&p, &q, |p| DVec3::new(l - p.x, p.y, p.z))?;
        // Mirrored across y = w/2: the miters change sign.
        let (q, v) = build(&cuts.miters_flipped(), l)?;
        prop_assert!((v - volume).abs() <= 1e-9 * volume, "{} {}", v, volume);
        same_points(&p, &q, |p| DVec3::new(p.x, w - p.y, p.z))?;
        // Mirrored across z = t/2: the bevels change sign.
        let (q, v) = build(&cuts.bevels_flipped(), l)?;
        prop_assert!((v - volume).abs() <= 1e-9 * volume, "{} {}", v, volume);
        same_points(&p, &q, |p| DVec3::new(p.x, p.y, t - p.z))?;
    }

    #[test]
    fn cuts_that_meet_are_refused_and_change_nothing(
        cuts in cuts(),
        fraction in 0.0..=1.0f64,
    ) {
        let need = cuts.need();
        prop_assume!(need > 1e-3);
        let l = need * fraction + LINEAR_TOL * 0.5;
        prop_assume!(l <= need);
        let (mut m, b) = setup();
        let before = m.clone();
        let mut log = ModelEdit::new();
        prop_assert_eq!(
            m.add_board(BodyId::Root, &cuts.params(b, l), DMat4::IDENTITY, &mut log),
            Err(ModelError::BadBoard)
        );
        prop_assert_eq!(&m, &before);
        prop_assert!(log.is_empty());
    }
}
