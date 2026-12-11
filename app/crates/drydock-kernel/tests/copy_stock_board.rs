// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Copies keep "made from" (bringing or matching the stock item) and board and panel values,
//! end cuts included (`docs/specs/m14-copy-stock-board.md`).

use std::collections::BTreeMap;

use drydock_kernel::board::*;
use drydock_kernel::copy::{CopyError, copy_selection, extract, import_component, insert};
use drydock_kernel::cutlist::{Scope, cut_list};
use drydock_kernel::format::{from_text, to_text};
use drydock_kernel::meta::Source;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec3};
use proptest::prelude::*;

const T: f64 = 0.0381;
const W: f64 = 0.0889;
const OAK: [f32; 4] = [0.7, 0.5, 0.3, 1.0];
const RED_OAK: [f32; 4] = [0.8, 0.4, 0.3, 1.0];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn translate(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v(x, y, z))
}

fn src(item: &str) -> Source {
    Source::new("official", item, "2")
}

/// A unit cube at the origin of `body` (normals out); returns its six faces.
fn cube_in(model: &mut Model, body: BodyId) -> Vec<FaceId> {
    let mut points = Vec::new();
    for z in [0.0, 1.0] {
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            points.push(v(x, y, z));
        }
    }
    let faces: [&[usize]; 6] = [
        &[0, 3, 2, 1],
        &[4, 5, 6, 7],
        &[0, 1, 5, 4],
        &[2, 3, 7, 6],
        &[1, 2, 6, 5],
        &[3, 0, 4, 7],
    ];
    let mut edit = ModelEdit::new();
    model
        .edit_geometry(body, &mut edit, |ctx, log| {
            let vs: Vec<VertexId> = points.iter().map(|&p| ctx.insert_vertex(p, log)).collect();
            let mut edges: BTreeMap<(usize, usize), EdgeId> = BTreeMap::new();
            let mut out = Vec::new();
            for face in faces {
                let mut uses = Vec::new();
                for i in 0..face.len() {
                    let (a, b) = (face[i], face[(i + 1) % face.len()]);
                    let key = (a.min(b), a.max(b));
                    let e = *edges
                        .entry(key)
                        .or_insert_with(|| ctx.insert_edge(vs[key.0], vs[key.1], log).unwrap());
                    uses.push(if a < b {
                        EdgeUse::forward(e)
                    } else {
                        EdgeUse::backward(e)
                    });
                }
                let face = Face {
                    outer: Loop { uses },
                    inner: vec![],
                };
                out.push(ctx.insert_face(face, log).unwrap());
            }
            out
        })
        .unwrap()
}

/// A unit cube definition; returns it and its faces.
fn cube_definition(model: &mut Model, name: &str, group: bool) -> (DefinitionId, Vec<FaceId>) {
    let d = model.add_definition(
        DefinitionInfo {
            name: name.into(),
            group,
        },
        &mut ModelEdit::new(),
    );
    let faces = cube_in(model, BodyId::Definition(d));
    (d, faces)
}

fn place(model: &mut Model, body: BodyId, d: DefinitionId, m: DMat4) -> InstanceId {
    model
        .add_instance(
            body,
            Instance {
                definition: d,
                transform: m,
                name: String::new(),
                material: None,
            },
            &mut ModelEdit::new(),
        )
        .unwrap()
}

fn made_from(model: &mut Model, d: DefinitionId, stock: StockId) {
    model
        .set_made_from(d, Some(stock), &mut ModelEdit::new())
        .unwrap();
}

