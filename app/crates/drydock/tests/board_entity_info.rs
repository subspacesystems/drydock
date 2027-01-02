// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Entity Info for boards and panels, the editor's edit of their values, and the freeform
//! question geometry tools ask first (`docs/specs/m14-board-entity-info.md`).

use drydock::board_info::{BoardForm, BoardInfo, board_form_params, board_info};
use drydock::editor::*;
use drydock::entity_info::{EntityInfoPanel, InfoAction, entity_info_panel};
use drydock::freeform::{FREEFORM_LABEL, FreeformQuestion, freeform_dialog, freeform_message};
use drydock::input::{EditKey, Modifiers, Tool};
use drydock_kernel::board::{BoardParams, EndCut, PanelParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::units::{LengthFormat, Unit, format_with};
use drydock_view::{Bounds, Camera, Projection, StandardView};
use eframe::egui::{self, Key, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec2, DVec3};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};

fn mm() -> LengthFormat {
    LengthFormat::Decimal {
        unit: Unit::Millimeter,
        decimals: 0,
    }
}

/// A model in millimeters.
fn model_mm() -> Model {
    let mut model = Model::new();
    model
        .set_length_format(mm(), &mut ModelEdit::new())
        .unwrap();
    model
}

fn add(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

/// 2x4, 38 mm by 89 mm.
fn two_by_four(model: &mut Model) -> StockId {
    add(model, StockItem::board("2x4", 0.038, 0.089))
}

/// 1x6, 19 mm by 140 mm: wider and thinner than the 2x4.
fn one_by_six(model: &mut Model) -> StockId {
    add(model, StockItem::board("1x6", 0.019, 0.140))
}

/// 1x2, 19 mm by 38 mm: narrower than the 2x4.
fn one_by_two(model: &mut Model) -> StockId {
    add(model, StockItem::board("1x2", 0.019, 0.038))
}

/// Birch ply, 18 mm, sheet 2400 by 1200 mm.
fn ply(model: &mut Model) -> StockId {
    add(model, StockItem::sheet("Birch ply", 0.018, 2.4, 1.2))
}

fn board_at(model: &mut Model, params: BoardParams) -> InstanceId {
    model
        .add_board(
            BodyId::Root,
            &PartParams::Board(params),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap()
}

fn panel_at(model: &mut Model, stock: StockId, length: f64, width: f64) -> InstanceId {
    model
        .add_board(
            BodyId::Root,
            &PartParams::Panel(PanelParams::new(stock, length, width)),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap()
}

fn definition_of(model: &Model, instance: InstanceId) -> DefinitionId {
    model
        .root()
        .instance(instance)
        .expect("instance in the root")
        .definition
}

fn params_of(model: &Model, instance: InstanceId) -> PartParams {
    model
        .board_params(definition_of(model, instance))
        .expect("a board")
        .clone()
}

fn board_values(p: &PartParams) -> &BoardParams {
    match p {
        PartParams::Board(b) => b,
        PartParams::Panel(_) => panic!("a panel"),
    }
}

fn info_of(model: &Model, instance: InstanceId) -> BoardInfo {
    board_info(model, BodyId::Root, &[Entity::Instance(instance)]).expect("a board is selected")
}

// -- board_info ---------------------------------------------------------------------------

#[test]
fn board_info_needs_exactly_one_board_or_panel() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let sheet = ply(&mut model);
    let a = board_at(&mut model, BoardParams::new(oak, 1.0));
    let b = panel_at(&mut model, sheet, 1.0, 0.5);
    let info = board_info(&model, BodyId::Root, &[Entity::Instance(a)]).unwrap();
    assert_eq!(info.instance, a);
    assert_eq!(info.definition, definition_of(&model, a));
    assert_eq!(info.params, params_of(&model, a));
    assert!(matches!(
        board_info(&model, BodyId::Root, &[Entity::Instance(b)])
            .unwrap()
            .params,
        PartParams::Panel(_)
    ));
    assert!(board_info(&model, BodyId::Root, &[]).is_none());
    assert!(
        board_info(
            &model,
            BodyId::Root,
            &[Entity::Instance(a), Entity::Instance(b)]
        )
        .is_none()
    );
    // A board turned freeform is an ordinary component again.
    model
        .turn_freeform(definition_of(&model, a), &mut ModelEdit::new())
        .unwrap();
    assert!(board_info(&model, BodyId::Root, &[Entity::Instance(a)]).is_none());
}

// -- BoardForm::load ----------------------------------------------------------------------

#[test]
fn load_fills_every_field_from_the_values() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let mut params = BoardParams::new(oak, 1.2);
    params.rip = Some(0.06);
    params.planed = Some(0.03);
    params.ends = [EndCut::new(45.0, 0.0), EndCut::new(0.0, -22.5)];
    let instance = board_at(&mut model, params);
    let info = info_of(&model, instance);
    let mut form = BoardForm {
        error: Some("old".to_string()),
        ..BoardForm::default()
    };
    form.load(&model, &info);
    assert_eq!(form.stock, Some(oak));
    assert_eq!(form.length, format_with(1.2, mm()));
    assert_eq!(form.rip, format_with(0.06, mm()));
    assert_eq!(form.planed, format_with(0.03, mm()));
    assert_eq!(form.miter, ["45".to_string(), "0".to_string()]);
    assert_eq!(form.bevel, ["0".to_string(), "-22.5".to_string()]);
    assert_eq!(form.error, None);
    assert_eq!(form.shown, Some((instance, info.params.clone())));
}

#[test]
fn load_leaves_rip_and_planed_blank_when_unset_and_fills_a_panel() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let sheet = ply(&mut model);
    let board = board_at(&mut model, BoardParams::new(oak, 1.0));
    let mut form = BoardForm::default();
    form.load(&model, &info_of(&model, board));
    assert_eq!(form.rip, "");
    assert_eq!(form.planed, "");
    let panel = panel_at(&mut model, sheet, 1.5, 0.6);
    form.load(&model, &info_of(&model, panel));
    assert_eq!(form.stock, Some(sheet));
    assert_eq!(form.length, format_with(1.5, mm()));
    assert_eq!(form.width, format_with(0.6, mm()));
}

