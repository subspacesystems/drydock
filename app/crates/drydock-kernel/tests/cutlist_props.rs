// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Cut list properties (`docs/specs/m14-cutlist.md`): boards of random sizes placed with
//! random scales, mirrors, turns and offsets, some inside an assembly.

mod cutlist_common;
use cutlist_common::*;

use drydock_kernel::cutlist::{CutRow, Scope, cut_list, parts};
use drydock_kernel::explode::explode;
use drydock_kernel::model::*;
use glam::{DMat4, DQuat, DVec3};
use proptest::prelude::*;

fn extent() -> impl Strategy<Value = f64> {
    (1u32..=200).prop_map(|n| n as f64 * 0.005)
}

fn dims() -> impl Strategy<Value = DVec3> {
    (extent(), extent(), extent()).prop_map(|(x, y, z)| v(x, y, z))
}

/// A scale factor in [0.25, 4], maybe negative (a mirror).
fn factor() -> impl Strategy<Value = f64> {
    (1u32..=16, any::<bool>()).prop_map(|(n, neg)| {
        let f = n as f64 * 0.25;
        if neg { -f } else { f }
    })
}

fn turn() -> impl Strategy<Value = DQuat> {
    (-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0, 0.0f64..6.3).prop_map(|(x, y, z, a)| {
        let axis = v(x, y, z);
        if axis.length() < 1e-3 {
            DQuat::IDENTITY
        } else {
            DQuat::from_axis_angle(axis.normalize(), a)
        }
    })
}

fn offset() -> impl Strategy<Value = DVec3> {
    (-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0).prop_map(|(x, y, z)| v(x, y, z))
}

fn rigid() -> impl Strategy<Value = DMat4> {
    (turn(), offset()).prop_map(|(q, t)| DMat4::from_rotation_translation(q, t))
}

fn sorted_desc(d: DVec3) -> DVec3 {
    let mut a = [d.x.abs(), d.y.abs(), d.z.abs()];
    a.sort_by(|p, q| q.total_cmp(p));
    v(a[0], a[1], a[2])
}

/// Rows as comparable values (sizes rounded to a micrometer).
fn row_keys(rows: &[CutRow]) -> Vec<(String, Option<MaterialId>, [i64; 3], usize)> {
    rows.iter()
        .map(|r| {
            let s = r.size * 1e6;
            (
                r.name.clone(),
                r.material,
                [s.x.round() as i64, s.y.round() as i64, s.z.round() as i64],
                r.quantity,
            )
        })
        .collect()
}

/// One board kind: its size, name index, material index (0 = none) and placements.
#[derive(Clone, Debug)]
struct Kind {
    size: DVec3,
    name: usize,
    material: usize,
    places: Vec<DMat4>,
}

fn kind() -> impl Strategy<Value = Kind> {
    (
        dims(),
        0usize..3,
        0usize..3,
        prop::collection::vec(rigid(), 1..4),
    )
        .prop_map(|(size, name, material, places)| Kind {
            size,
            name,
            material,
            places,
        })
}

const NAMES: [&str; 3] = ["Rail", "Stile", "Panel"];

/// Build the kinds into `body`; returns the instance ids placed.
fn build(model: &mut Model, body: BodyId, kinds: &[Kind], mats: &[MaterialId]) -> Vec<InstanceId> {
    let mut ids = Vec::new();
    for (i, k) in kinds.iter().enumerate() {
        let (def, _) = board(model, &format!("Def {i}"), k.size);
        let m = if k.material == 0 {
            None
        } else {
            Some(mats[k.material - 1])
        };
        for &p in &k.places {
            ids.push(place(model, body, def, p, NAMES[k.name], m));
        }
    }
    ids
}

