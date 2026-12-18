// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Library materials that are the same look become one model material
//! (`docs/specs/m14-library-material-reuse.md`).

use std::collections::BTreeMap;

use drydock_kernel::copy::{
    Clipboard, extract, import_library_item, insert, reusable_material, same_library_look,
};
use drydock_kernel::meta::*;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec2, DVec3};
use proptest::prelude::*;

const WALNUT_SHA: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
const PINE_SHA: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
const WALNUT_COLOR: [f32; 4] = [0.36, 0.25, 0.18, 1.0];
const WALNUT_SIZE: DVec2 = DVec2::new(1.2, 0.3);

fn cache_file() -> String {
    format!("/home/me/.cache/drydock/library/files/textures/{WALNUT_SHA}.png")
}

/// Walnut as the library serves it: name "Walnut", its blob, color and size; image at `path`.
fn walnut(path: &str) -> Material {
    let mut texture = Texture::library(TextureBlob::new(WALNUT_SHA, "walnut.png"), WALNUT_SIZE);
    texture.path = path.to_string();
    let mut material = Material::new("Walnut", WALNUT_COLOR);
    material.texture = Some(texture);
    material
}

/// The library material item Walnut.
fn walnut_item() -> Source {
    Source::new("test", "material/wood/walnut", "1")
}

/// A component item of the same library (its materials carry the component's source).
fn round_leg() -> Source {
    Source::new("test", "component/legs/round", "1")
}

fn square_leg() -> Source {
    Source::new("test", "component/legs/square", "2")
}

fn add(model: &mut Model, material: Material, source: Option<Source>) -> MaterialId {
    let id = model.add_material(material, &mut ModelEdit::new());
    if source.is_some() {
        model
            .set_source(SourceTarget::Material(id), source, &mut ModelEdit::new())
            .unwrap();
    }
    id
}

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// One square face in the root at `x`; returns it.
fn square(model: &mut Model, x: f64) -> FaceId {
    let mut edit = ModelEdit::new();
    model
        .edit_geometry(BodyId::Root, &mut edit, |ctx, log| {
            let points = [
                v(x, 0.0, 0.0),
                v(x + 1.0, 0.0, 0.0),
                v(x + 1.0, 1.0, 0.0),
                v(x, 1.0, 0.0),
            ];
            let vs: Vec<VertexId> = points.iter().map(|&p| ctx.insert_vertex(p, log)).collect();
            let mut uses = Vec::new();
            for i in 0..4 {
                let e = ctx.insert_edge(vs[i], vs[(i + 1) % 4], log).unwrap();
                uses.push(EdgeUse::forward(e));
            }
            ctx.insert_face(
                Face {
                    outer: Loop { uses },
                    inner: vec![],
                },
                log,
            )
            .unwrap()
        })
        .unwrap()
}

fn paint_face(model: &mut Model, face: FaceId, material: MaterialId) {
    let materials = FaceMaterials {
        front: Some(material),
        ..FaceMaterials::default()
    };
    model
        .set_face_materials(BodyId::Root, face, materials, &mut ModelEdit::new())
        .unwrap();
}

/// A model with one square per material, each painted with it.
fn painted_model(materials: &[(Material, Option<Source>)]) -> Model {
    let mut model = Model::new();
    for (i, (material, source)) in materials.iter().enumerate() {
        let id = add(&mut model, material.clone(), source.clone());
        let face = square(&mut model, 2.0 * i as f64);
        paint_face(&mut model, face, id);
    }
    model
}

/// Everything in `model`'s root copied to a clipboard.
fn clip_of_model(model: &Model) -> Clipboard {
    let faces: Vec<Entity> = model
        .root()
        .geometry()
        .faces()
        .map(|(f, _)| Entity::Face(f))
        .collect();
    extract(model, BodyId::Root, &faces).unwrap()
}

fn clip_of(material: Material, source: Option<Source>) -> Clipboard {
    clip_of_model(&painted_model(&[(material, source)]))
}

fn paste(target: &mut Model, clip: &Clipboard) {
    let mut undo = UndoStack::new();
    insert(
        target,
        BodyId::Root,
        clip,
        DMat4::from_translation(v(0.0, 0.0, 5.0)),
        &mut undo,
        "Paste",
    )
    .unwrap();
}