// -- board_form_params --------------------------------------------------------------------

/// A loaded form for a plain 1 m 2x4 and the model it is in.
fn plain_board() -> (Model, StockId, BoardInfo, BoardForm) {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let instance = board_at(&mut model, BoardParams::new(oak, 1.0));
    let info = info_of(&model, instance);
    let mut form = BoardForm::default();
    form.load(&model, &info);
    (model, oak, info, form)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn an_untouched_form_gives_the_same_values_back() {
    let (model, _, info, form) = plain_board();
    let got = board_form_params(&model, &info.params, &form).unwrap();
    assert!(drydock_kernel::board::params_match(&got, &info.params));
}

#[test]
fn lengths_are_read_in_the_models_unit() {
    let (model, _, info, mut form) = plain_board();
    form.length = "1500".to_string();
    form.rip = "60".to_string();
    form.planed = "30".to_string();
    form.miter = ["45".to_string(), "".to_string()];
    form.bevel = ["".to_string(), "-10°".to_string()];
    let got = board_form_params(&model, &info.params, &form).unwrap();
    let b = board_values(&got);
    assert!(near(b.length, 1.5));
    assert!(near(b.rip.unwrap(), 0.06));
    assert!(near(b.planed.unwrap(), 0.03));
    assert_eq!(b.ends[0], EndCut::new(45.0, 0.0));
    assert_eq!(b.ends[1], EndCut::new(0.0, -10.0));
    // A unit typed out wins over the model's.
    form.length = "2 m".to_string();
    let got = board_form_params(&model, &info.params, &form).unwrap();
    assert!(near(board_values(&got).length, 2.0));
}

#[test]
fn blank_or_full_size_rip_and_planed_mean_unset() {
    let (model, _, info, mut form) = plain_board();
    form.rip = "".to_string();
    form.planed = "".to_string();
    let b = board_values(&board_form_params(&model, &info.params, &form).unwrap()).clone();
    assert_eq!((b.rip, b.planed), (None, None));
    form.rip = "89".to_string();
    form.planed = "38".to_string();
    let b = board_values(&board_form_params(&model, &info.params, &form).unwrap()).clone();
    assert_eq!(
        (b.rip, b.planed),
        (None, None),
        "the stock's own size is unset"
    );
}

#[test]
fn the_stock_field_replaces_the_stock() {
    let (mut model, _, info, mut form) = plain_board();
    let wide = one_by_six(&mut model);
    form.stock = Some(wide);
    let got = board_form_params(&model, &info.params, &form).unwrap();
    assert_eq!(got.stock(), wide);
    assert!(near(board_values(&got).length, 1.0));
}

fn refusal(form_edit: impl FnOnce(&mut BoardForm)) -> String {
    let (model, _, info, mut form) = plain_board();
    form_edit(&mut form);
    board_form_params(&model, &info.params, &form).expect_err("refused")
}

#[test]
fn bad_text_is_refused_naming_the_field() {
    assert_eq!(
        refusal(|f| f.length = "abc".into()),
        "Length isn't a valid number."
    );
    assert_eq!(
        refusal(|f| f.length = "".into()),
        "Length isn't a valid number."
    );
    assert_eq!(
        refusal(|f| f.rip = "wide".into()),
        "Rip width isn't a valid number."
    );
    assert_eq!(
        refusal(|f| f.planed = "x".into()),
        "Planed thickness isn't a valid number."
    );
    assert_eq!(
        refusal(|f| f.miter[0] = "x".into()),
        "Start miter isn't a valid number."
    );
    assert_eq!(
        refusal(|f| f.bevel[1] = "x".into()),
        "End bevel isn't a valid number."
    );
}

#[test]
fn values_out_of_range_are_refused_with_a_reason() {
    assert_eq!(
        refusal(|f| f.length = "0".into()),
        "Length must be more than zero."
    );
    assert_eq!(
        refusal(|f| f.rip = "-5".into()),
        "Rip width must be more than zero."
    );
    assert_eq!(
        refusal(|f| f.planed = "0".into()),
        "Planed thickness must be more than zero."
    );
    assert_eq!(
        refusal(|f| f.rip = "100".into()),
        "Rip width is more than the stock's width."
    );
    assert_eq!(
        refusal(|f| f.planed = "40".into()),
        "Planed thickness is more than the stock's thickness."
    );
    assert_eq!(
        refusal(|f| f.miter[1] = "81".into()),
        "End miter can't be more than 80 degrees."
    );
    assert_eq!(
        refusal(|f| f.bevel[0] = "-90".into()),
        "Start bevel can't be more than 80 degrees."
    );
}

#[test]
fn the_first_problem_in_field_order_wins() {
    assert_eq!(
        refusal(|f| {
            f.rip = "100".into();
            f.length = "".into();
        }),
        "Length isn't a valid number."
    );
}

#[test]
fn the_stock_must_exist_and_be_the_right_kind() {
    let (mut model, _, info, mut form) = plain_board();
    let sheet = ply(&mut model);
    form.stock = Some(sheet);
    assert_eq!(
        board_form_params(&model, &info.params, &form).unwrap_err(),
        "Stock isn't a board item."
    );
    form.stock = Some(StockId(999));
    assert_eq!(
        board_form_params(&model, &info.params, &form).unwrap_err(),
        "Stock isn't a board item."
    );
}

#[test]
fn end_cuts_that_meet_are_refused() {
    let msg = refusal(|f| {
        f.length = "100".into();
        f.miter = ["80".into(), "-80".into()];
    });
    assert_eq!(msg, "Those values can't make a board.");
}

#[test]
fn a_panel_form_checks_the_sheet() {
    let mut model = model_mm();
    let sheet = ply(&mut model);
    let instance = panel_at(&mut model, sheet, 1.0, 0.5);
    let info = info_of(&model, instance);
    let mut form = BoardForm::default();
    form.load(&model, &info);
    form.length = "1800".to_string();
    form.width = "700".to_string();
    match board_form_params(&model, &info.params, &form).unwrap() {
        PartParams::Panel(p) => {
            assert!(near(p.length, 1.8));
            assert!(near(p.width, 0.7));
            assert_eq!(p.stock, sheet);
        }
        PartParams::Board(_) => panic!("a panel stays a panel"),
    }
    form.length = "2500".to_string();
    assert_eq!(
        board_form_params(&model, &info.params, &form).unwrap_err(),
        "Length is more than the sheet's length."
    );
    form.length = "1000".to_string();
    form.width = "1300".to_string();
    assert_eq!(
        board_form_params(&model, &info.params, &form).unwrap_err(),
        "Width is more than the sheet's width."
    );
    form.width = "".to_string();
    assert_eq!(
        board_form_params(&model, &info.params, &form).unwrap_err(),
        "Width isn't a valid number."
    );
    form.width = "500".to_string();
    form.stock = Some(two_by_four(&mut model));
    assert_eq!(
        board_form_params(&model, &info.params, &form).unwrap_err(),
        "Stock isn't a sheet item."
    );
}

// -- the rows in Entity Info --------------------------------------------------------------

struct Info {
    panel: EntityInfoPanel,
    model: Model,
    selection: Vec<Entity>,
    actions: Vec<InfoAction>,
}

fn info(model: Model, selection: Vec<Entity>) -> Harness<'static, Info> {
    let mut h = Harness::new_ui_state(
        |ui, s: &mut Info| {
            if let Some(action) =
                entity_info_panel(ui, &mut s.panel, &s.model, BodyId::Root, &s.selection)
            {
                s.actions.push(action);
            }
        },
        Info {
            panel: EntityInfoPanel::default(),
            model,
            selection,
            actions: vec![],
        },
    );
    h.run();
    h
}

