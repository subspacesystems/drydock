// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-source, part 2: materials and stock from the library, and the editor calls that
//! put them into a model with their `source`. Against the fake server from `drydock-library`.
//! See docs/specs/m14-library-source.md.

mod library_common;

use std::fs;

use drydock::editor::Editor;
use drydock::input::EditKey;
use drydock_kernel::format;
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::Unit;
use drydock_library::{BlobHash, Kind};
use glam::{DVec2, DVec3};
use library_common::*;

fn oak_source(version: &str) -> Source {
    Source::new("official", OAK, version)
}

fn plain(name: &str) -> Material {
    Material::new(name, [0.1, 0.2, 0.3, 1.0])
}

// ---- reading a material ----

#[test]
fn a_material_item_gives_color_texture_and_source() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    assert_eq!(got.material.name, "White oak");
    assert_eq!(got.material.color, [0.75, 0.5, 0.25, 1.0]);
    assert_eq!(got.material.stock, Stock::Board);
    assert_eq!(got.source, oak_source("2"));
    assert_eq!(got.species.as_deref(), Some("Quercus alba"));
    assert_eq!(got.cut.as_deref(), Some("quarter"));
    assert_eq!(got.finish.as_deref(), Some("oil"));

    // The texture is a file named by its hash under the files folder, holding the blob's bytes.
    let texture = got.material.texture.expect("texture");
    assert_eq!(texture.size, DVec2::new(0.6, 0.3));
    let expected = w
        .files
        .join("textures")
        .join(format!("{}.png", BlobHash::of(&w.oak_png)));
    assert_eq!(std::path::PathBuf::from(&texture.path), expected);
    assert_eq!(fs::read(&expected).unwrap(), w.oak_png);
}

#[test]
fn an_older_version_gives_its_own_attributes() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.at(Kind::Material, OAK, 1))
        .unwrap();
    assert_eq!(got.material.color, [0.7, 0.55, 0.4, 1.0]);
    assert_eq!(got.material.texture.unwrap().size, DVec2::new(0.5, 0.25));
    assert_eq!(got.source, oak_source("1"));
    assert_eq!(got.species, None);
    assert_eq!(got.cut, None);
    assert_eq!(got.finish, None);
}

#[test]
fn a_material_without_a_texture_has_none_and_a_null_counts_as_absent() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, RED))
        .unwrap();
    assert_eq!(got.material.name, "Red paint");
    assert_eq!(got.material.color, [1.0, 0.0, 0.0, 0.5]);
    assert!(got.material.texture.is_none());
    assert!(!w.files.join("textures").exists(), "no texture, no file");
}

#[test]
fn fetching_a_texture_twice_writes_one_file() {
    let w = world();
    let entry = w.entry(Kind::Material, OAK);
    let a = w.source.fetch_material(&entry).unwrap();
    let b = w.source.fetch_material(&entry).unwrap();
    assert_eq!(a.material.texture, b.material.texture);
    // Version 1 and 2 use the same image: still one file.
    w.source
        .fetch_material(&w.at(Kind::Material, OAK, 1))
        .unwrap();
    assert_eq!(fs::read_dir(w.files.join("textures")).unwrap().count(), 1);
}

#[test]
fn bad_materials_are_refused_with_a_line_naming_the_item() {
    let w = world();
    let cases = [
        (BAD_COLOR, "Bad color"),
        (NO_SIZE, "No size"),
        (SIZE_ONLY, "Size only"),
        (BIG_MAT, "Big texture"),
        (BMP, "Bitmap texture"),
    ];
    for (item, title) in cases {
        let error = w
            .source
            .fetch_material(&w.entry(Kind::Material, item))
            .unwrap_err();
        assert!(error.contains(title), "{item}: {error}");
        assert!(!error.contains('\n'), "{item}: {error}");
    }
    // The oversize texture was not kept.
    assert!(
        !w.files.join("textures").exists()
            || fs::read_dir(w.files.join("textures")).unwrap().count() == 0
    );
}

#[test]
fn a_stock_item_is_not_a_material_and_the_other_way_round() {
    let w = world();
    let mut as_material = w.entry(Kind::Stock, SPF);
    as_material.kind = Kind::Material;
    let error = w.source.fetch_material(&as_material).unwrap_err();
    assert!(error.contains("2×4 SPF"), "{error}");
    let mut as_stock = w.entry(Kind::Material, OAK);
    as_stock.kind = Kind::Stock;
    assert!(w.source.fetch_stock(&as_stock).is_err());
}