fn add_item(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

fn add_material(model: &mut Model, name: &str, color: [f32; 4]) -> MaterialId {
    model.add_material(Material::new(name, color), &mut ModelEdit::new())
}

/// A ripped, planed board of `stock` with a miter at end 0 and a miter and bevel at end 1.
fn mitered(stock: StockId) -> PartParams {
    let mut p = BoardParams::new(stock, 0.9);
    p.rip = Some(0.06);
    p.planed = Some(0.03);
    p.ends = [EndCut::new(45.0, 0.0), EndCut::new(-30.0, 15.0)];
    p.into()
}

/// The same values made from another stock item.
fn restocked(params: &PartParams, stock: StockId) -> PartParams {
    let mut params = params.clone();
    match &mut params {
        PartParams::Board(b) => b.stock = stock,
        PartParams::Panel(p) => p.stock = stock,
    }
    params
}

/// The 2x4 item of `shop`, for a model whose oak material is `oak`.
fn spf_item(oak: Option<MaterialId>) -> StockItem {
    let mut item = StockItem::board("2x4 SPF", T, W);
    item.nominal = "2x4".into();
    item.material = oak;
    item.source = Some(src("spf-2x4"));
    item.kind = StockKind::Board {
        width: W,
        lengths: vec![2.4384, 3.048],
    };
    item
}

fn ply_item() -> StockItem {
    let mut item = StockItem::sheet("Birch ply", 0.018, 2.4384, 1.2192);
    item.grain = Grain::Width;
    item
}

fn poplar_item() -> StockItem {
    StockItem::board("Poplar 1x6", 0.019, 0.14)
}

struct Shop {
    model: Model,
    spf: StockId,
    ply: StockId,
    rail_params: PartParams,
    rail_def: DefinitionId,
    rail: InstanceId,
    shelf_params: PartParams,
    shelf_def: DefinitionId,
    shelf: InstanceId,
    leg_def: DefinitionId,
    leg_faces: Vec<FaceId>,
    leg: InstanceId,
}

/// A model with an unused poplar item (id 0), a 2x4 item with the unpainted material Oak and a
/// source, and a birch plywood sheet; in the root a mitered board "rail", a panel "shelf" and
/// a freeform cube "Leg" made from the 2x4.
fn shop() -> Shop {
    let mut model = Model::new();
    let oak = add_material(&mut model, "Oak", OAK);
    add_item(&mut model, poplar_item());
    let spf = add_item(&mut model, spf_item(Some(oak)));
    let ply = add_item(&mut model, ply_item());
    let mut e = ModelEdit::new();
    let rail_params = mitered(spf);
    let rail = model
        .add_board(BodyId::Root, &rail_params, DMat4::IDENTITY, &mut e)
        .unwrap();
    let shelf_params: PartParams = PanelParams::new(ply, 0.6, 0.3).into();
    let shelf = model
        .add_board(
            BodyId::Root,
            &shelf_params,
            translate(0.0, 0.5, 0.0),
            &mut e,
        )
        .unwrap();
    let (leg_def, leg_faces) = cube_definition(&mut model, "Leg", false);
    made_from(&mut model, leg_def, spf);
    let leg = place(&mut model, BodyId::Root, leg_def, translate(2.0, 0.0, 0.0));
    let rail_def = model.root().instance(rail).unwrap().definition;
    let shelf_def = model.root().instance(shelf).unwrap().definition;
    Shop {
        model,
        spf,
        ply,
        rail_params,
        rail_def,
        rail,
        shelf_params,
        shelf_def,
        shelf,
        leg_def,
        leg_faces,
        leg,
    }
}

fn all_three(shop: &Shop) -> Vec<Entity> {
    vec![
        Entity::Instance(shop.rail),
        Entity::Instance(shop.shelf),
        Entity::Instance(shop.leg),
    ]
}

/// A stock item as another model would hold it: the item without its material id, and the
/// material's name.
fn view(model: &Model, id: StockId) -> (StockItem, Option<String>) {
    let mut item = model.stock_item(id).unwrap().clone();
    let material = item
        .material
        .take()
        .map(|m| model.material(m).unwrap().name.clone());
    (item, material)
}

fn made_from_view(model: &Model, d: DefinitionId) -> Option<(StockItem, Option<String>)> {
    model.made_from(d).map(|s| view(model, s))
}

fn def_named(model: &Model, name: &str) -> DefinitionId {
    let found: Vec<DefinitionId> = model
        .definitions()
        .filter(|(_, info)| info.name == name)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(found.len(), 1, "definitions named {name}: {found:?}");
    found[0]
}

fn def_of(model: &Model, body: BodyId, entity: Entity) -> DefinitionId {
    let Entity::Instance(i) = entity else {
        panic!("{entity:?}")
    };
    model.body(body).unwrap().instance(i).unwrap().definition
}

fn stock_names(model: &Model) -> Vec<String> {
    let mut names: Vec<String> = model.stock_items().map(|(_, i)| i.name.clone()).collect();
    names.sort();
    names
}

fn sorted_positions(model: &Model, d: DefinitionId) -> Vec<[i64; 3]> {
    let body = model.body(BodyId::Definition(d)).unwrap();
    let mut out: Vec<[i64; 3]> = body
        .geometry()
        .vertices()
        .map(|(_, v)| {
            let p = (v.position * 1e9).round();
            [p.x as i64, p.y as i64, p.z as i64]
        })
        .collect();
    out.sort();
    out
}

fn paste(target: &mut Model, clip: &drydock_kernel::copy::Clipboard) -> Vec<Entity> {
    insert(
        target,
        BodyId::Root,
        clip,
        DMat4::IDENTITY,
        &mut UndoStack::new(),
        "Paste",
    )
    .unwrap()
}

/// The rail, shelf and leg of `shop` are in `target` under their names, made from items
/// equal to the shop's (materials by name), with the shop's values on their own stock items.
fn assert_shop_parts(target: &Model, shop: &Shop) {
    let rail = def_named(target, "2x4 SPF");
    let shelf = def_named(target, "Birch ply");
    let leg = def_named(target, "Leg");
    let spf = view(&shop.model, shop.spf);
    let ply = view(&shop.model, shop.ply);
    assert_eq!(made_from_view(target, rail).as_ref(), Some(&spf));
    assert_eq!(made_from_view(target, shelf).as_ref(), Some(&ply));
    assert_eq!(made_from_view(target, leg).as_ref(), Some(&spf));
    assert_eq!(target.made_from(rail), target.made_from(leg));
    let rail_stock = target.made_from(rail).unwrap();
    let shelf_stock = target.made_from(shelf).unwrap();
    assert_eq!(
        target.board_params(rail),
        Some(&restocked(&shop.rail_params, rail_stock))
    );
    assert_eq!(
        target.board_params(shelf),
        Some(&restocked(&shop.shelf_params, shelf_stock))
    );
    assert_eq!(target.board_params(leg), None);
    assert_eq!(
        sorted_positions(target, rail),
        sorted_positions(&shop.model, shop.rail_def)
    );
    assert_eq!(
        sorted_positions(target, shelf),
        sorted_positions(&shop.model, shop.shelf_def)
    );
}

// ---- unique_stock_name ----

#[test]
fn unique_stock_name_numbers_a_taken_name() {
    let mut m = Model::new();
    assert_eq!(unique_stock_name(&m, "2x4"), "2x4");
    assert_eq!(unique_stock_name(&m, "   "), "Stock");
    assert_eq!(unique_stock_name(&m, ""), "Stock");
    add_item(&mut m, StockItem::board("2x4", T, W));
    assert_eq!(unique_stock_name(&m, "2x4"), "2x4 2");
    assert_eq!(unique_stock_name(&m, " 2x4 "), "2x4 2");
    add_item(&mut m, StockItem::board("2x4 2", T, W));
    assert_eq!(unique_stock_name(&m, "2x4"), "2x4 3");
    add_item(&mut m, StockItem::board("Stock", T, W));
    assert_eq!(unique_stock_name(&m, ""), "Stock 2");
    assert_eq!(unique_stock_name(&m, "2x6"), "2x6");
}

// ---- extract ----

#[test]
fn extract_brings_the_stock_items_its_definitions_are_made_from() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &all_three(&shop)).unwrap();
    let c = clip.model();
    let ids: Vec<StockId> = c.stock_items().map(|(id, _)| id).collect();
    assert_eq!(
        ids,
        vec![shop.spf, shop.ply],
        "the unused poplar stays behind"
    );
    assert_eq!(c.stock_item(shop.spf), shop.model.stock_item(shop.spf));
    assert_eq!(c.stock_item(shop.ply), shop.model.stock_item(shop.ply));
    assert_eq!(c.made_from(shop.rail_def), Some(shop.spf));
    assert_eq!(c.made_from(shop.shelf_def), Some(shop.ply));
    assert_eq!(c.made_from(shop.leg_def), Some(shop.spf));
    assert_eq!(c.board_params(shop.rail_def), Some(&shop.rail_params));
    assert_eq!(c.board_params(shop.shelf_def), Some(&shop.shelf_params));
    assert_eq!(c.board_params(shop.leg_def), None);
}