fn field_value(h: &Harness<'_, Info>, label: &str) -> Option<String> {
    h.query_by_role_and_label(Role::TextInput, label)
        .and_then(|n| n.accesskit_node().value())
}

fn stock_box(h: &Harness<'_, Info>) -> Option<String> {
    h.query_by_role_and_label(Role::ComboBox, "Stock")
        .and_then(|n| n.accesskit_node().value())
}

/// Click the field and press Enter, so it commits.
fn commit(h: &mut Harness<'_, Info>, label: &str) {
    h.get_by_role_and_label(Role::TextInput, label).click();
    h.run();
    h.key_press(Key::Enter);
    h.run();
}

/// A board selected in the panel, with 2x4 and 1x6 and ply in the model.
fn board_panel(
    params: impl FnOnce(&mut BoardParams),
) -> (Harness<'static, Info>, StockId, InstanceId) {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let _ = one_by_six(&mut model);
    let _ = ply(&mut model);
    let mut p = BoardParams::new(oak, 1.2);
    params(&mut p);
    let instance = board_at(&mut model, p);
    (info(model, vec![Entity::Instance(instance)]), oak, instance)
}

#[test]
fn a_board_shows_its_fields() {
    let (h, _, _) = board_panel(|p| {
        p.rip = Some(0.06);
        p.ends[1] = EndCut::new(30.0, 0.0);
    });
    assert_eq!(stock_box(&h).as_deref(), Some("2x4"));
    assert_eq!(field_value(&h, "Length"), Some(format_with(1.2, mm())));
    assert_eq!(field_value(&h, "Rip width"), Some(format_with(0.06, mm())));
    assert_eq!(field_value(&h, "Planed thickness").as_deref(), Some(""));
    assert_eq!(field_value(&h, "Start miter").as_deref(), Some("0"));
    assert_eq!(field_value(&h, "Start bevel").as_deref(), Some("0"));
    assert_eq!(field_value(&h, "End miter").as_deref(), Some("30"));
    assert_eq!(field_value(&h, "End bevel").as_deref(), Some("0"));
    assert!(field_value(&h, "Width").is_none(), "a panel's field");
    assert!(
        h.query_by_label("Depth").is_none(),
        "the bounding box rows give way to the values"
    );
}