fn materials(model: &mut Model) -> Vec<MaterialId> {
    vec![material(model, "Oak"), material(model, "Birch ply")]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// The size is the board's extents scaled by the instance's per-axis factors, sorted;
    /// turning and moving the instance changes nothing.
    #[test]
    fn size_is_scaled_extents_sorted(
        d in dims(),
        sx in factor(), sy in factor(), sz in factor(),
        outer in rigid(),
        inner in rigid(),
    ) {
        let mut model = Model::new();
        let (def, _) = board(&mut model, "B", d);
        let scale = v(sx, sy, sz);
        // The scale acts on the definition's own axes, then a rigid placement follows.
        place_root(&mut model, def, outer * DMat4::from_scale(scale));
        // The same scaled board inside a rigidly placed assembly.
        let asm = definition(&mut model, "Asm", false);
        place(&mut model, BodyId::Definition(asm), def, inner * DMat4::from_scale(scale), "", None);
        place_root(&mut model, asm, outer);
        let want = sorted_desc(d * scale);
        let got = parts(&model, &Scope::Model);
        prop_assert_eq!(got.len(), 2);
        for p in got {
            prop_assert!(close(p.size, want, 1e-9), "size {:?}, want {:?}", p.size, want);
            prop_assert!(p.size.x >= p.size.y && p.size.y >= p.size.z && p.size.z >= 0.0);
        }
    }

    /// Quantities add up to the number of parts, and every row's size is sorted.
    #[test]
    fn quantities_sum_to_parts(kinds in prop::collection::vec(kind(), 1..5)) {
        let mut model = Model::new();
        let mats = materials(&mut model);
        build(&mut model, BodyId::Root, &kinds, &mats);
        let rows = cut_list(&model, &Scope::Model);
        let count: usize = kinds.iter().map(|k| k.places.len()).sum();
        prop_assert_eq!(parts(&model, &Scope::Model).len(), count);
        prop_assert_eq!(rows.iter().map(|r| r.quantity).sum::<usize>(), count);
        for r in &rows {
            prop_assert!(r.quantity >= 1);
            prop_assert!(r.size.x >= r.size.y && r.size.y >= r.size.z);
        }
    }

    /// Placing one more copy of a part adds one to its row and leaves the others alone.
    #[test]
    fn copying_an_instance_adds_one(
        kinds in prop::collection::vec(kind(), 1..5),
        pick in any::<prop::sample::Index>(),
        at in rigid(),
    ) {
        let mut model = Model::new();
        let mats = materials(&mut model);
        let ids = build(&mut model, BodyId::Root, &kinds, &mats);
        let before = cut_list(&model, &Scope::Model);
        let source = model.root().instance(ids[pick.index(ids.len())]).unwrap().clone();
        let copy = Instance { transform: at * source.transform, ..source };
        let mut edit = ModelEdit::new();
        let new_id = model.add_instance(BodyId::Root, copy, &mut edit).unwrap();
        let after = cut_list(&model, &Scope::Model);
        let added = parts(&model, &Scope::Instances(vec![new_id]));
        prop_assert_eq!(added.len(), 1);
        let a = &added[0];
        let mut want = before.clone();
        let hit = want.iter_mut().find(|r| {
            r.name == a.name && r.material == a.material && close(r.size, a.size, 1e-5)
        });
        prop_assert!(hit.is_some());
        hit.unwrap().quantity += 1;
        prop_assert_eq!(row_keys(&after), row_keys(&want));
    }

    /// Wrapping parts in an unpainted assembly at a rigid placement keeps the rows, and so
    /// does exploding the wrapper again.
    #[test]
    fn wrapping_and_exploding_keep_rows(
        kinds in prop::collection::vec(kind(), 1..5),
        wrap in rigid(),
    ) {
        let mut flat = Model::new();
        let mats = materials(&mut flat);
        build(&mut flat, BodyId::Root, &kinds, &mats);
        let want = row_keys(&cut_list(&flat, &Scope::Model));

        let mut model = Model::new();
        let mats = materials(&mut model);
        let asm = definition(&mut model, "Wrapper", false);
        // Inside the wrapper each placement is pre-multiplied by the wrapper's inverse, so
        // the parts end up where they were.
        let inv = wrap.inverse();
        let inner: Vec<Kind> = kinds
            .iter()
            .map(|k| Kind {
                places: k.places.iter().map(|&p| inv * p).collect(),
                ..k.clone()
            })
            .collect();
        build(&mut model, BodyId::Definition(asm), &inner, &mats);
        let w = place_root(&mut model, asm, wrap);
        prop_assert_eq!(row_keys(&cut_list(&model, &Scope::Model)), want.clone());

        let mut undo = UndoStack::new();
        explode(&mut model, BodyId::Root, w, &mut undo, "Explode").unwrap();
        prop_assert_eq!(row_keys(&cut_list(&model, &Scope::Model)), want);
    }

    /// The whole model's rows equal the rows of a selection of every root instance.
    #[test]
    fn selecting_everything_is_the_whole_model(kinds in prop::collection::vec(kind(), 1..5)) {
        let mut model = Model::new();
        let mats = materials(&mut model);
        let mut ids = build(&mut model, BodyId::Root, &kinds, &mats);
        ids.reverse();
        prop_assert_eq!(
            cut_list(&model, &Scope::Model),
            cut_list(&model, &Scope::Instances(ids))
        );
    }
}