#[test]
fn extract_brings_the_material_of_a_stock_item() {
    // Oak paints nothing; it comes along only as the 2x4's material.
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.leg)]).unwrap();
    let c = clip.model();
    let oak = shop.model.stock_item(shop.spf).unwrap().material.unwrap();
    assert_eq!(c.material(oak), shop.model.material(oak));
    assert_eq!(c.stock_item(shop.spf).unwrap().material, Some(oak));
    let ids: Vec<StockId> = c.stock_items().map(|(id, _)| id).collect();
    assert_eq!(ids, vec![shop.spf]);
}

#[test]
fn extract_of_loose_geometry_brings_no_stock() {
    let shop = shop();
    let selection: Vec<Entity> = shop.leg_faces.iter().map(|&f| Entity::Face(f)).collect();
    let clip = extract(&shop.model, BodyId::Definition(shop.leg_def), &selection).unwrap();
    assert_eq!(clip.model().stock_items().count(), 0);
    assert_eq!(clip.model().made_from_entries().count(), 0);
    assert_eq!(clip.model().materials().count(), 0);
}

// ---- paste into another model ----

#[test]
fn paste_into_another_model_brings_the_stock_and_keeps_the_values() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &all_three(&shop)).unwrap();
    let mut target = Model::new();
    let pasted = paste(&mut target, &clip);
    assert_eq!(pasted.len(), 3);
    assert_shop_parts(&target, &shop);
    assert_eq!(stock_names(&target), vec!["2x4 SPF", "Birch ply"]);
    let oak = target.materials().find(|(_, m)| m.name == "Oak").unwrap().0;
    let spf = target.made_from(def_named(&target, "Leg")).unwrap();
    assert_eq!(target.stock_item(spf).unwrap().material, Some(oak));
    assert_eq!(target.materials().count(), 1);
}

#[test]
fn paste_reuses_an_equal_stock_item_under_another_id() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &all_three(&shop)).unwrap();
    let mut target = Model::new();
    add_item(&mut target, StockItem::board("Filler A", T, 0.2));
    add_item(&mut target, StockItem::board("Filler B", T, 0.3));
    let oak = add_material(&mut target, "Oak", OAK);
    let spf = add_item(&mut target, spf_item(Some(oak)));
    let ply = add_item(&mut target, ply_item());
    assert_ne!(spf, shop.spf);
    assert_ne!(ply, shop.ply);
    paste(&mut target, &clip);
    assert_eq!(target.stock_items().count(), 4, "nothing added");
    assert_eq!(target.materials().count(), 1, "Oak reused");
    assert_eq!(target.made_from(def_named(&target, "2x4 SPF")), Some(spf));
    assert_eq!(target.made_from(def_named(&target, "Leg")), Some(spf));
    assert_eq!(target.made_from(def_named(&target, "Birch ply")), Some(ply));
    assert_shop_parts(&target, &shop);
}

#[test]
fn a_different_stock_item_of_the_same_name_gets_a_new_one_with_a_unique_name() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.rail)]).unwrap();
    let mut target = Model::new();
    let oak = add_material(&mut target, "Oak", OAK);
    let mut wide = spf_item(Some(oak));
    wide.kind = StockKind::Board {
        width: 0.1,
        lengths: vec![],
    };
    let theirs = add_item(&mut target, wide.clone());
    let pasted = paste(&mut target, &clip);
    let rail = def_of(&target, BodyId::Root, pasted[0]);
    let ours = target.made_from(rail).unwrap();
    assert_ne!(ours, theirs);
    assert_eq!(target.stock_item(theirs), Some(&wide), "untouched");
    let (item, material) = view(&target, ours);
    let (mut expected, expected_material) = view(&shop.model, shop.spf);
    expected.name = "2x4 SPF 2".into();
    assert_eq!(item, expected);
    assert_eq!(material, expected_material);
    assert_eq!(
        target.board_params(rail),
        Some(&restocked(&shop.rail_params, ours))
    );
}