/// Import a one-face leg painted with `material` (sourced to the leg item) as a component.
fn import_leg(target: &mut Model, material: Material, leg: Source) -> DefinitionId {
    let source = painted_model(&[(material, Some(leg))]);
    let mut undo = UndoStack::new();
    import_library_item(target, &source, "Leg", &mut undo, "Import Component").unwrap()
}

fn materials_by_name(model: &Model) -> BTreeMap<String, (Material, Option<Source>)> {
    model
        .materials()
        .map(|(id, m)| {
            (
                m.name.clone(),
                (m.clone(), model.source(SourceTarget::Material(id)).cloned()),
            )
        })
        .collect()
}

/// Every material used on a face front anywhere in the model (root and definitions).
fn used(model: &Model) -> Vec<MaterialId> {
    let mut out: Vec<MaterialId> = model
        .root()
        .geometry()
        .faces()
        .filter_map(|(f, _)| model.root().face_materials(f).front)
        .collect();
    for (d, _) in model.definitions() {
        let body = model.body(BodyId::Definition(d)).unwrap();
        out.extend(
            body.geometry()
                .faces()
                .filter_map(|(f, _)| body.face_materials(f).front),
        );
    }
    out.sort();
    out.dedup();
    out
}

// ---- the rule ----

#[test]
fn the_same_blob_color_and_size_from_one_library_is_the_same_look() {
    let a = walnut(&cache_file());
    let mut b = walnut("");
    b.name = "Walnut (legs)".into();
    b.texture.as_mut().unwrap().blob = Some(TextureBlob::new(WALNUT_SHA, "textures/walnut.png"));
    // Names, local files, blob file names, items and versions don't count.
    assert!(same_library_look(
        &a,
        Some(&walnut_item()),
        &b,
        Some(&round_leg())
    ));
    assert!(same_library_look(
        &b,
        Some(&square_leg()),
        &a,
        Some(&walnut_item())
    ));
    // Equal sources are the same library too.
    assert!(same_library_look(
        &a,
        Some(&walnut_item()),
        &a,
        Some(&walnut_item())
    ));
}

#[test]
fn tiny_float_differences_are_the_same_look() {
    let a = walnut("");
    let mut b = walnut("");
    b.color[0] += 0.4 / 255.0;
    b.color[3] -= 0.4 / 255.0;
    let size = &mut b.texture.as_mut().unwrap().size;
    *size += DVec2::new(5e-7, -5e-7);
    assert!(same_library_look(
        &a,
        Some(&walnut_item()),
        &b,
        Some(&round_leg())
    ));
}

#[test]
fn anything_else_is_another_look() {
    let a = walnut("");
    let mut other_blob = walnut("");
    other_blob.texture.as_mut().unwrap().blob = Some(TextureBlob::new(PINE_SHA, "walnut.png"));
    let mut other_color = walnut("");
    other_color.color[1] += 1.0 / 255.0;
    let mut other_opacity = walnut("");
    other_opacity.color[3] = 0.5;
    let mut other_size = walnut("");
    other_size.texture.as_mut().unwrap().size = DVec2::new(1.2, 0.3 + 1e-5);
    let mut own_texture = walnut(&cache_file());
    own_texture.texture.as_mut().unwrap().blob = None;
    let mut no_texture = walnut("");
    no_texture.texture = None;
    for b in [
        other_blob,
        other_color,
        other_opacity,
        other_size,
        own_texture.clone(),
        no_texture,
    ] {
        assert!(
            !same_library_look(&a, Some(&walnut_item()), &b, Some(&round_leg())),
            "{b:?}"
        );
        assert!(
            !same_library_look(&b, Some(&round_leg()), &a, Some(&walnut_item())),
            "{b:?}"
        );
    }
    // Two of the user's own textures are never a library look, even on the same file.
    assert!(!same_library_look(
        &own_texture,
        Some(&walnut_item()),
        &own_texture,
        Some(&walnut_item())
    ));
    // Another library, or no source on either side.
    let other_library = Source::new("official", "material/wood/walnut", "1");
    assert!(!same_library_look(
        &a,
        Some(&walnut_item()),
        &a,
        Some(&other_library)
    ));
    assert!(!same_library_look(&a, None, &a, Some(&walnut_item())));
    assert!(!same_library_look(&a, Some(&walnut_item()), &a, None));
    assert!(!same_library_look(&a, None, &a, None));
}