#[test]
fn the_board_stock_dropdown_lists_board_items_only() {
    let (mut h, _, _) = board_panel(|_| {});
    h.get_by_role_and_label(Role::ComboBox, "Stock").click();
    h.run();
    h.get_by_label("1x6");
    assert!(h.query_by_label("Birch ply").is_none());
}

#[test]
fn a_freeform_board_has_no_board_rows() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let instance = board_at(&mut model, BoardParams::new(oak, 1.0));
    model
        .turn_freeform(definition_of(&model, instance), &mut ModelEdit::new())
        .unwrap();
    let h = info(model, vec![Entity::Instance(instance)]);
    assert!(stock_box(&h).is_none());
    assert!(field_value(&h, "Rip width").is_none());
    h.get_by_label("Depth");
}

#[test]
fn enter_in_the_length_field_asks_for_the_new_length() {
    let (mut h, oak, instance) = board_panel(|_| {});
    h.state_mut().panel.board.length = "1500".to_string();
    h.run();
    assert!(
        h.state().actions.is_empty(),
        "nothing until the field is left"
    );
    commit(&mut h, "Length");
    let want = PartParams::Board(BoardParams::new(oak, 1.5));
    assert_eq!(
        h.state().actions,
        vec![InfoAction::SetBoard(instance, want)]
    );
}

#[test]
fn rip_and_planed_and_end_cuts_commit_too() {
    let (mut h, oak, instance) = board_panel(|_| {});
    h.state_mut().panel.board.rip = "60".to_string();
    h.run();
    commit(&mut h, "Rip width");
    h.state_mut().panel.board.planed = "30".to_string();
    h.run();
    commit(&mut h, "Planed thickness");
    h.state_mut().panel.board.miter[0] = "45".to_string();
    h.run();
    commit(&mut h, "Start miter");
    h.state_mut().panel.board.bevel[1] = "-15".to_string();
    h.run();
    commit(&mut h, "End bevel");
    let actions = h.state().actions.clone();
    assert!(!actions.is_empty());
    let InfoAction::SetBoard(id, PartParams::Board(last)) = actions.last().unwrap().clone() else {
        panic!("a board edit: {actions:?}");
    };
    assert_eq!(id, instance);
    assert_eq!(last.stock, oak);
    assert!(near(last.rip.unwrap(), 0.06));
    assert!(near(last.planed.unwrap(), 0.03));
    assert_eq!(last.ends[0], EndCut::new(45.0, 0.0));
    assert_eq!(last.ends[1], EndCut::new(0.0, -15.0));
}

#[test]
fn clearing_the_rip_field_means_full_width() {
    let (mut h, oak, instance) = board_panel(|p| p.rip = Some(0.06));
    h.state_mut().panel.board.rip = "".to_string();
    h.run();
    commit(&mut h, "Rip width");
    assert_eq!(
        h.state().actions,
        vec![InfoAction::SetBoard(
            instance,
            PartParams::Board(BoardParams::new(oak, 1.2))
        )]
    );
}

#[test]
fn leaving_a_field_unchanged_asks_for_nothing() {
    let (mut h, _, _) = board_panel(|p| p.rip = Some(0.06));
    commit(&mut h, "Length");
    commit(&mut h, "Rip width");
    assert!(h.state().actions.is_empty());
    assert_eq!(h.state().panel.board.error, None);
}

#[test]
fn a_refused_value_is_shown_inline_and_asks_for_nothing() {
    let (mut h, _, _) = board_panel(|_| {});
    h.state_mut().panel.board.rip = "100".to_string();
    h.run();
    commit(&mut h, "Rip width");
    assert!(h.state().actions.is_empty());
    assert_eq!(
        h.state().panel.board.error.as_deref(),
        Some("Rip width is more than the stock's width.")
    );
    h.get_by_label_contains("Rip width is more than the stock's width.");
    // The text stays as typed, and fixing it clears the message and asks.
    assert_eq!(field_value(&h, "Rip width").as_deref(), Some("100"));
    h.state_mut().panel.board.rip = "70".to_string();
    h.run();
    commit(&mut h, "Rip width");
    assert_eq!(h.state().panel.board.error, None);
    assert!(
        h.query_by_label_contains("Rip width is more than")
            .is_none()
    );
    assert_eq!(h.state().actions.len(), 1);
}