#[test]
fn stock_items_match_by_source_too() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.leg)]).unwrap();
    let mut target = Model::new();
    let oak = add_material(&mut target, "Oak", OAK);
    let mut unsourced = spf_item(Some(oak));
    unsourced.source = None;
    let theirs = add_item(&mut target, unsourced);
    let mut other = spf_item(Some(oak));
    other.name = "2x4 SPF (old)".into();
    other.source = Some(Source::new("official", "spf-2x4", "1"));
    add_item(&mut target, other);
    let pasted = paste(&mut target, &clip);
    let leg = def_of(&target, BodyId::Root, pasted[0]);
    let ours = target.made_from(leg).unwrap();
    assert_ne!(ours, theirs);
    assert_eq!(target.stock_items().count(), 3);
    assert_eq!(target.stock_item(ours).unwrap().name, "2x4 SPF 2");
    assert_eq!(
        target.stock_item(ours).unwrap().source,
        Some(src("spf-2x4"))
    );
}

#[test]
fn a_stock_items_material_is_matched_like_other_materials() {
    // The target's Oak is another colour: the pasted Oak becomes "Oak 2", and an item that
    // equals the 2x4 but for its material is not reused.
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.leg)]).unwrap();
    let mut target = Model::new();
    let their_oak = add_material(&mut target, "Oak", RED_OAK);
    let theirs = add_item(&mut target, spf_item(Some(their_oak)));
    let pasted = paste(&mut target, &clip);
    let leg = def_of(&target, BodyId::Root, pasted[0]);
    let ours = target.made_from(leg).unwrap();
    assert_ne!(ours, theirs);
    let material = target.stock_item(ours).unwrap().material.unwrap();
    assert_ne!(material, their_oak);
    assert_eq!(target.material(material).unwrap().name, "Oak 2");
    assert_eq!(target.material(material).unwrap().color, OAK);
    assert_eq!(target.stock_item(ours).unwrap().name, "2x4 SPF 2");
}

#[test]
fn parts_inside_an_assembly_keep_their_stock() {
    let mut shop = shop();
    let (cabinet, _) = {
        let d = shop.model.add_definition(
            DefinitionInfo {
                name: "Cabinet".into(),
                group: false,
            },
            &mut ModelEdit::new(),
        );
        (d, ())
    };
    let (rail_def, leg_def, shelf_def) = (shop.rail_def, shop.leg_def, shop.shelf_def);
    place(
        &mut shop.model,
        BodyId::Definition(cabinet),
        rail_def,
        DMat4::IDENTITY,
    );
    place(
        &mut shop.model,
        BodyId::Definition(cabinet),
        leg_def,
        translate(2.0, 0.0, 0.0),
    );
    place(
        &mut shop.model,
        BodyId::Definition(cabinet),
        shelf_def,
        translate(0.0, 0.5, 0.0),
    );
    let ci = place(
        &mut shop.model,
        BodyId::Root,
        cabinet,
        translate(0.0, 5.0, 0.0),
    );
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(ci)]).unwrap();
    let mut target = Model::new();
    paste(&mut target, &clip);
    assert_shop_parts(&target, &shop);
    let cabinet = def_named(&target, "Cabinet");
    assert_eq!(target.made_from(cabinet), None);
    assert!(!target.is_parametric(cabinet));
    assert_eq!(target.stock_items().count(), 2);
}

#[test]
fn a_group_made_from_stock_keeps_it() {
    let mut shop = shop();
    let (g, _) = cube_definition(&mut shop.model, "Top", true);
    let ply = shop.ply;
    made_from(&mut shop.model, g, ply);
    let gi = place(&mut shop.model, BodyId::Root, g, translate(0.0, 0.0, 3.0));
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(gi)]).unwrap();
    let mut target = Model::new();
    let pasted = paste(&mut target, &clip);
    let copy = def_of(&target, BodyId::Root, pasted[0]);
    assert!(target.definition(copy).unwrap().group);
    assert_eq!(made_from_view(&target, copy), Some(view(&shop.model, ply)));
    assert!(!target.is_parametric(copy));
}

#[test]
fn a_pasted_board_is_a_working_board() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.rail)]).unwrap();
    let mut target = Model::new();
    let pasted = paste(&mut target, &clip);
    let Entity::Instance(i) = pasted[0] else {
        panic!()
    };
    let stock = target
        .made_from(def_of(&target, BodyId::Root, pasted[0]))
        .unwrap();
    let rows = cut_list(&target, &Scope::Model);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].stock, Some(stock));
    assert!(!rows[0].ends.iter().all(EndCut::is_square));
    let PartParams::Board(mut longer) = restocked(&shop.rail_params, stock) else {
        panic!()
    };
    longer.length = 1.2;
    let longer: PartParams = longer.into();
    target
        .set_board_params(i, &longer, &mut ModelEdit::new())
        .unwrap();
    let d = target.root().instance(i).unwrap().definition;
    assert_eq!(target.board_params(d), Some(&longer));
    assert_eq!(target.made_from(d), Some(stock));
}