#[test]
fn reusable_prefers_an_exact_match_then_the_lowest_id() {
    let mut model = Model::new();
    let from_leg = add(&mut model, walnut(""), Some(round_leg()));
    let library = add(&mut model, walnut(&cache_file()), Some(walnut_item()));
    // The exact match (material and source) wins over a same-look one with a lower id.
    assert_eq!(
        reusable_material(&model, &walnut(""), Some(&walnut_item())),
        Some(library)
    );
    assert_eq!(
        reusable_material(&model, &walnut(""), Some(&round_leg())),
        Some(from_leg)
    );
    // No exact match: the lowest-id same look.
    assert_eq!(
        reusable_material(&model, &walnut(""), Some(&square_leg())),
        Some(from_leg)
    );
    // Another library: nothing.
    assert_eq!(
        reusable_material(
            &model,
            &walnut(""),
            Some(&Source::new("official", "material/wood/walnut", "1"))
        ),
        None
    );
}

#[test]
fn without_a_library_texture_only_an_exact_match_is_reused() {
    let mut model = Model::new();
    let plain = Material::new("Walnut", WALNUT_COLOR);
    let sourced = add(&mut model, plain.clone(), Some(walnut_item()));
    let own = add(&mut model, plain.clone(), None);
    assert_eq!(
        reusable_material(&model, &plain, Some(&walnut_item())),
        Some(sourced)
    );
    assert_eq!(reusable_material(&model, &plain, None), Some(own));
    assert_eq!(reusable_material(&model, &plain, Some(&round_leg())), None);
    // A library texture without a source on either side: exact match only.
    let mut lone = Model::new();
    let unsourced = add(&mut lone, walnut(""), None);
    assert_eq!(reusable_material(&lone, &walnut(""), None), Some(unsourced));
    assert_eq!(
        reusable_material(&lone, &walnut(""), Some(&round_leg())),
        None
    );
    assert_eq!(reusable_material(&Model::new(), &walnut(""), None), None);
}

// ---- copies ----

#[test]
fn a_legs_walnut_pasted_onto_library_walnut_reuses_it() {
    let mut target = Model::new();
    let library = add(&mut target, walnut(""), Some(walnut_item()));
    let mut leg_walnut = walnut(&cache_file());
    leg_walnut.texture.as_mut().unwrap().blob =
        Some(TextureBlob::new(WALNUT_SHA, "textures/walnut.png"));
    paste(&mut target, &clip_of(leg_walnut, Some(round_leg())));
    assert_eq!(target.materials().count(), 1);
    // The material here keeps its own value and source; the pasted face uses it.
    assert_eq!(target.material(library), Some(&walnut("")));
    assert_eq!(
        target.source(SourceTarget::Material(library)),
        Some(&walnut_item())
    );
    assert_eq!(used(&target), vec![library]);
}

#[test]
fn library_walnut_pasted_onto_a_legs_walnut_reuses_it() {
    let mut target = Model::new();
    let leg = add(&mut target, walnut(&cache_file()), Some(round_leg()));
    paste(&mut target, &clip_of(walnut(""), Some(walnut_item())));
    assert_eq!(target.materials().count(), 1);
    assert_eq!(
        target.source(SourceTarget::Material(leg)),
        Some(&round_leg())
    );
    assert_eq!(used(&target), vec![leg]);
}

#[test]
fn two_legs_and_library_walnut_are_one_walnut() {
    let mut target = Model::new();
    import_leg(&mut target, walnut(&cache_file()), round_leg());
    import_leg(&mut target, walnut(""), square_leg());
    paste(
        &mut target,
        &clip_of(walnut(&cache_file()), Some(walnut_item())),
    );
    let got = materials_by_name(&target);
    assert_eq!(got.keys().collect::<Vec<_>>(), vec!["Walnut"], "{got:?}");
    // The first one in keeps its source.
    assert_eq!(got["Walnut"].1, Some(round_leg()));
    assert_eq!(used(&target).len(), 1);
}

