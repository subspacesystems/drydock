// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Profiled stock in Entity Info and the Board tool (`docs/specs/m19-profile-board.md`).

use drydock::board_info::{BoardForm, BoardInfo, board_form_params};
use drydock::editor::*;
use drydock::entity_info::{EntityInfoPanel, InfoAction, entity_info_panel};
use drydock::input::{Modifiers, Tool};
use drydock_kernel::board::{BoardParams, EndCut, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_view::{Bounds, Camera, Projection, StandardView};
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec2, DVec3};

const HINT: &str = "The profile sets the thickness and width.";

/// A 1x4 that is a five-point casing.
fn casing() -> StockItem {
    let mut item = StockItem::board("Casing", 0.019, 0.089);
    item.profile = Some(vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.089, 0.0),
        DVec2::new(0.089, 0.019),
        DVec2::new(0.05, 0.008),
        DVec2::new(0.0, 0.006),
    ]);
    item
}

/// A model with a plain 2x4 and the casing.
fn model() -> (Model, StockId, StockId) {
    let mut m = Model::new();
    let mut e = ModelEdit::new();
    let plain = m
        .add_stock_item(StockItem::board("2x4", 0.038, 0.089), &mut e)
        .unwrap();
    let trim = m.add_stock_item(casing(), &mut e).unwrap();
    (m, plain, trim)
}

struct Info {
    panel: EntityInfoPanel,
    model: Model,
    instance: InstanceId,
    actions: Vec<InfoAction>,
}

/// Entity Info with one board of these values selected.
fn info(mut model: Model, params: BoardParams) -> Harness<'static, Info> {
    let instance = model
        .add_board(
            BodyId::Root,
            &params.into(),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap();
    let mut h = Harness::new_ui_state(
        |ui, s: &mut Info| {
            let selection = [Entity::Instance(s.instance)];
            s.actions.extend(entity_info_panel(
                ui,
                &mut s.panel,
                &s.model,
                BodyId::Root,
                &selection,
            ));
        },
        Info {
            panel: EntityInfoPanel::default(),
            model,
            instance,
            actions: vec![],
        },
    );
    h.run();
    h
}

fn is_disabled(h: &Harness<'_, Info>, field: &str) -> bool {
    h.get_by_role_and_label(Role::TextInput, field)
        .accesskit_node()
        .is_disabled()
}

#[test]
fn rip_and_planed_are_disabled_for_profiled_stock_only() {
    let (m, plain, trim) = model();
    let h = info(m.clone(), BoardParams::new(trim, 1.0));
    assert!(is_disabled(&h, "Rip width"));
    assert!(is_disabled(&h, "Planed thickness"));
    assert!(!is_disabled(&h, "Length"));
    assert!(!is_disabled(&h, "Start miter"));
    h.get_by_label(HINT);
    let h = info(m, BoardParams::new(plain, 1.0));
    assert!(!is_disabled(&h, "Rip width"));
    assert!(!is_disabled(&h, "Planed thickness"));
    assert!(h.query_by_label(HINT).is_none());
}

#[test]
fn picking_profiled_stock_drops_rip_and_planed() {
    let (m, plain, trim) = model();
    let mut params = BoardParams::new(plain, 1.0);
    params.rip = Some(0.06);
    params.planed = Some(0.03);
    params.ends[1] = EndCut::new(45.0, 0.0);
    let mut h = info(m, params.clone());
    h.get_by_role_and_label(Role::ComboBox, "Stock").click();
    h.run();
    h.get_by_label("Casing").click();
    h.run();
    assert_eq!(h.state().panel.board.error, None);
    let mut want = BoardParams::new(trim, 1.0);
    want.ends = params.ends;
    let instance = h.state().instance;
    let [InfoAction::SetBoard(at, PartParams::Board(got))] = &h.state().actions[..] else {
        panic!("{:?}", h.state().actions);
    };
    assert_eq!(*at, instance);
    assert_eq!((got.stock, got.rip, got.planed), (trim, None, None));
    assert_eq!(got.ends, want.ends);
}

#[test]
fn the_form_ignores_rip_and_planed_text_for_profiled_stock() {
    let (mut m, plain, trim) = model();
    let params = PartParams::Board(BoardParams::new(plain, 1.0));
    let instance = m
        .add_board(
            BodyId::Root,
            &params,
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap();
    let definition = m.root().instance(instance).unwrap().definition;
    let mut form = BoardForm::default();
    form.load(
        &m,
        &BoardInfo {
            instance,
            definition,
            params: params.clone(),
        },
    );
    form.stock = Some(trim);
    for text in ["0.05", "-1", "99999", "wide"] {
        form.rip = text.to_string();
        form.planed = text.to_string();
        let Ok(PartParams::Board(got)) = board_form_params(&m, &params, &form) else {
            panic!("refused {text}");
        };
        assert_eq!((got.stock, got.rip, got.planed), (trim, None, None));
    }
}

#[test]
fn the_board_tool_previews_the_box_and_places_the_outline() {
    let (mut model, _, trim) = model();
    model
        .set_length_format(
            drydock_kernel::units::LengthFormat::Decimal {
                unit: drydock_kernel::units::Unit::Meter,
                decimals: 3,
            },
            &mut ModelEdit::new(),
        )
        .unwrap();
    // The first board item is the tool's stock.
    let plain = model.stock_items().next().unwrap().0;
    model
        .remove_stock_item(plain, &mut ModelEdit::new())
        .unwrap();
    let mut editor = Editor::new();
    editor.set_tool(Tool::Board);
    let mut camera = Camera::default();
    camera.set_standard_view(StandardView::Top);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::splat(-5.0),
            max: DVec3::splat(5.0),
        },
        800.0 / 600.0,
    );
    let view = Viewport {
        camera,
        size_px: (800.0, 600.0),
    };
    let keys = Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
    };
    let start = view.project(DVec3::new(0.5, 0.5, 0.0)).unwrap();
    let end = view.project(DVec3::new(2.5, 0.5, 0.0)).unwrap();
    editor.pointer_move(&mut model, &view, start, keys);
    editor.click(&mut model, &view, start, keys, 1);
    editor.pointer_move(&mut model, &view, end, keys);
    assert_eq!(editor.preview().len(), 12, "the bounding box");
    editor.click(&mut model, &view, end, keys, 1);
    let (definition, params) = model.board_definitions().next().expect("a board");
    assert_eq!(params.stock(), trim);
    let geometry = model
        .body(BodyId::Definition(definition))
        .unwrap()
        .geometry();
    assert_eq!(
        (
            geometry.vertex_count(),
            geometry.edge_count(),
            geometry.face_count()
        ),
        (10, 15, 7)
    );
    assert_eq!(model.root().instances().count(), 1);
}
