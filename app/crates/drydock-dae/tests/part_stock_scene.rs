// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Parts made from a stock item are drawn in its material
//! (`docs/specs/m14-part-stock-material.md`): `kernel_scene` and `kernel_scene_editing`.

use drydock_dae::{FlatScene, RestView, kernel_scene, kernel_scene_editing};
use drydock_kernel::board::{BoardParams, PanelParams, PartParams};
use drydock_kernel::editpath::EditPath;
use drydock_kernel::model::{
    BodyId, DefinitionInfo, Instance, InstanceId, Material, MaterialId, Model, ModelEdit, Texture,
};
use drydock_kernel::stock_items::{StockId, StockItem};
use glam::{DMat4, DVec2, DVec3};

struct World {
    model: Model,
    birch: MaterialId,
    oak_item: StockId,
    ply_item: StockId,
}

fn textured(model: &mut Model, name: &str, path: &str) -> MaterialId {
    let mut m = Material::new(name, [0.6, 0.5, 0.3, 1.0]);
    m.texture = Some(Texture::new(path, DVec2::new(0.3, 0.3)));
    model.add_material(m, &mut ModelEdit::new())
}

/// An Oak 1x4 board item and a Birch ply sheet item, each with a textured material.
fn world() -> World {
    let mut model = Model::new();
    let oak = textured(&mut model, "Oak", "oak.png");
    let birch = textured(&mut model, "Birch", "birch.png");
    let mut e = ModelEdit::new();
    let mut item = StockItem::board("Oak 1x4", 0.019, 0.089);
    item.material = Some(oak);
    let oak_item = model.add_stock_item(item, &mut e).unwrap();
    let mut item = StockItem::sheet("Birch ply", 0.018, 2.4384, 1.2192);
    item.material = Some(birch);
    let ply_item = model.add_stock_item(item, &mut e).unwrap();
    World {
        model,
        birch,
        oak_item,
        ply_item,
    }
}

fn board_in(model: &mut Model, body: BodyId, stock: StockId) -> InstanceId {
    model
        .add_board(
            body,
            &BoardParams::new(stock, 0.6).into(),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap()
}

fn panel_in(model: &mut Model, body: BodyId, stock: StockId) -> InstanceId {
    let params: PartParams = PanelParams::new(stock, 0.5, 0.4).into();
    model
        .add_board(body, &params, DMat4::IDENTITY, &mut ModelEdit::new())
        .unwrap()
}

/// The names of the scene materials of the batches, in batch order (`None`: default).
fn batch_names(scene: &FlatScene) -> Vec<Option<String>> {
    scene
        .batches
        .iter()
        .map(|b| b.material.map(|i| scene.materials[i].name.clone()))
        .collect()
}

fn batch_of<'a>(scene: &'a FlatScene, name: &str) -> &'a drydock_dae::Batch {
    scene
        .batches
        .iter()
        .find(|b| b.material.is_some_and(|i| scene.materials[i].name == name))
        .unwrap_or_else(|| panic!("no batch for {name}: {:?}", batch_names(scene)))
}

#[test]
fn a_board_without_a_stock_item_draws_in_the_default_material() {
    let mut w = world();
    // A stock item with no material, and one with none made at all.
    let bare = w
        .model
        .add_stock_item(
            StockItem::board("Bare", 0.019, 0.089),
            &mut ModelEdit::new(),
        )
        .unwrap();
    board_in(&mut w.model, BodyId::Root, bare);
    let scene = kernel_scene(&w.model);
    assert_eq!(batch_names(&scene), vec![None]);
}

#[test]
fn a_board_of_an_oak_item_lands_in_oaks_batch_with_its_texture() {
    let mut w = world();
    board_in(&mut w.model, BodyId::Root, w.oak_item);
    let scene = kernel_scene(&w.model);

    assert_eq!(batch_names(&scene), vec![Some("Oak".to_string())]);
    let batch = batch_of(&scene, "Oak");
    assert!(batch.indices.len() >= 3 * 12, "all six faces of the box");
    let material = &scene.materials[batch.material.unwrap()];
    assert!(
        material.texture.is_some(),
        "Oak's texture reaches the scene"
    );
}

