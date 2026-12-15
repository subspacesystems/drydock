// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The material a part shows when it is made from a stock item
//! (`docs/specs/m14-part-stock-material.md`): `Model::stock_material` and
//! `Model::effective_material`, and the cut list following the same rule.

mod cutlist_common;
use cutlist_common::*;

use drydock_kernel::cutlist::{Scope, parts};
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use glam::{DMat4, DVec3};

fn add(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

fn made_from(model: &mut Model, d: DefinitionId, s: Option<StockId>) {
    model.set_made_from(d, s, &mut ModelEdit::new()).unwrap();
}

fn item_with(name: &str, material: Option<MaterialId>) -> StockItem {
    let mut item = StockItem::board(name, 0.0191, 0.0889);
    item.material = material;
    item
}

fn instance(definition: DefinitionId, material: Option<MaterialId>) -> Instance {
    Instance {
        definition,
        transform: DMat4::IDENTITY,
        name: String::new(),
        material,
    }
}

fn size() -> DVec3 {
    DVec3::new(0.9, 0.0889, 0.0191)
}

#[test]
fn stock_material_follows_made_from() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let with = add(&mut model, item_with("Oak 1x4", Some(oak)));
    let without = add(&mut model, item_with("Plain 1x4", None));
    let (a, _) = board(&mut model, "A", size());
    let (b, _) = board(&mut model, "B", size());
    let (c, _) = board(&mut model, "C", size());
    made_from(&mut model, a, Some(with));
    made_from(&mut model, b, Some(without));

    assert_eq!(model.stock_material(a), Some(oak));
    assert_eq!(model.stock_material(b), None, "the item has no material");
    assert_eq!(model.stock_material(c), None, "made from nothing");
    assert_eq!(
        model.stock_material(DefinitionId(9999)),
        None,
        "no such definition"
    );
}

#[test]
fn an_instances_own_material_wins() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let paint = material(&mut model, "Paint");
    let other = material(&mut model, "Other");
    let s = add(&mut model, item_with("Oak 1x4", Some(oak)));
    let (a, _) = board(&mut model, "A", size());
    made_from(&mut model, a, Some(s));

    assert_eq!(
        model.effective_material(&instance(a, Some(paint)), Some(other)),
        Some(paint)
    );
}

#[test]
fn the_stock_material_comes_before_the_inherited_one() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let other = material(&mut model, "Other");
    let s = add(&mut model, item_with("Oak 1x4", Some(oak)));
    let (a, _) = board(&mut model, "A", size());
    made_from(&mut model, a, Some(s));

    assert_eq!(
        model.effective_material(&instance(a, None), Some(other)),
        Some(oak)
    );
    assert_eq!(
        model.effective_material(&instance(a, None), None),
        Some(oak)
    );
}

#[test]
fn without_stock_material_the_inherited_one_passes_down() {
    let mut model = Model::new();
    let other = material(&mut model, "Other");
    let s = add(&mut model, item_with("Plain 1x4", None));
    let (a, _) = board(&mut model, "A", size());
    let (b, _) = board(&mut model, "B", size());
    made_from(&mut model, a, Some(s));

    for d in [a, b] {
        assert_eq!(
            model.effective_material(&instance(d, None), Some(other)),
            Some(other)
        );
        assert_eq!(model.effective_material(&instance(d, None), None), None);
    }
}

#[test]
fn nested_instances_pass_the_effective_material_down() {
    // A group made from an Oak item, holding an unpainted plain part and a part made from a
    // Birch item: the plain part inherits Oak, the Birch part keeps Birch.
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let birch = material(&mut model, "Birch");
    let oak_item = add(&mut model, item_with("Oak", Some(oak)));
    let birch_item = add(&mut model, item_with("Birch", Some(birch)));
    let outer = definition(&mut model, "Outer", true);
    let (plain, _) = board(&mut model, "Plain", size());
    let (made, _) = board(&mut model, "Made", size());
    made_from(&mut model, outer, Some(oak_item));
    made_from(&mut model, made, Some(birch_item));

    let top = instance(outer, None);
    let from_top = model.effective_material(&top, None);
    assert_eq!(from_top, Some(oak));
    assert_eq!(
        model.effective_material(&instance(plain, None), from_top),
        Some(oak)
    );
    assert_eq!(
        model.effective_material(&instance(made, None), from_top),
        Some(birch)
    );
}

#[test]
fn the_cut_list_follows_the_same_rule() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let group_paint = material(&mut model, "Group paint");
    let s = add(&mut model, item_with("Oak 1x4", Some(oak)));
    let group = definition(&mut model, "Group", true);
    let (stocked, _) = board(&mut model, "Stocked", size());
    let (plain, _) = board(&mut model, "Plain", size());
    made_from(&mut model, stocked, Some(s));
    place(
        &mut model,
        BodyId::Definition(group),
        stocked,
        DMat4::IDENTITY,
        "",
        None,
    );
    place(
        &mut model,
        BodyId::Definition(group),
        plain,
        DMat4::IDENTITY,
        "",
        None,
    );
    place(
        &mut model,
        BodyId::Root,
        group,
        DMat4::IDENTITY,
        "",
        Some(group_paint),
    );

    let got = parts(&model, &Scope::Model);
    let material_of = |name: &str| got.iter().find(|p| p.name == name).unwrap().material;
    assert_eq!(
        material_of("Stocked"),
        Some(oak),
        "stock beats the group's material"
    );
    assert_eq!(material_of("Plain"), Some(group_paint));
}