#[test]
fn escape_puts_every_field_back() {
    let (mut h, _, _) = board_panel(|_| {});
    h.state_mut().panel.board.length = "999".to_string();
    h.state_mut().panel.board.rip = "100".to_string();
    h.run();
    commit(&mut h, "Rip width");
    assert!(h.state().panel.board.error.is_some());
    h.get_by_role_and_label(Role::TextInput, "Length").click();
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(field_value(&h, "Length"), Some(format_with(1.2, mm())));
    assert_eq!(field_value(&h, "Rip width").as_deref(), Some(""));
    assert_eq!(h.state().panel.board.error, None);
    assert!(h.state().actions.is_empty());
}

#[test]
fn picking_other_stock_asks_for_it_and_the_current_one_does_nothing() {
    let (mut h, _, instance) = board_panel(|_| {});
    h.get_by_role_and_label(Role::ComboBox, "Stock").click();
    h.run();
    h.get_all_by_label("2x4").last().unwrap().click();
    h.run();
    assert!(h.state().actions.is_empty());
    h.get_by_role_and_label(Role::ComboBox, "Stock").click();
    h.run();
    h.get_by_label("1x6").click();
    h.run();
    let wide = h
        .state()
        .model
        .stock_items()
        .find(|(_, item)| item.name == "1x6")
        .map(|(id, _)| id)
        .unwrap();
    assert_eq!(
        h.state().actions,
        vec![InfoAction::SetBoard(
            instance,
            PartParams::Board(BoardParams::new(wide, 1.2))
        )]
    );
}

#[test]
fn stock_too_small_for_the_values_is_refused_inline() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let narrow = one_by_two(&mut model);
    let mut p = BoardParams::new(oak, 1.0);
    p.rip = Some(0.06);
    let instance = board_at(&mut model, p);
    let mut h = info(model, vec![Entity::Instance(instance)]);
    h.get_by_role_and_label(Role::ComboBox, "Stock").click();
    h.run();
    h.get_by_label("1x2").click();
    h.run();
    assert!(h.state().actions.is_empty());
    assert_eq!(
        h.state().panel.board.error.as_deref(),
        Some("Rip width is more than the stock's width.")
    );
    let _ = narrow;
}

#[test]
fn a_panel_shows_stock_length_and_width_and_commits_a_new_width() {
    let mut model = model_mm();
    let _ = two_by_four(&mut model);
    let sheet = ply(&mut model);
    let thin = add(&mut model, StockItem::sheet("Hardboard", 0.003, 2.4, 1.2));
    let instance = panel_at(&mut model, sheet, 1.5, 0.6);
    let mut h = info(model, vec![Entity::Instance(instance)]);
    assert_eq!(stock_box(&h).as_deref(), Some("Birch ply"));
    assert_eq!(field_value(&h, "Length"), Some(format_with(1.5, mm())));
    assert_eq!(field_value(&h, "Width"), Some(format_with(0.6, mm())));
    assert!(field_value(&h, "Rip width").is_none());
    assert!(field_value(&h, "Start miter").is_none());
    h.get_by_role_and_label(Role::ComboBox, "Stock").click();
    h.run();
    h.get_by_label("Hardboard");
    assert!(h.query_by_label("2x4").is_none(), "sheet items only");
    h.key_press(Key::Escape);
    h.run();
    h.state_mut().panel.board.width = "800".to_string();
    h.run();
    commit(&mut h, "Width");
    assert_eq!(
        h.state().actions,
        vec![InfoAction::SetBoard(
            instance,
            PartParams::Panel(PanelParams::new(sheet, 1.5, 0.8))
        )]
    );
    let _ = thin;
}

// -- Editor::set_board_params -------------------------------------------------------------

#[test]
fn an_edit_is_one_labelled_undo_step_and_regenerates_the_board() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let instance = board_at(&mut model, BoardParams::new(oak, 1.0));
    let before = definition_of(&model, instance);
    let mut editor = Editor::new();
    editor.select(vec![Entity::Instance(instance)]);
    let want = PartParams::Board(BoardParams::new(oak, 1.4));
    assert!(editor.set_board_params(&mut model, instance, &want));
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Edit Board"));
    assert_eq!(params_of(&model, instance), want);
    assert!(
        model.definition(before).is_none(),
        "nothing uses the old definition any more"
    );
    assert_eq!(editor.selection(), &[Entity::Instance(instance)]);
    editor.key(EditKey::Undo, &mut model);
    assert_eq!(definition_of(&model, instance), before);
    assert_eq!(
        params_of(&model, instance),
        PartParams::Board(BoardParams::new(oak, 1.0))
    );
    editor.key(EditKey::Redo, &mut model);
    assert_eq!(params_of(&model, instance), want);
}