#[test]
fn pasting_twice_adds_each_stock_item_once() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &all_three(&shop)).unwrap();
    let mut target = Model::new();
    add_item(&mut target, StockItem::board("Filler", T, 0.2));
    paste(&mut target, &clip);
    let once: Vec<(StockId, StockItem)> = target
        .stock_items()
        .map(|(id, i)| (id, i.clone()))
        .collect();
    assert_eq!(once.len(), 3);
    paste(&mut target, &clip);
    let twice: Vec<(StockId, StockItem)> = target
        .stock_items()
        .map(|(id, i)| (id, i.clone()))
        .collect();
    assert_eq!(twice, once);
}

// ---- paste into the same model ----

#[test]
fn a_copy_in_the_same_model_shares_the_definitions_and_adds_no_stock() {
    let mut shop = shop();
    let before_items = shop.model.stock_items().count();
    let selection = all_three(&shop);
    let copied = copy_selection(
        &mut shop.model,
        BodyId::Root,
        &selection,
        translate(0.0, 0.0, 4.0),
        &mut UndoStack::new(),
        "Copy",
    )
    .unwrap();
    let defs: Vec<DefinitionId> = copied
        .iter()
        .map(|&e| def_of(&shop.model, BodyId::Root, e))
        .collect();
    assert_eq!(defs, vec![shop.rail_def, shop.shelf_def, shop.leg_def]);
    assert_eq!(shop.model.stock_items().count(), before_items);
}

#[test]
fn paste_after_the_stock_item_was_renamed_brings_its_own() {
    let mut shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.rail)]).unwrap();
    let mut renamed = shop.model.stock_item(shop.spf).unwrap().clone();
    renamed.name = "2x4 SPF #2".into();
    shop.model
        .set_stock_item(shop.spf, renamed, &mut ModelEdit::new())
        .unwrap();
    let pasted = paste(&mut shop.model, &clip);
    let copy = def_of(&shop.model, BodyId::Root, pasted[0]);
    assert_ne!(copy, shop.rail_def);
    let ours = shop.model.made_from(copy).unwrap();
    assert_ne!(ours, shop.spf);
    assert_eq!(
        shop.model.stock_item(ours),
        clip.model().stock_item(shop.spf),
        "the old name is free again"
    );
    assert_eq!(
        shop.model.board_params(copy),
        Some(&restocked(&shop.rail_params, ours))
    );
    assert_eq!(shop.model.made_from(shop.rail_def), Some(shop.spf));
    assert_eq!(shop.model.stock_item(shop.spf).unwrap().name, "2x4 SPF #2");
}

#[test]
fn paste_after_the_board_turned_freeform_brings_a_board() {
    let mut shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.rail)]).unwrap();
    shop.model
        .turn_freeform(shop.rail_def, &mut ModelEdit::new())
        .unwrap();
    let items = shop.model.stock_items().count();
    let pasted = paste(&mut shop.model, &clip);
    let copy = def_of(&shop.model, BodyId::Root, pasted[0]);
    assert_ne!(copy, shop.rail_def);
    assert_eq!(shop.model.board_params(copy), Some(&shop.rail_params));
    assert_eq!(shop.model.made_from(copy), Some(shop.spf));
    assert!(!shop.model.is_parametric(shop.rail_def));
    assert_eq!(shop.model.stock_items().count(), items);
}

#[test]
fn paste_after_made_from_changed_brings_its_own() {
    let mut shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.leg)]).unwrap();
    let (leg, ply) = (shop.leg_def, shop.ply);
    made_from(&mut shop.model, leg, ply);
    let pasted = paste(&mut shop.model, &clip);
    let copy = def_of(&shop.model, BodyId::Root, pasted[0]);
    assert_ne!(copy, leg);
    assert_eq!(shop.model.made_from(copy), Some(shop.spf));
    assert_eq!(shop.model.made_from(leg), Some(ply));
}

#[test]
fn a_definition_made_from_nothing_is_not_reused_for_one_made_from_stock() {
    let mut shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &[Entity::Instance(shop.leg)]).unwrap();
    let leg = shop.leg_def;
    shop.model
        .set_made_from(leg, None, &mut ModelEdit::new())
        .unwrap();
    let pasted = paste(&mut shop.model, &clip);
    let copy = def_of(&shop.model, BodyId::Root, pasted[0]);
    assert_ne!(copy, leg);
    assert_eq!(shop.model.made_from(copy), Some(shop.spf));
    assert_eq!(shop.model.made_from(leg), None);
}

// ---- undo, redo and refusal ----

#[test]
fn undo_and_redo_of_a_paste_into_another_model_restore_exactly() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &all_three(&shop)).unwrap();
    let mut target = Model::new();
    add_item(&mut target, StockItem::board("Filler", T, 0.2));
    let before = target.clone();
    let mut undo = UndoStack::new();
    insert(
        &mut target,
        BodyId::Root,
        &clip,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    )
    .unwrap();
    let after = target.clone();
    assert_eq!(undo.undo_count(), 1);
    undo.undo(&mut target).unwrap();
    assert_eq!(target, before);
    assert_eq!(target.stock_items().count(), 1);
    assert_eq!(target.board_definitions().count(), 0);
    undo.redo(&mut target).unwrap();
    assert_eq!(target, after);
    assert_shop_parts(&target, &shop);
}