#[test]
fn one_paste_holding_two_equal_looks_adds_one_material() {
    let mut renamed = walnut("");
    renamed.name = "Walnut (legs)".into();
    let source = painted_model(&[
        (walnut(&cache_file()), Some(walnut_item())),
        (renamed, Some(round_leg())),
    ]);
    let mut target = Model::new();
    add(
        &mut target,
        Material::new("Paint", [0.1, 0.2, 0.3, 1.0]),
        None,
    );
    paste(&mut target, &clip_of_model(&source));
    let got = materials_by_name(&target);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got["Walnut"], (walnut(&cache_file()), Some(walnut_item())));
}

#[test]
fn names_do_not_keep_equal_looks_apart() {
    // The user renamed the library material: copies still go to it.
    let mut target = Model::new();
    let mut tabletop = walnut("");
    tabletop.name = "Tabletop".into();
    let id = add(&mut target, tabletop.clone(), Some(walnut_item()));
    import_leg(&mut target, walnut(""), round_leg());
    assert_eq!(target.materials().count(), 1);
    assert_eq!(target.material(id), Some(&tabletop));

    // A user's own "Walnut" color takes the name: the library Walnut comes in as "Walnut 2"
    // once, and later copies of it go to "Walnut 2" (not "Walnut 3").
    let mut target = Model::new();
    add(&mut target, Material::new("Walnut", WALNUT_COLOR), None);
    import_leg(&mut target, walnut(""), round_leg());
    import_leg(&mut target, walnut(""), square_leg());
    paste(&mut target, &clip_of(walnut(""), Some(walnut_item())));
    let got = materials_by_name(&target);
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        vec!["Walnut", "Walnut 2"],
        "{got:?}"
    );
    assert_eq!(got["Walnut 2"].1, Some(round_leg()));
}

#[test]
fn another_library_or_another_look_is_another_material() {
    let mut target = Model::new();
    add(&mut target, walnut(""), Some(walnut_item()));
    let other_library = Source::new("official", "material/wood/walnut", "1");
    paste(
        &mut target,
        &clip_of(walnut(""), Some(other_library.clone())),
    );
    let mut lighter = walnut("");
    lighter.color = [0.5, 0.4, 0.3, 1.0];
    import_leg(&mut target, lighter.clone(), round_leg());
    let got = materials_by_name(&target);
    assert_eq!(got.len(), 3, "{got:?}");
    let mut walnut2 = walnut("");
    walnut2.name = "Walnut 2".into();
    assert_eq!(got["Walnut 2"], (walnut2, Some(other_library)));
    lighter.name = "Walnut 3".into();
    assert_eq!(got["Walnut 3"], (lighter, Some(round_leg())));
}

#[test]
fn materials_without_a_library_texture_keep_the_old_rule() {
    // Same color and name, no texture: a different source keeps them apart.
    let plain = Material::new("Red", [1.0, 0.0, 0.0, 1.0]);
    let mut target = Model::new();
    add(&mut target, plain.clone(), Some(walnut_item()));
    paste(&mut target, &clip_of(plain.clone(), Some(round_leg())));
    assert_eq!(target.materials().count(), 2);
    // And the same source still reuses.
    let mut target = Model::new();
    let id = add(&mut target, plain.clone(), Some(round_leg()));
    paste(&mut target, &clip_of(plain, Some(round_leg())));
    assert_eq!(target.materials().count(), 1);
    assert_eq!(used(&target), vec![id]);
}

#[test]
fn undo_of_a_paste_that_reused_changes_no_material() {
    let mut target = Model::new();
    add(&mut target, walnut(""), Some(walnut_item()));
    let before = target.clone();
    let mut undo = UndoStack::new();
    insert(
        &mut target,
        BodyId::Root,
        &clip_of(walnut(&cache_file()), Some(round_leg())),
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    )
    .unwrap();
    undo.undo(&mut target).unwrap();
    assert_eq!(target, before);
}

// ---- properties ----

#[derive(Clone, Debug)]
struct Variant {
    sha: bool,
    color: u8,
    size: u8,
    library: bool,
    item: u8,
    name: u8,
    file: bool,
    path: bool,
    blob: bool,
    sourced: bool,
}

fn variant() -> impl Strategy<Value = Variant> {
    (
        any::<bool>(),
        0u8..3,
        0u8..3,
        any::<bool>(),
        0u8..3,
        0u8..2,
        any::<bool>(),
        any::<bool>(),
        prop::bool::weighted(0.85),
        prop::bool::weighted(0.85),
    )
        .prop_map(
            |(sha, color, size, library, item, name, file, path, blob, sourced)| Variant {
                sha,
                color,
                size,
                library,
                item,
                name,
                file,
                path,
                blob,
                sourced,
            },
        )
}