#[test]
fn editing_one_of_two_identical_boards_leaves_the_other() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let a = board_at(&mut model, BoardParams::new(oak, 1.0));
    let b = board_at(&mut model, BoardParams::new(oak, 1.0));
    assert_eq!(definition_of(&model, a), definition_of(&model, b), "shared");
    let shared = definition_of(&model, a);
    let mut editor = Editor::new();
    assert!(editor.set_board_params(
        &mut model,
        a,
        &PartParams::Board(BoardParams::new(oak, 2.0))
    ));
    assert_eq!(definition_of(&model, b), shared);
    assert!(near(board_values(&params_of(&model, b)).length, 1.0));
    assert!(near(board_values(&params_of(&model, a)).length, 2.0));
    // Making the other one match joins them again.
    assert!(editor.set_board_params(
        &mut model,
        b,
        &PartParams::Board(BoardParams::new(oak, 2.0))
    ));
    assert_eq!(definition_of(&model, a), definition_of(&model, b));
}

#[test]
fn the_same_values_are_no_step_and_a_panel_has_its_own_label() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let sheet = ply(&mut model);
    let a = board_at(&mut model, BoardParams::new(oak, 1.0));
    let p = panel_at(&mut model, sheet, 1.0, 0.5);
    let mut editor = Editor::new();
    let same = params_of(&model, a);
    assert!(!editor.set_board_params(&mut model, a, &same));
    assert_eq!(editor.undo_stack().undo_count(), 0);
    assert!(editor.set_board_params(
        &mut model,
        p,
        &PartParams::Panel(PanelParams::new(sheet, 1.0, 0.7))
    ));
    assert_eq!(editor.undo_stack().undo_label(), Some("Edit Panel"));
}

#[test]
fn a_refused_edit_changes_nothing_and_says_so() {
    let mut model = model_mm();
    let oak = two_by_four(&mut model);
    let sheet = ply(&mut model);
    let a = board_at(&mut model, BoardParams::new(oak, 1.0));
    let p = panel_at(&mut model, sheet, 1.0, 0.5);
    let mut editor = Editor::new();
    let mut too_wide = BoardParams::new(oak, 1.0);
    too_wide.rip = Some(0.5);
    assert!(!editor.set_board_params(&mut model, a, &PartParams::Board(too_wide)));
    assert_eq!(editor.message(), Some("Can't change that board"));
    assert_eq!(editor.undo_stack().undo_count(), 0);
    assert!(near(board_values(&params_of(&model, a)).length, 1.0));
    assert!(!editor.set_board_params(
        &mut model,
        p,
        &PartParams::Panel(PanelParams::new(sheet, 9.0, 0.5))
    ));
    assert_eq!(editor.message(), Some("Can't change that panel"));
    assert_eq!(editor.undo_stack().undo_count(), 0);
}

// -- the freeform question ----------------------------------------------------------------

fn view() -> Viewport {
    let mut camera = Camera::default();
    camera.set_standard_view(StandardView::Top);
    camera.projection = Projection::Parallel;
    camera.zoom_extents(
        &Bounds {
            min: DVec3::new(-0.2, -0.2, -0.1),
            max: DVec3::new(2.2, 1.2, 0.2),
        },
        800.0 / 600.0,
    );
    Viewport {
        camera,
        size_px: (800.0, 600.0),
    }
}

struct World {
    model: Model,
    editor: Editor,
    view: Viewport,
    stock: StockId,
    instance: InstanceId,
    definition: DefinitionId,
}

impl World {
    /// A 2 m 2x4 at the origin, opened for editing, with `tool` picked.
    fn board(tool: Tool) -> World {
        let mut model = model_mm();
        let stock = two_by_four(&mut model);
        let instance = board_at(&mut model, BoardParams::new(stock, 2.0));
        World::open(model, stock, instance, tool)
    }

    /// A 2 m by 1 m panel of ply at the origin, opened for editing.
    fn panel(tool: Tool) -> World {
        let mut model = model_mm();
        let stock = ply(&mut model);
        let instance = panel_at(&mut model, stock, 2.0, 1.0);
        World::open(model, stock, instance, tool)
    }

    fn open(model: Model, stock: StockId, instance: InstanceId, tool: Tool) -> World {
        let definition = definition_of(&model, instance);
        let mut editor = Editor::new();
        assert!(editor.open_instance(&model, instance));
        editor.set_tool(tool);
        World {
            model,
            editor,
            view: view(),
            stock,
            instance,
            definition,
        }
    }

    fn px(&self, p: DVec3) -> DVec2 {
        self.view.project(p).expect("visible")
    }

    fn click(&mut self, p: DVec3) -> bool {
        let c = self.px(p);
        self.editor
            .pointer_move(&mut self.model, &self.view, c, NONE);
        self.editor.click(&mut self.model, &self.view, c, NONE, 1)
    }

    /// The middle of the top face: of the board (2 m by 89 mm by 38 mm) or the panel.
    fn top_middle(&self, panel: bool) -> DVec3 {
        if panel {
            DVec3::new(1.0, 0.5, 0.018)
        } else {
            DVec3::new(1.0, 0.0445, 0.038)
        }
    }

    fn steps(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }

    fn faces(&self) -> usize {
        self.model
            .body(BodyId::Definition(self.definition))
            .expect("the definition's body")
            .geometry()
            .faces()
            .count()
    }

    fn parametric(&self) -> bool {
        self.model.is_parametric(self.definition)
    }
}