#[test]
fn material_fetch_works_offline_after_the_first_time() {
    let w = world();
    let entry = w.entry(Kind::Material, OAK);
    let first = w.source.fetch_material(&entry).unwrap();
    w.server.set_offline(true);
    w.server.clear_requests();
    assert_eq!(w.source.fetch_material(&entry).unwrap(), first);
    assert!(w.server.urls().is_empty());
}

// ---- adding a material to the model ----

#[test]
fn add_library_material_adds_it_with_its_source_in_one_step() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let id = editor
        .add_library_material(&mut model, got.material.clone(), got.source.clone())
        .unwrap();
    assert_eq!(model.material(id).unwrap(), &got.material);
    assert_eq!(
        model.source(SourceTarget::Material(id)),
        Some(&oak_source("2"))
    );
    assert_eq!(editor.material(), Some(id));
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(
        editor.undo_stack().undo_label(),
        Some("Add Library Material")
    );

    editor.key(EditKey::Undo, &mut model);
    assert_eq!(model, Model::new());
    editor.key(EditKey::Redo, &mut model);
    assert_eq!(
        model.source(SourceTarget::Material(id)),
        Some(&oak_source("2"))
    );
}

#[test]
fn adding_the_same_item_and_version_again_reuses_the_material() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let first = editor
        .add_library_material(&mut model, got.material.clone(), got.source.clone())
        .unwrap();
    editor.set_material(None);
    let again = editor
        .add_library_material(&mut model, got.material.clone(), got.source.clone())
        .unwrap();
    assert_eq!(again, first);
    assert_eq!(model.materials().count(), 1);
    assert_eq!(editor.undo_stack().undo_count(), 1, "no new step");
    assert_eq!(editor.material(), Some(first), "it is made current again");
}