/// A material and source near Walnut. color/size 0 = Walnut's, 1 = off by a hair (same look),
/// 2 = visibly different.
fn build(v: &Variant) -> (Material, Option<Source>) {
    // The user's own textures always have a file.
    let mut material = walnut(if v.path && v.blob {
        ""
    } else {
        "/tmp/walnut.png"
    });
    if v.name == 1 {
        material.name = "Black walnut".into();
    }
    let texture = material.texture.as_mut().unwrap();
    texture.blob = Some(TextureBlob::new(
        if v.sha { WALNUT_SHA } else { PINE_SHA },
        if v.file { "walnut.png" } else { "t/walnut.png" },
    ));
    match v.size {
        1 => texture.size += DVec2::new(1e-8, 0.0),
        2 => texture.size = DVec2::new(0.9, 0.3),
        _ => {}
    }
    if !v.blob {
        texture.blob = None;
    }
    match v.color {
        1 => material.color[2] += 1e-4,
        2 => material.color[2] = 0.5,
        _ => {}
    }
    let library = if v.library { "test" } else { "official" };
    let item = ["material/wood/walnut", "component/legs/round", "stock/oak"][v.item as usize];
    let source = v.sourced.then(|| Source::new(library, item, "1"));
    (material, source)
}

/// The rule, written out from the spec.
fn expected_same(a: &Variant, b: &Variant) -> bool {
    let (ma, sa) = build(a);
    let (mb, sb) = build(b);
    let exact = {
        let strip = |m: &Material| {
            let mut m = m.clone();
            if let Some(t) = m.texture.as_mut().filter(|t| t.blob.is_some()) {
                t.path.clear();
            }
            m
        };
        strip(&ma) == strip(&mb) && sa == sb
    };
    let look = a.blob
        && b.blob
        && a.sourced
        && b.sourced
        && a.sha == b.sha
        && a.library == b.library
        && (a.color == 2) == (b.color == 2)
        && (a.size == 2) == (b.size == 2);
    exact || look
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn same_library_look_is_symmetric_and_follows_the_rule(a in variant(), b in variant()) {
        let (ma, sa) = build(&a);
        let (mb, sb) = build(&b);
        let ab = same_library_look(&ma, sa.as_ref(), &mb, sb.as_ref());
        let ba = same_library_look(&mb, sb.as_ref(), &ma, sa.as_ref());
        prop_assert_eq!(ab, ba);
        let look = a.blob && b.blob && a.sourced && b.sourced && a.sha == b.sha
            && a.library == b.library
            && (a.color == 2) == (b.color == 2)
            && (a.size == 2) == (b.size == 2);
        prop_assert_eq!(ab, look);
    }

    #[test]
    fn a_paste_adds_a_material_only_when_nothing_is_reusable(
        here in prop::collection::vec(variant(), 0..4),
        pasted in variant(),
    ) {
        let mut target = Model::new();
        for v in &here {
            let (m, s) = build(v);
            add(&mut target, m, s);
        }
        let before = target.clone();
        let (m, s) = build(&pasted);
        let expect_reuse = here.iter().any(|v| expected_same(v, &pasted));
        let found = reusable_material(&target, &m, s.as_ref());
        prop_assert_eq!(found.is_some(), expect_reuse);

        paste(&mut target, &clip_of(m.clone(), s.clone()));
        let count = target.materials().count();
        if let Some(id) = found {
            prop_assert_eq!(count, before.materials().count());
            prop_assert_eq!(used(&target), vec![id]);
            // Every existing material is unchanged, sources included.
            for (id, material) in before.materials() {
                prop_assert_eq!(target.material(id), Some(material));
                prop_assert_eq!(
                    target.source(SourceTarget::Material(id)),
                    before.source(SourceTarget::Material(id))
                );
            }
        } else {
            prop_assert_eq!(count, before.materials().count() + 1);
        }

        // Pasting the same library material again never adds another one, even when the
        // first copy had to take a new name. (Other materials still match by name too.)
        if found.is_some() || (pasted.blob && pasted.sourced) {
            paste(&mut target, &clip_of(m, s));
            prop_assert_eq!(target.materials().count(), count);
        }
    }
}