#[test]
fn push_pull_inside_a_board_asks_first_and_changes_nothing_yet() {
    let mut w = World::board(Tool::PushPull);
    let at = w.top_middle(false);
    let faces = w.faces();
    assert!(!w.click(at), "held: the model hasn't changed");
    assert_eq!(
        w.editor.freeform_question(),
        Some(FreeformQuestion {
            definition: w.definition,
            panel: false,
            several: None,
        })
    );
    assert!(w.parametric());
    assert_eq!(w.steps(), 0);
    assert_eq!(w.faces(), faces);
    assert_eq!(w.editor.pushpull_face(), None, "the tool hasn't started");
}

#[test]
fn yes_makes_the_board_freeform_keeping_its_stock_and_goes_on() {
    let mut w = World::board(Tool::PushPull);
    let at = w.top_middle(false);
    w.click(at);
    assert!(w.editor.answer_freeform(&mut w.model, true));
    assert!(!w.parametric());
    assert_eq!(
        w.model.made_from(w.definition),
        Some(w.stock),
        "keeps its stock"
    );
    assert_eq!(w.steps(), 1);
    assert_eq!(w.editor.undo_stack().undo_label(), Some(FREEFORM_LABEL));
    assert_eq!(w.editor.freeform_question(), None);
    assert!(
        w.editor.pushpull_face().is_some(),
        "the held click went on to start the push"
    );
    // One undo brings the parameters back.
    w.editor.key(EditKey::Cancel, &mut w.model);
    w.editor.key(EditKey::Undo, &mut w.model);
    assert!(w.parametric());
}

#[test]
fn no_cancels_the_action_and_the_next_click_asks_again() {
    let mut w = World::board(Tool::PushPull);
    let at = w.top_middle(false);
    w.click(at);
    assert!(!w.editor.answer_freeform(&mut w.model, false));
    assert!(w.parametric());
    assert_eq!(w.steps(), 0);
    assert_eq!(w.editor.freeform_question(), None);
    assert_eq!(w.editor.pushpull_face(), None);
    w.click(at);
    assert!(w.editor.freeform_question().is_some());
}

#[test]
fn answering_with_no_question_does_nothing() {
    let mut w = World::board(Tool::PushPull);
    assert!(!w.editor.answer_freeform(&mut w.model, true));
    assert!(w.parametric());
    assert_eq!(w.steps(), 0);
}

#[test]
fn while_the_question_waits_other_clicks_are_ignored() {
    let mut w = World::board(Tool::PushPull);
    let at = w.top_middle(false);
    w.click(at);
    assert!(!w.click(at));
    assert!(w.editor.freeform_question().is_some());
    assert_eq!(w.editor.pushpull_face(), None);
}

#[test]
fn a_panel_asks_with_panel_in_the_text() {
    let mut w = World::panel(Tool::PushPull);
    let at = w.top_middle(true);
    w.click(at);
    let q = w.editor.freeform_question().expect("a question");
    assert!(q.panel);
    assert_eq!(
        freeform_message(&q),
        "Make this panel freeform? It keeps its stock but loses its parameters."
    );
    assert_eq!(
        freeform_message(&FreeformQuestion {
            definition: q.definition,
            panel: false,
            several: None,
        }),
        "Make this board freeform? It keeps its stock but loses its parameters."
    );
}

#[test]
fn offset_follow_me_and_move_ask_too() {
    for tool in [Tool::Offset, Tool::FollowMe, Tool::Move] {
        let mut w = World::panel(tool);
        let at = w.top_middle(true);
        w.click(at);
        assert!(
            w.editor.freeform_question().is_some(),
            "{tool:?} asks inside a panel"
        );
        assert!(w.parametric());
        assert_eq!(w.steps(), 0);
        w.editor.answer_freeform(&mut w.model, true);
        assert!(!w.parametric(), "{tool:?}: yes turns it freeform");
    }
}

#[test]
fn offset_goes_on_after_yes() {
    let mut w = World::panel(Tool::Offset);
    let at = w.top_middle(true);
    w.click(at);
    w.editor.answer_freeform(&mut w.model, true);
    assert!(w.editor.offset_face().is_some());
}

#[test]
fn the_eraser_asks_and_after_yes_erases() {
    let mut w = World::panel(Tool::Erase);
    let faces = w.faces();
    // The front edge of the top face.
    let edge = DVec3::new(1.0, 0.0, 0.018);
    assert!(!w.click(edge));
    assert!(w.editor.freeform_question().is_some());
    assert_eq!(w.faces(), faces);
    assert!(w.editor.answer_freeform(&mut w.model, true));
    assert!(!w.parametric());
    assert!(w.faces() < faces, "the held erase happened");
}

#[test]
fn delete_with_a_selection_inside_a_board_asks_too() {
    let mut w = World::panel(Tool::Select);
    let face = w
        .model
        .body(BodyId::Definition(w.definition))
        .unwrap()
        .geometry()
        .faces()
        .next()
        .map(|(id, _)| id)
        .unwrap();
    w.editor.select(vec![Entity::Face(face)]);
    let faces = w.faces();
    assert!(!w.editor.erase_selection(&mut w.model));
    assert!(w.editor.freeform_question().is_some());
    assert_eq!(w.faces(), faces);
    assert!(w.editor.answer_freeform(&mut w.model, true));
    assert!(w.faces() < faces);
    assert!(!w.parametric());
}