#[test]
fn a_refused_paste_leaves_no_stock_behind() {
    // Pasting the rail (whose stock item was renamed since, so a new item is added) and an
    // instance of `boxed` into `boxed` itself: the instance of `boxed` is refused as a cycle.
    let mut shop = shop();
    let (boxed, _) = cube_definition(&mut shop.model, "Box", false);
    let bi = place(
        &mut shop.model,
        BodyId::Root,
        boxed,
        translate(5.0, 0.0, 0.0),
    );
    let clip = extract(
        &shop.model,
        BodyId::Root,
        &[Entity::Instance(shop.rail), Entity::Instance(bi)],
    )
    .unwrap();
    let mut renamed = shop.model.stock_item(shop.spf).unwrap().clone();
    renamed.name = "2x4 SPF #2".into();
    shop.model
        .set_stock_item(shop.spf, renamed, &mut ModelEdit::new())
        .unwrap();
    let before = shop.model.clone();
    let mut undo = UndoStack::new();
    let result = insert(
        &mut shop.model,
        BodyId::Definition(boxed),
        &clip,
        DMat4::IDENTITY,
        &mut undo,
        "Paste",
    );
    assert!(matches!(result, Err(CopyError::Model(_))), "{result:?}");
    assert_eq!(shop.model, before);
    assert_eq!(undo.undo_count(), 0);
}

// ---- component import ----

#[test]
fn import_component_keeps_made_from_and_values() {
    let shop = shop();
    let mut target = Model::new();
    let c = import_component(
        &mut target,
        &shop.model,
        "Shop",
        &mut UndoStack::new(),
        "Import",
    )
    .unwrap();
    assert_shop_parts(&target, &shop);
    assert_eq!(target.made_from(c), None);
    assert!(!target.is_parametric(c));
    assert_eq!(stock_names(&target), vec!["2x4 SPF", "Birch ply"]);
}

#[test]
fn import_component_from_a_saved_file_keeps_them() {
    let shop = shop();
    let loaded = from_text(&to_text(&shop.model).unwrap()).unwrap();
    let mut target = Model::new();
    import_component(
        &mut target,
        &loaded,
        "Shop",
        &mut UndoStack::new(),
        "Import",
    )
    .unwrap();
    assert_shop_parts(&target, &shop);
    assert_eq!(target.stock_items().count(), 2);
}

#[test]
fn import_component_reuses_an_equal_stock_item() {
    let shop = shop();
    let mut target = Model::new();
    add_item(&mut target, StockItem::board("Filler", T, 0.2));
    let oak = add_material(&mut target, "Oak", OAK);
    let spf = add_item(&mut target, spf_item(Some(oak)));
    let before = target.clone();
    let mut undo = UndoStack::new();
    import_component(&mut target, &shop.model, "Shop", &mut undo, "Import").unwrap();
    assert_eq!(target.stock_items().count(), 3, "only the plywood is added");
    assert_eq!(target.made_from(def_named(&target, "Leg")), Some(spf));
    assert_eq!(target.made_from(def_named(&target, "2x4 SPF")), Some(spf));
    assert_shop_parts(&target, &shop);
    undo.undo(&mut target).unwrap();
    assert_eq!(target, before);
}

#[test]
fn a_dae_style_import_without_stock_adds_none() {
    // A source with no stock items (as every mesh or DAE import is) adds no stock item and
    // no "made from".
    let mut source = Model::new();
    let (d, _) = cube_definition(&mut source, "Crate", false);
    place(&mut source, BodyId::Root, d, DMat4::IDENTITY);
    let mut target = Model::new();
    add_item(&mut target, StockItem::board("Filler", T, 0.2));
    import_component(
        &mut target,
        &source,
        "Crate",
        &mut UndoStack::new(),
        "Import",
    )
    .unwrap();
    assert_eq!(target.stock_items().count(), 1);
    assert_eq!(target.made_from_entries().count(), 0);
}

// ---- save and load ----

#[test]
fn a_pasted_board_survives_save_and_load() {
    let shop = shop();
    let clip = extract(&shop.model, BodyId::Root, &all_three(&shop)).unwrap();
    let mut target = Model::new();
    add_item(&mut target, StockItem::board("Filler", T, 0.2));
    paste(&mut target, &clip);
    let loaded = from_text(&to_text(&target).unwrap()).unwrap();
    assert_shop_parts(&loaded, &shop);
    let items = |m: &Model| -> Vec<(StockId, StockItem)> {
        m.stock_items().map(|(id, i)| (id, i.clone())).collect()
    };
    assert_eq!(items(&loaded), items(&target));
    assert_eq!(
        loaded.made_from_entries().collect::<Vec<_>>(),
        target.made_from_entries().collect::<Vec<_>>()
    );
}

// ---- properties ----

#[derive(Clone, Debug)]
enum KindPlan {
    Plain,
    Freeform(usize),
    Board {
        stock: usize,
        length: f64,
        rip: Option<f64>,
        planed: Option<f64>,
        ends: [(f64, f64); 2],
    },
    Panel {
        stock: usize,
        length: f64,
        width: f64,
    },
}

#[derive(Clone, Debug)]
struct DefPlan {
    kind: KindPlan,
    group: bool,
    children: Vec<usize>,
}

#[derive(Clone, Debug)]
struct ItemPlan {
    sheet: bool,
    size: usize,
    material: Option<usize>,
    source: Option<u8>,
}

#[derive(Clone, Debug)]
struct Plan {
    materials: usize,
    items: Vec<ItemPlan>,
    defs: Vec<DefPlan>,
    placed: Vec<bool>,
}

const MITERS: [f64; 5] = [0.0, 15.0, 45.0, -45.0, -22.5];
const BEVELS: [f64; 3] = [0.0, 22.5, -10.0];

fn end() -> impl Strategy<Value = (f64, f64)> {
    (0usize..5, 0usize..3).prop_map(|(m, b)| (MITERS[m], BEVELS[b]))
}

