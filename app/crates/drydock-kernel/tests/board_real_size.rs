// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `Model::set_real_board_params` (`docs/specs/m21-stock-scale-stale.md`).

use drydock_kernel::board::{BoardParams, PanelParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::stock_items::StockItem;
use glam::{DMat4, DVec3};

const T: f64 = 0.04;
const W: f64 = 0.1;

#[track_caller]
fn near(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < 1e-9, "got {got}, want {want}");
}

/// A 1 m board placed at (1, 2, 3), stretched by `scale` along its own axes.
fn scaled_board(scale: DVec3) -> (Model, InstanceId, BoardParams) {
    let mut model = Model::new();
    let stock = model
        .add_stock_item(StockItem::board("Oak", T, W), &mut ModelEdit::new())
        .unwrap();
    let params = BoardParams::new(stock, 1.0);
    let transform = DMat4::from_translation(DVec3::new(1.0, 2.0, 3.0)) * DMat4::from_scale(scale);
    let instance = model
        .add_board(
            BodyId::Root,
            &PartParams::Board(params.clone()),
            transform,
            &mut ModelEdit::new(),
        )
        .unwrap();
    (model, instance, params)
}

fn transform_of(model: &Model, instance: InstanceId) -> DMat4 {
    model.root().instance(instance).unwrap().transform
}

#[test]
fn a_real_length_replaces_the_stretch_along_the_board_only() {
    let (mut model, instance, mut params) = scaled_board(DVec3::new(2.0, 1.5, 1.0));
    params.length = 3.0;
    let mut log = ModelEdit::new();
    model
        .set_real_board_params(
            instance,
            &PartParams::Board(params),
            [true, false, false],
            &mut log,
        )
        .unwrap();
    near(
        model.part_size(instance).unwrap(),
        DVec3::new(3.0, 1.5 * W, T),
    );
    near(
        transform_of(&model, instance).w_axis.truncate(),
        DVec3::new(1.0, 2.0, 3.0),
    );
}

#[test]
fn unchanged_values_still_lose_the_stretch() {
    let (mut model, instance, params) = scaled_board(DVec3::new(2.0, 1.0, 1.0));
    let before = transform_of(&model, instance);
    let mut log = ModelEdit::new();
    model
        .set_real_board_params(
            instance,
            &PartParams::Board(params),
            [true, false, false],
            &mut log,
        )
        .unwrap();
    near(model.part_size(instance).unwrap(), DVec3::new(1.0, W, T));
    model.apply_edit(&log.inverse()).unwrap();
    assert_eq!(transform_of(&model, instance), before);
}

#[test]
fn a_turned_and_mirrored_part_keeps_its_directions() {
    let (mut model, instance, mut params) = scaled_board(DVec3::new(-2.0, 1.0, 3.0));
    params.length = 1.5;
    params.planed = Some(0.03);
    model
        .set_real_board_params(
            instance,
            &PartParams::Board(params),
            [true, false, true],
            &mut ModelEdit::new(),
        )
        .unwrap();
    let t = transform_of(&model, instance);
    near(t.x_axis.truncate(), DVec3::NEG_X);
    near(t.z_axis.truncate(), DVec3::Z);
    near(model.part_size(instance).unwrap(), DVec3::new(1.5, W, 0.03));
}

#[test]
fn a_refused_value_changes_nothing() {
    let mut model = Model::new();
    let stock = model
        .add_stock_item(
            StockItem::sheet("Ply", 0.018, 2.4, 1.2),
            &mut ModelEdit::new(),
        )
        .unwrap();
    let panel = PanelParams::new(stock, 1.0, 0.5);
    let transform = DMat4::from_scale(DVec3::new(2.0, 1.0, 1.0));
    let instance = model
        .add_board(
            BodyId::Root,
            &PartParams::Panel(panel.clone()),
            transform,
            &mut ModelEdit::new(),
        )
        .unwrap();
    let too_long = PanelParams {
        length: 5.0,
        ..panel
    };
    let mut log = ModelEdit::new();
    let result = model.set_real_board_params(
        instance,
        &PartParams::Panel(too_long),
        [true, false, false],
        &mut log,
    );
    assert!(result.is_err());
    assert!(log.is_empty());
    assert_eq!(transform_of(&model, instance), transform);
}