#[test]
fn a_reused_material_is_the_one_in_the_model_even_if_it_was_edited() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let id = editor
        .add_library_material(&mut model, got.material.clone(), got.source.clone())
        .unwrap();
    let mut edited = got.material.clone();
    edited.color = [0.0, 0.0, 0.0, 1.0];
    assert!(editor.edit_material(&mut model, id, edited.clone()));
    let again = editor
        .add_library_material(&mut model, got.material.clone(), got.source.clone())
        .unwrap();
    assert_eq!(again, id);
    assert_eq!(model.material(id).unwrap().color, [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn another_version_is_another_material_with_a_unique_name() {
    let w = world();
    let v1 = w
        .source
        .fetch_material(&w.at(Kind::Material, OAK, 1))
        .unwrap();
    let v2 = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let a = editor
        .add_library_material(&mut model, v1.material, v1.source)
        .unwrap();
    let b = editor
        .add_library_material(&mut model, v2.material, v2.source)
        .unwrap();
    assert_ne!(a, b);
    assert_eq!(model.material(a).unwrap().name, "White oak");
    assert_eq!(model.material(b).unwrap().name, "White oak 2");
    assert_eq!(
        model.source(SourceTarget::Material(a)),
        Some(&oak_source("1"))
    );
    assert_eq!(
        model.source(SourceTarget::Material(b)),
        Some(&oak_source("2"))
    );
}

#[test]
fn a_users_own_material_of_the_same_name_is_not_reused() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let own = editor
        .create_material(&mut model, plain("White oak"))
        .unwrap();
    let id = editor
        .add_library_material(&mut model, got.material, got.source)
        .unwrap();
    assert_ne!(id, own);
    assert_eq!(model.material(id).unwrap().name, "White oak 2");
    assert_eq!(model.source(SourceTarget::Material(own)), None);
}

#[test]
fn a_bad_source_or_material_is_refused_and_nothing_changes() {
    let mut editor = Editor::new();
    let mut model = Model::new();
    let error = editor
        .add_library_material(&mut model, plain("x"), Source::new("", OAK, "1"))
        .unwrap_err();
    assert!(!error.is_empty());
    assert_eq!(editor.message(), Some(error.as_str()));
    let mut bad = plain("x");
    bad.color = [2.0, 0.0, 0.0, 1.0];
    assert!(
        editor
            .add_library_material(&mut model, bad, oak_source("1"))
            .is_err()
    );
    assert_eq!(model, Model::new());
    assert_eq!(editor.undo_stack().undo_count(), 0);
}

// ---- applying to the selection ----

struct Scene {
    model: Model,
    editor: Editor,
    faces: Vec<drydock_kernel::topology::FaceId>,
}

fn scene() -> Scene {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    for x0 in [1.0, 3.0] {
        let p = [
            DVec3::new(x0, 0.0, 0.0),
            DVec3::new(x0 + 1.0, 0.0, 0.0),
            DVec3::new(x0 + 1.0, 1.0, 0.0),
            DVec3::new(x0, 1.0, 0.0),
        ];
        let segments: Vec<(DVec3, DVec3)> = (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect();
        let mut t = Target {
            model: &mut model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut t, &segments, "Draw").expect("draw");
    }
    let faces: Vec<_> = model.root().geometry().faces().map(|(id, _)| id).collect();
    assert_eq!(faces.len(), 2);
    Scene {
        model,
        editor: Editor::new(),
        faces,
    }
}

#[test]
fn applying_adds_the_material_and_paints_the_selection_front() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut s = scene();
    s.editor.select(vec![Entity::Face(s.faces[0])]);
    let id = s
        .editor
        .apply_library_material(&mut s.model, got.material.clone(), got.source.clone())
        .unwrap();
    assert_eq!(s.model.root().face_materials(s.faces[0]).front, Some(id));
    assert_eq!(s.model.root().face_materials(s.faces[0]).back, None);
    assert_eq!(s.model.root().face_materials(s.faces[1]).front, None);
    assert_eq!(s.editor.selection(), &[Entity::Face(s.faces[0])]);
    assert_eq!(s.editor.material(), Some(id));
    assert_eq!(
        s.model.source(SourceTarget::Material(id)),
        Some(&oak_source("2"))
    );
    assert_eq!(s.editor.undo_stack().undo_label(), Some("Paint"));
    assert_eq!(s.editor.undo_stack().undo_count(), 2, "add, then paint");
}

#[test]
fn applying_again_to_another_selection_reuses_the_material() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut s = scene();
    s.editor.select(vec![Entity::Face(s.faces[0])]);
    let id = s
        .editor
        .apply_library_material(&mut s.model, got.material.clone(), got.source.clone())
        .unwrap();
    s.editor.select(vec![Entity::Face(s.faces[1])]);
    let again = s
        .editor
        .apply_library_material(&mut s.model, got.material, got.source)
        .unwrap();
    assert_eq!(again, id);
    assert_eq!(s.model.materials().count(), 1);
    assert_eq!(s.model.root().face_materials(s.faces[1]).front, Some(id));
    assert_eq!(s.model.root().face_materials(s.faces[0]).front, Some(id));
}

#[test]
fn applying_with_nothing_selected_still_adds_the_material() {
    let w = world();
    let got = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let mut s = scene();
    s.editor.select(vec![]);
    let id = s
        .editor
        .apply_library_material(&mut s.model, got.material, got.source)
        .unwrap();
    assert!(s.model.material(id).is_some());
    assert_eq!(s.editor.material(), Some(id));
    assert_eq!(
        s.editor.undo_stack().undo_label(),
        Some("Add Library Material")
    );
    assert!(
        s.faces
            .iter()
            .all(|f| s.model.root().face_materials(*f).front.is_none())
    );
}

// ---- stock ----

#[test]
fn a_lumber_item_becomes_a_board_stock_item() {
    let w = world();
    let item = w.source.fetch_stock(&w.entry(Kind::Stock, SPF)).unwrap();
    assert_eq!(item.name, "2×4 SPF");
    assert_eq!(item.nominal, "2x4 kiln dried");
    assert_eq!(item.thickness, 0.0381);
    assert_eq!(
        item.kind,
        StockKind::Board {
            width: 0.0889,
            lengths: vec![2.4384, 3.048]
        }
    );
    assert_eq!(item.grain, Grain::Length);
    assert_eq!(item.material, None, "default_material is not followed here");
    assert_eq!(item.source, Some(Source::new("official", SPF, "2")));
    assert!(stock_item_is_good(&item));
}

