// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The README's example model (`docs/specs/m22-readme-model.md`): the committed file, and that
//! the generator in `examples/garden_workshop` writes it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use drydock::document::Document;
use drydock_kernel::board::PartParams;
use drydock_kernel::cutlist::{CutRow, Scope, cut_list, parts};
use drydock_kernel::model::{Body, BodyId, Instance, InstanceId, MaterialId, Model};
use drydock_kernel::stock_items::{StockId, StockKind};
use drydock_kernel::units::LengthFormat;
use glam::{DMat4, DVec3};

#[path = "../examples/garden_workshop/scene.rs"]
mod scene;

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs/examples/house.drydock")
}

/// The committed file, opened as File > Open does.
fn model() -> Model {
    Document::open(&path())
        .expect("the example opens")
        .kernel
        .expect("a native file has a model")
}

fn bodies(model: &Model) -> Vec<&Body> {
    let mut out = vec![model.root()];
    for (id, _) in model.definitions() {
        out.push(
            model
                .body(BodyId::Definition(id))
                .expect("a definition's body"),
        );
    }
    out
}

/// Every placed instance with its transform into the world.
fn placed(model: &Model) -> Vec<(InstanceId, Instance, DMat4)> {
    fn walk(model: &Model, body: &Body, at: DMat4, out: &mut Vec<(InstanceId, Instance, DMat4)>) {
        for (id, instance) in body.instances() {
            let world = at * instance.transform;
            out.push((id, instance.clone(), world));
            let inner = model
                .body(BodyId::Definition(instance.definition))
                .expect("an instance's definition");
            walk(model, inner, world, out);
        }
    }
    let mut out = Vec::new();
    walk(model, model.root(), DMat4::IDENTITY, &mut out);
    out
}

/// The root-level instance with this instance name, or definition name when it has none.
fn named(model: &Model, name: &str) -> InstanceId {
    let found: Vec<InstanceId> = model
        .root()
        .instances()
        .filter(|(_, i)| {
            let own = if i.name.is_empty() {
                model
                    .definition(i.definition)
                    .map_or("", |d| d.name.as_str())
            } else {
                i.name.as_str()
            };
            own == name
        })
        .map(|(id, _)| id)
        .collect();
    assert_eq!(found.len(), 1, "one root-level instance called {name:?}");
    found[0]
}

fn stock_rows(rows: &[CutRow]) -> Vec<&CutRow> {
    rows.iter().filter(|r| r.stock.is_some()).collect()
}

fn mitred(row: &CutRow) -> bool {
    row.ends
        .iter()
        .any(|end| *end != drydock_kernel::board::EndCut::SQUARE)
}

fn is_sheet(model: &Model, stock: StockId) -> bool {
    model
        .stock_items()
        .any(|(id, item)| id == stock && matches!(item.kind, StockKind::Sheet { .. }))
}

#[cfg(target_os = "linux")]
#[test]
fn the_committed_file_is_what_the_generator_writes() {
    let written = drydock_kernel::format::to_text(&scene::build()).expect("the scene saves");
    let committed = std::fs::read_to_string(path()).expect("the example file");
    assert!(
        written == committed,
        "docs/examples/house.drydock is stale: from app/, run \
         `cargo run -p drydock --example garden_workshop` and commit it"
    );
}

#[test]
fn it_opens_as_a_sound_model_of_a_modest_size() {
    let model = model();
    assert_eq!(model.validate(), Vec::new());
    let bytes = std::fs::metadata(path()).expect("the example file").len();
    assert!(bytes < 1_000_000, "{bytes} bytes");
}

#[test]
fn it_needs_no_other_files_and_no_library() {
    let model = model();
    for (_, material) in model.materials() {
        assert!(material.texture.is_none(), "{}: no textures", material.name);
    }
    for (_, item) in model.stock_items() {
        assert!(item.source.is_none(), "{}: an own stock item", item.name);
    }
}

#[test]
fn it_has_its_own_board_and_sheet_stock() {
    let model = model();
    let sheets = model
        .stock_items()
        .filter(|(_, item)| matches!(item.kind, StockKind::Sheet { .. }))
        .count();
    let boards = model.stock_items().count() - sheets;
    assert!(boards >= 2, "{boards} board items");
    assert!(sheets >= 1, "{sheets} sheet items");
}

#[test]
fn every_stock_part_has_its_stored_size_and_fits_its_stock() {
    let model = model();
    let mut count = 0;
    for (id, instance, _) in placed(&model) {
        let Ok(real) = model.part_size(id) else {
            continue;
        };
        let params: &PartParams = model.board_params(instance.definition).unwrap();
        let stored = model.board_size(params).expect("a good size");
        assert!(
            real.abs_diff_eq(stored, 1e-6),
            "stretched: {real} != {stored}"
        );
        count += 1;
    }
    assert!(count >= 12, "{count} stock parts");
    for row in cut_list(&model, &Scope::Model) {
        assert!(!row.oversize, "{} is bigger than its stock", row.name);
    }
}