#[test]
fn clicking_empty_space_or_selecting_does_not_ask() {
    let mut w = World::board(Tool::PushPull);
    w.click(DVec3::new(1.0, 1.1, 0.0));
    assert_eq!(w.editor.freeform_question(), None);
    let mut w = World::board(Tool::Select);
    let at = w.top_middle(false);
    w.click(at);
    assert_eq!(w.editor.freeform_question(), None);
    assert!(w.parametric());
}

#[test]
fn changing_tool_drops_the_question() {
    let mut w = World::board(Tool::PushPull);
    let at = w.top_middle(false);
    w.click(at);
    w.editor.set_tool(Tool::Select);
    assert_eq!(w.editor.freeform_question(), None);
    assert!(w.parametric());
}

#[test]
fn a_freeform_component_never_asks() {
    let mut w = World::board(Tool::PushPull);
    w.model
        .turn_freeform(w.definition, &mut ModelEdit::new())
        .unwrap();
    let at = w.top_middle(false);
    w.click(at);
    assert_eq!(w.editor.freeform_question(), None);
    assert!(w.editor.pushpull_face().is_some());
}

#[test]
fn a_tool_on_the_board_from_outside_does_not_ask() {
    let mut model = model_mm();
    let stock = two_by_four(&mut model);
    let instance = board_at(&mut model, BoardParams::new(stock, 2.0));
    let mut editor = Editor::new();
    editor.set_tool(Tool::Move);
    let view = view();
    let c = view.project(DVec3::new(1.0, 0.0445, 0.038)).unwrap();
    editor.pointer_move(&mut model, &view, c, NONE);
    editor.click(&mut model, &view, c, NONE, 1);
    assert_eq!(editor.freeform_question(), None);
    assert!(model.is_parametric(definition_of(&model, instance)));
}

#[test]
fn yes_on_a_shared_definition_frees_every_copy() {
    let mut model = model_mm();
    let stock = two_by_four(&mut model);
    let a = board_at(&mut model, BoardParams::new(stock, 2.0));
    let b = model
        .add_board(
            BodyId::Root,
            &PartParams::Board(BoardParams::new(stock, 2.0)),
            DMat4::from_translation(DVec3::new(0.0, 3.0, 0.0)),
            &mut ModelEdit::new(),
        )
        .unwrap();
    let mut w = World::open(model, stock, a, Tool::PushPull);
    let at = w.top_middle(false);
    w.click(at);
    w.editor.answer_freeform(&mut w.model, true);
    assert!(!w.model.is_parametric(definition_of(&w.model, b)));
    let _ = w.instance;
}

// -- the dialog ---------------------------------------------------------------------------

struct Ask {
    question: FreeformQuestion,
    answers: Vec<Option<bool>>,
}

fn dialog(panel: bool) -> Harness<'static, Ask> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(
            |ui, s: &mut Ask| {
                let answer = freeform_dialog(ui.ctx(), &s.question);
                s.answers.push(answer);
            },
            Ask {
                question: FreeformQuestion {
                    definition: DefinitionId(1),
                    panel,
                    several: None,
                },
                answers: vec![],
            },
        );
    h.run();
    h
}

fn button<'a>(h: &'a Harness<'_, Ask>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::Button, label)
}

#[test]
fn the_dialog_states_the_question_and_offers_two_buttons() {
    let h = dialog(false);
    h.get_by_label("Make this board freeform? It keeps its stock but loses its parameters.");
    button(&h, "Make Freeform");
    button(&h, "Cancel");
    assert!(h.state().answers.iter().all(Option::is_none));
    let h = dialog(true);
    h.get_by_label("Make this panel freeform? It keeps its stock but loses its parameters.");
}

#[test]
fn make_freeform_answers_yes_and_cancel_no() {
    let mut h = dialog(false);
    button(&h, "Make Freeform").click();
    h.run();
    assert!(h.state().answers.contains(&Some(true)));
    let mut h = dialog(false);
    button(&h, "Cancel").click();
    h.run();
    assert!(h.state().answers.contains(&Some(false)));
    assert!(!h.state().answers.contains(&Some(true)));
}

#[test]
fn escape_answers_no() {
    let mut h = dialog(false);
    h.key_press(Key::Escape);
    h.run();
    assert!(h.state().answers.contains(&Some(false)));
}

// -- the guide ----------------------------------------------------------------------------

#[test]
fn the_stock_page_explains_the_board_fields_and_freeform() {
    let page = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/guide/stock.md"),
    )
    .expect("docs/guide/stock.md exists");
    for needle in [
        "Rip width",
        "Planed thickness",
        "Entity Info",
        "miter",
        "bevel",
        "freeform",
        "Make this board freeform?",
    ] {
        assert!(
            page.contains(needle),
            "the Stock page doesn't mention {needle}"
        );
    }
}