fn kind_plan() -> impl Strategy<Value = KindPlan> {
    prop_oneof![
        Just(KindPlan::Plain),
        (0usize..4).prop_map(KindPlan::Freeform),
        (
            0usize..4,
            0.3..2.0f64,
            prop::option::of(0.02..0.06f64),
            prop::option::of(0.01..0.019f64),
            end(),
            end()
        )
            .prop_map(|(stock, length, rip, planed, e0, e1)| KindPlan::Board {
                stock,
                length,
                rip,
                planed,
                ends: [e0, e1],
            }),
        (0usize..4, 0.1..2.4f64, 0.1..1.2f64).prop_map(|(stock, length, width)| {
            KindPlan::Panel {
                stock,
                length,
                width,
            }
        }),
    ]
}

fn plan() -> impl Strategy<Value = Plan> {
    (
        1usize..3,
        prop::collection::vec(
            (
                any::<bool>(),
                0usize..3,
                prop::option::of(0usize..3),
                prop::option::of(0u8..3),
            )
                .prop_map(|(sheet, size, material, source)| ItemPlan {
                    sheet,
                    size,
                    material,
                    source,
                }),
            1..4,
        ),
        prop::collection::vec(
            (
                kind_plan(),
                any::<bool>(),
                prop::collection::vec(0usize..5, 0..3),
            )
                .prop_map(|(kind, group, children)| DefPlan {
                    kind,
                    group,
                    children,
                }),
            1..6,
        ),
        prop::collection::vec(any::<bool>(), 6),
    )
        .prop_map(|(materials, items, defs, placed)| Plan {
            materials,
            items,
            defs,
            placed,
        })
}

const BOARD_SIZES: [(f64, f64); 3] = [(0.0381, 0.0889), (0.019, 0.14), (0.0254, 0.064)];
const SHEET_THICKNESS: [f64; 3] = [0.018, 0.012, 0.006];

/// The `k`th stock item of the wanted kind (wrapping), if the plan has one.
fn pick(items: &[(StockId, bool)], k: usize, sheet: bool) -> Option<StockId> {
    let of_kind: Vec<StockId> = items
        .iter()
        .filter(|(_, s)| *s == sheet)
        .map(|(id, _)| *id)
        .collect();
    (!of_kind.is_empty()).then(|| of_kind[k % of_kind.len()])
}

/// Build the plan: materials `m0..`, stock items `item0..`, then definitions: boards and
/// panels through `board_definition` (so equal values share one), the others unit cubes
/// `d0..` (groups only in the root; children only earlier plain or freeform components),
/// freeform ones made from a stock item. The last definition is always placed.
fn build(plan: &Plan) -> (Model, Vec<InstanceId>) {
    let mut model = Model::new();
    let mats: Vec<MaterialId> = (0..plan.materials)
        .map(|i| {
            let c = i as f32 / 4.0;
            add_material(&mut model, &format!("m{i}"), [c, 0.5, 1.0 - c, 1.0])
        })
        .collect();
    let mut items = Vec::new();
    for (i, p) in plan.items.iter().enumerate() {
        let name = format!("item{i}");
        let mut item = if p.sheet {
            StockItem::sheet(&name, SHEET_THICKNESS[p.size], 2.4384, 1.2192)
        } else {
            let (t, w) = BOARD_SIZES[p.size];
            StockItem::board(&name, t, w)
        };
        item.material = p.material.map(|k| mats[k % mats.len()]);
        item.source = p.source.map(|s| src(&format!("stock-{s}")));
        items.push((add_item(&mut model, item), p.sheet));
    }
    let mut defs: Vec<(DefinitionId, bool)> = Vec::new();
    let mut e = ModelEdit::new();
    for (i, p) in plan.defs.iter().enumerate() {
        let params: Option<PartParams> = match &p.kind {
            KindPlan::Board {
                stock,
                length,
                rip,
                planed,
                ends,
            } => pick(&items, *stock, false).map(|s| {
                let mut b = BoardParams::new(s, *length);
                b.rip = *rip;
                b.planed = *planed;
                b.ends = [
                    EndCut::new(ends[0].0, ends[0].1),
                    EndCut::new(ends[1].0, ends[1].1),
                ];
                b.into()
            }),
            KindPlan::Panel {
                stock,
                length,
                width,
            } => pick(&items, *stock, true).map(|s| PanelParams::new(s, *length, *width).into()),
            _ => None,
        };
        if let Some(params) = params {
            let d = model.board_definition(&params, &mut e).unwrap();
            defs.push((d, false));
            continue;
        }
        let (d, _) = cube_definition(&mut model, &format!("d{i}"), p.group);
        if let KindPlan::Freeform(k) = p.kind {
            let stock = items[k % items.len()].0;
            made_from(&mut model, d, stock);
        }
        if !p.group {
            for (n, &child) in p.children.iter().enumerate() {
                if child < i && !defs[child].1 {
                    place(
                        &mut model,
                        BodyId::Definition(d),
                        defs[child].0,
                        translate(2.0 * (n as f64 + 1.0), 0.0, 0.0),
                    );
                }
            }
        }
        defs.push((d, p.group));
    }
    let mut roots = Vec::new();
    let last = defs.len() - 1;
    for (i, &(d, group)) in defs.iter().enumerate() {
        let used = roots
            .iter()
            .any(|&r: &InstanceId| model.root().instance(r).unwrap().definition == d);
        if (plan.placed[i] || i == last) && !(group && used) {
            roots.push(place(
                &mut model,
                BodyId::Root,
                d,
                translate(0.0, 3.0 * i as f64, 0.0),
            ));
        }
    }
    (model, roots)
}