#[test]
fn the_workbench_has_a_cut_list_worth_showing() {
    let model = model();
    let bench = named(&model, "Workbench");
    let rows = cut_list(&model, &Scope::Instances(vec![bench]));
    let stock = stock_rows(&rows);
    assert_eq!(
        stock.len(),
        rows.len(),
        "the bench is all stock parts: {rows:#?}"
    );
    let total: usize = stock.iter().map(|r| r.quantity).sum();
    assert!(total >= 10, "{total} parts");
    assert!(
        stock.iter().any(|r| r.quantity >= 4),
        "four legs (or more) in one row: {rows:#?}"
    );
    assert!(
        stock.iter().any(|r| is_sheet(&model, r.stock.unwrap())),
        "a panel: {rows:#?}"
    );
    assert!(stock.iter().any(|r| mitred(r)), "a mitred end: {rows:#?}");
    let used: BTreeSet<StockId> = stock.iter().filter_map(|r| r.stock).collect();
    assert!(used.len() >= 2, "more than one stock item");
    for part in parts(&model, &Scope::Instances(vec![bench])) {
        assert!(!part.name.trim().is_empty());
    }
}

#[test]
fn trees_and_other_things_repeat_as_components() {
    let model = model();
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    for (_, instance, _) in placed(&model) {
        let info = model.definition(instance.definition).expect("a definition");
        if !info.group && model.board_params(instance.definition).is_none() {
            *uses.entry(info.name.clone()).or_default() += 1;
        }
    }
    assert!(uses.get("Tree").is_some_and(|n| *n >= 3), "{uses:?}");
    assert!(uses.values().filter(|n| **n >= 2).count() >= 2, "{uses:?}");
}

#[test]
fn it_uses_several_materials() {
    let model = model();
    let mut used: BTreeSet<MaterialId> = BTreeSet::new();
    for body in bodies(&model) {
        for (face, paint) in body.face_material_entries() {
            if body.geometry().face(face).is_some() {
                used.extend(paint.front);
                used.extend(paint.back);
            }
        }
        used.extend(body.instances().filter_map(|(_, i)| i.material));
    }
    used.extend(model.stock_items().filter_map(|(_, item)| item.material));
    assert!(used.len() >= 6, "{} materials in use", used.len());
    let translucent = used
        .iter()
        .filter_map(|id| model.material(*id))
        .any(|m| m.color[3] < 1.0);
    assert!(translucent, "glass in a window");
}

#[test]
fn it_is_organized_with_tags_that_are_all_shown() {
    let model = model();
    let tags: Vec<_> = model.tags().iter().collect();
    assert!(tags.len() >= 3, "{} tags", tags.len());
    for (id, tag) in tags {
        assert!(tag.visible, "{} is shown", tag.name);
        assert!(
            !model.tags().instances_with(id).is_empty(),
            "{} is used",
            tag.name
        );
    }
}

#[test]
fn the_sign_has_3d_text() {
    let model = model();
    let sign = named(&model, "Sign");
    let instance = model.root().instance(sign).expect("at the root");
    assert!(model.board_params(instance.definition).is_none());
    let body = model
        .body(BodyId::Definition(instance.definition))
        .expect("the sign's body");
    let faces = body.geometry().faces().count();
    // A plain board has 6; raised letters add their caps and sides.
    assert!(faces >= 100, "{faces} faces");
}

#[test]
fn shadows_are_on_in_daylight_with_feet_and_inches() {
    let model = model();
    let sun = model.shadow_settings();
    assert!(sun.shadows && sun.on_ground);
    assert!((9..=17).contains(&sun.time.hour), "{:?}", sun.time);
    assert!(matches!(
        model.length_format(),
        LengthFormat::Architectural { .. }
    ));
}

#[test]
fn it_stands_on_the_ground_and_is_building_sized() {
    let model = model();
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut add = |body: &Body, world: DMat4| {
        for (_, vertex) in body.geometry().vertices() {
            let p = world.transform_point3(vertex.position);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    };
    add(model.root(), DMat4::IDENTITY);
    for (_, instance, world) in placed(&model) {
        let body = model
            .body(BodyId::Definition(instance.definition))
            .expect("a definition's body");
        add(body, world);
    }
    assert!(lo.z > -0.001, "below the ground: {}", lo.z);
    let size = hi - lo;
    assert!((3.0..30.0).contains(&size.x.max(size.y)), "{size}");
    assert!((2.0..10.0).contains(&size.z), "{size}");
}