#[test]
fn a_panel_of_a_sheet_item_lands_in_its_material_batch() {
    let mut w = world();
    board_in(&mut w.model, BodyId::Root, w.oak_item);
    panel_in(&mut w.model, BodyId::Root, w.ply_item);
    let scene = kernel_scene(&w.model);

    let mut names = batch_names(&scene);
    names.sort();
    assert_eq!(
        names,
        vec![Some("Birch".to_string()), Some("Oak".to_string())]
    );
}

#[test]
fn an_instances_own_material_beats_the_stock_material() {
    let mut w = world();
    let id = board_in(&mut w.model, BodyId::Root, w.oak_item);
    let mut instance: Instance = w
        .model
        .body(BodyId::Root)
        .unwrap()
        .instance(id)
        .unwrap()
        .clone();
    instance.material = Some(w.birch);
    w.model
        .set_instance(BodyId::Root, id, instance, &mut ModelEdit::new())
        .unwrap();
    let scene = kernel_scene(&w.model);
    assert_eq!(batch_names(&scene), vec![Some("Birch".to_string())]);
}

#[test]
fn a_board_inside_a_group_keeps_its_stock_material_over_the_groups() {
    let mut w = world();
    let group = w.model.add_definition(
        DefinitionInfo {
            name: "Group".to_string(),
            group: true,
        },
        &mut ModelEdit::new(),
    );
    board_in(&mut w.model, BodyId::Definition(group), w.oak_item);
    let plain = w
        .model
        .add_stock_item(
            StockItem::board("Bare", 0.019, 0.089),
            &mut ModelEdit::new(),
        )
        .unwrap();
    // A second board with a different length, so it has its own definition.
    w.model
        .add_board(
            BodyId::Definition(group),
            &BoardParams::new(plain, 0.4).into(),
            DMat4::from_translation(DVec3::new(0.0, 0.3, 0.0)),
            &mut ModelEdit::new(),
        )
        .unwrap();
    w.model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: group,
                transform: DMat4::IDENTITY,
                name: String::new(),
                material: Some(w.birch),
            },
            &mut ModelEdit::new(),
        )
        .unwrap();
    let scene = kernel_scene(&w.model);

    let mut names = batch_names(&scene);
    names.sort();
    assert_eq!(
        names,
        vec![Some("Birch".to_string()), Some("Oak".to_string())]
    );
    // The Oak batch holds one box, the Birch batch (the group's material) the other.
    assert_eq!(
        batch_of(&scene, "Oak").indices.len(),
        batch_of(&scene, "Birch").indices.len()
    );
}

#[test]
fn changing_the_stock_items_material_moves_its_boards_to_another_batch() {
    let mut w = world();
    board_in(&mut w.model, BodyId::Root, w.oak_item);
    assert_eq!(
        batch_names(&kernel_scene(&w.model)),
        vec![Some("Oak".to_string())]
    );

    let mut item = w.model.stock_item(w.oak_item).unwrap().clone();
    item.material = Some(w.birch);
    w.model
        .set_stock_item(w.oak_item, item.clone(), &mut ModelEdit::new())
        .unwrap();
    assert_eq!(
        batch_names(&kernel_scene(&w.model)),
        vec![Some("Birch".to_string())]
    );

    item.material = None;
    w.model
        .set_stock_item(w.oak_item, item, &mut ModelEdit::new())
        .unwrap();
    assert_eq!(batch_names(&kernel_scene(&w.model)), vec![None]);
}

#[test]
fn the_edit_view_draws_stock_materials_too() {
    // Editing a group that holds an Oak board, and editing the board itself: the part keeps
    // Oak in every rest view.
    let mut w = world();
    let group = w.model.add_definition(
        DefinitionInfo {
            name: "Group".to_string(),
            group: true,
        },
        &mut ModelEdit::new(),
    );
    board_in(&mut w.model, BodyId::Definition(group), w.oak_item);
    let outer = w
        .model
        .add_instance(
            BodyId::Root,
            Instance {
                definition: group,
                transform: DMat4::IDENTITY,
                name: String::new(),
                material: None,
            },
            &mut ModelEdit::new(),
        )
        .unwrap();
    let path = EditPath { steps: vec![outer] };
    let scene = kernel_scene_editing(&w.model, &path, RestView::Normal);
    assert_eq!(batch_names(&scene), vec![Some("Oak".to_string())]);
}