/// Every definition of `copy` named like one of `original` is made from an equal item
/// (materials by name) and has the original's values on its own stock item.
fn assert_parts_carried(original: &Model, copy: &Model) {
    for (cd, info) in copy.definitions() {
        let Some((od, _)) = original.definitions().find(|(_, o)| o.name == info.name) else {
            continue;
        };
        assert_eq!(
            made_from_view(copy, cd),
            made_from_view(original, od),
            "{}",
            info.name
        );
        let expected = original
            .board_params(od)
            .map(|p| restocked(p, copy.made_from(cd).unwrap()));
        assert_eq!(copy.board_params(cd), expected.as_ref(), "{}", info.name);
    }
}

/// Some definition of `original` is made from an item equal to `cd`'s and, restocked onto
/// `cd`'s item, has `cd`'s values: `assert_parts_carried` for one definition, without names.
fn original_with_same_part(original: &Model, copy: &Model, cd: DefinitionId) -> bool {
    let ours = made_from_view(copy, cd);
    original.definitions().any(|(od, _)| {
        made_from_view(original, od) == ours
            && copy.board_params(cd)
                == original
                    .board_params(od)
                    .map(|p| restocked(p, copy.made_from(cd).unwrap()))
                    .as_ref()
    })
}

/// `assert_parts_carried`, and every stock item of `copy` equals one of `original`'s.
fn assert_stock_carried(original: &Model, copy: &Model) {
    assert_parts_carried(original, copy);
    for (id, _) in copy.stock_items() {
        let ours = view(copy, id);
        assert!(
            original
                .stock_items()
                .any(|(o, _)| view(original, o) == ours),
            "{ours:?}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn paste_then_save_and_load_keeps_made_from_and_values(plan in plan()) {
        let (model, roots) = build(&plan);
        let selection: Vec<Entity> = roots.iter().map(|&i| Entity::Instance(i)).collect();
        let clip = extract(&model, BodyId::Root, &selection).unwrap();
        let mut target = Model::new();
        paste(&mut target, &clip);
        assert_stock_carried(&model, &target);
        let loaded = from_text(&to_text(&target).unwrap()).unwrap();
        assert_stock_carried(&model, &loaded);
        prop_assert_eq!(loaded.stock_items().count(), target.stock_items().count());
        prop_assert_eq!(
            loaded.made_from_entries().collect::<Vec<_>>(),
            target.made_from_entries().collect::<Vec<_>>()
        );
    }

    #[test]
    fn import_then_save_and_load_keeps_made_from_and_values(plan in plan()) {
        let (model, _) = build(&plan);
        let mut target = Model::new();
        let mut undo = UndoStack::new();
        let c = import_component(&mut target, &model, "Imported", &mut undo, "Import").unwrap();
        prop_assert_eq!(target.made_from(c), None);
        prop_assert!(!target.is_parametric(c));
        assert_stock_carried(&model, &target);
        let loaded = from_text(&to_text(&target).unwrap()).unwrap();
        assert_stock_carried(&model, &loaded);
        undo.undo(&mut target).unwrap();
        prop_assert_eq!(&target, &Model::new());
    }

    #[test]
    fn a_second_paste_adds_no_stock_item(plan in plan()) {
        let (model, roots) = build(&plan);
        let selection: Vec<Entity> = roots.iter().map(|&i| Entity::Instance(i)).collect();
        let clip = extract(&model, BodyId::Root, &selection).unwrap();
        let mut target = Model::new();
        add_item(&mut target, StockItem::board("Filler", T, 0.2));
        paste(&mut target, &clip);
        assert_parts_carried(&model, &target);
        let once = target.stock_items().count();
        let before: Vec<DefinitionId> = target.definitions().map(|(d, _)| d).collect();
        paste(&mut target, &clip);
        prop_assert_eq!(target.stock_items().count(), once);
        // The second paste renames its definitions ("item0" becomes "item0 2"), and the new name
        // can belong to a different original, so match its definitions by content, not name.
        for (cd, info) in target.definitions() {
            if before.contains(&cd) {
                continue;
            }
            let carried = original_with_same_part(&model, &target, cd);
            prop_assert!(carried, "{} matches no original part", info.name);
        }
    }

    #[test]
    fn copy_in_place_adds_no_stock_and_undoes_exactly(plan in plan()) {
        let (mut model, roots) = build(&plan);
        let selection: Vec<Entity> = roots.iter().map(|&i| Entity::Instance(i)).collect();
        let before = model.clone();
        let mut undo = UndoStack::new();
        copy_selection(&mut model, BodyId::Root, &selection, translate(0.0, 0.0, 5.0), &mut undo, "Copy")
            .unwrap();
        prop_assert_eq!(model.stock_items().count(), before.stock_items().count());
        // Every new definition (a copied group) is made from what its original is.
        for (d, info) in model.definitions() {
            if before.definition(d).is_none() {
                let base = info.name.rsplit_once(' ').map_or(info.name.as_str(), |(b, _)| b);
                let od = def_named(&before, base);
                prop_assert_eq!(model.made_from(d), before.made_from(od));
            }
        }
        let after = model.clone();
        undo.undo(&mut model).unwrap();
        prop_assert_eq!(&model, &before);
        undo.redo(&mut model).unwrap();
        prop_assert_eq!(&model, &after);
    }
}