#[test]
fn a_sheet_item_becomes_a_sheet_stock_item_and_grain_maps() {
    let w = world();
    let ply = w.source.fetch_stock(&w.entry(Kind::Stock, PLY)).unwrap();
    assert_eq!(
        ply.kind,
        StockKind::Sheet {
            length: 2.4384,
            width: 1.2192
        }
    );
    assert_eq!(ply.thickness, 0.0183);
    assert_eq!(ply.nominal, "3/4 plywood");
    assert_eq!(ply.grain, Grain::Length);
    let mdf = w.source.fetch_stock(&w.entry(Kind::Stock, MDF)).unwrap();
    assert_eq!(mdf.grain, Grain::None);
    let old = w.source.fetch_stock(&w.at(Kind::Stock, SPF, 1)).unwrap();
    assert_eq!(old.nominal, "2x4");
    assert_eq!(old.source, Some(Source::new("official", SPF, "1")));
}

#[test]
fn bad_stock_items_are_refused() {
    let w = world();
    for (item, title) in [
        (BOTH, "Both sizes"),
        (BAD_GRAIN, "Bad grain"),
        (NO_LENGTHS, "No lengths"),
    ] {
        let error = w
            .source
            .fetch_stock(&w.entry(Kind::Stock, item))
            .unwrap_err();
        assert!(error.contains(title), "{item}: {error}");
        assert!(!error.contains('\n'));
    }
}

#[test]
fn add_library_stock_adds_once_per_item_and_version() {
    let w = world();
    let item = w.source.fetch_stock(&w.entry(Kind::Stock, SPF)).unwrap();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let id = editor.add_library_stock(&mut model, item.clone()).unwrap();
    assert_eq!(model.stock_item(id), Some(&item));
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Add Stock"));

    let again = editor.add_library_stock(&mut model, item.clone()).unwrap();
    assert_eq!(again, id);
    assert_eq!(model.stock_items().count(), 1);
    assert_eq!(editor.undo_stack().undo_count(), 1);

    // An older version is another stock item.
    let old = w.source.fetch_stock(&w.at(Kind::Stock, SPF, 1)).unwrap();
    let other = editor.add_library_stock(&mut model, old).unwrap();
    assert_ne!(other, id);
    assert_eq!(model.stock_items().count(), 2);

    editor.key(EditKey::Undo, &mut model);
    assert_eq!(model.stock_items().count(), 1);
}

#[test]
fn a_stock_item_without_a_good_source_is_refused() {
    let w = world();
    let mut item = w.source.fetch_stock(&w.entry(Kind::Stock, PLY)).unwrap();
    let mut editor = Editor::new();
    let mut model = Model::new();
    item.source = None;
    assert!(editor.add_library_stock(&mut model, item.clone()).is_err());
    item.source = Some(Source::new("", PLY, "1"));
    assert!(editor.add_library_stock(&mut model, item.clone()).is_err());
    item.source = Some(Source::new("official", PLY, "1"));
    item.thickness = -1.0;
    assert!(editor.add_library_stock(&mut model, item).is_err());
    assert_eq!(model, Model::new());
    assert_eq!(editor.undo_stack().undo_count(), 0);
    assert!(editor.message().is_some());
}

// ---- the saved file ----

#[test]
fn a_model_with_library_things_saves_and_reloads_without_the_library() {
    let w = world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let oak = w
        .source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    editor
        .add_library_material(&mut model, oak.material, oak.source)
        .unwrap();
    let spf = w.source.fetch_stock(&w.entry(Kind::Stock, SPF)).unwrap();
    let ply = w.source.fetch_stock(&w.entry(Kind::Stock, PLY)).unwrap();
    editor.add_library_stock(&mut model, spf).unwrap();
    editor.add_library_stock(&mut model, ply).unwrap();

    let text = format::to_text(&model).unwrap();
    assert!(
        text.lines().any(|l| l.starts_with("source material ")
            && l.ends_with(&format!("\"official\" \"{OAK}\" \"2\""))),
        "{text}"
    );
    w.server.set_offline(true);
    let back = format::from_text(&text).unwrap();
    // The library texture comes back as its blob reference without this computer's file
    // (docs/specs/m14-library-texture-ref.md); everything else is unchanged.
    let mut expected = model.clone();
    let oak_id = expected
        .materials()
        .find(|(_, m)| m.texture.is_some())
        .map(|(id, _)| id)
        .unwrap();
    let from = expected.material(oak_id).unwrap().clone();
    let mut to = from.clone();
    to.texture.as_mut().unwrap().path = String::new();
    expected
        .apply(&ModelRecord::SetMaterial {
            id: oak_id,
            from,
            to,
        })
        .unwrap();
    assert_eq!(back, expected);
    assert_eq!(
        back.stock_items()
            .filter(|(_, s)| s.source.is_some())
            .count(),
        2
    );
}
