// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Stock window, the Editor's stock edits and the Made from field of Entity Info
//! (`docs/specs/m14-stock-ui.md`), driven with egui_kittest.

mod cutlist_ui_common;

use std::cell::RefCell;
use std::rc::Rc;

use cutlist_ui_common::{board, definition, mesh_in, place_root};
use drydock::chrome::{MenuState, menu_bar};
use drydock::editor::Editor;
use drydock::entity_info::{
    EntityInfoPanel, InfoAction, entity_info_panel, made_from_label, made_from_state,
};
use drydock::input::{Action, EditKey};
use drydock::look;
use drydock::solid_ui::solid_status;
use drydock::stock_ui::{StockDialog, StockEvent, StockForm, source_line, stock_table, stock_ui};
use drydock::viewstate::{Effect, ViewState};
use drydock_kernel::board::BoardParams;
use drydock_kernel::meta::Source;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::*;
use drydock_kernel::units::{LengthFormat, Unit};
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec3};

fn mm() -> LengthFormat {
    LengthFormat::Decimal {
        unit: Unit::Millimeter,
        decimals: 0,
    }
}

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

fn oak(model: &mut Model) -> StockId {
    add(model, StockItem::board("Oak 1x4", 0.019, 0.089))
}

fn ply(model: &mut Model) -> StockId {
    add(model, StockItem::sheet("Birch ply", 0.018, 2.4, 1.2))
}

/// A solid component (a box) placed in the root.
fn solid_part(model: &mut Model, name: &str) -> (DefinitionId, InstanceId) {
    let (def, _) = board(model, name, DVec3::new(0.3, 0.1, 0.02));
    let instance = place_root(model, def, DMat4::IDENTITY);
    (def, instance)
}

/// A component with one lone face: not a solid.
fn open_part(model: &mut Model) -> (DefinitionId, InstanceId) {
    let def = definition(model, "Lid", false);
    mesh_in(
        model,
        BodyId::Definition(def),
        &[
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ],
        &[&[0, 1, 2, 3]],
    );
    let instance = place_root(model, def, DMat4::IDENTITY);
    (def, instance)
}

// -- menu ---------------------------------------------------------------------------------

#[test]
fn the_make_menu_has_stock_and_it_asks_the_app() {
    let seen: Rc<RefCell<Vec<Action>>> = Rc::default();
    let sink = seen.clone();
    let state = MenuState::default();
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(800.0, 1200.0))
        .build_ui(move |ui| {
            if let Some(action) = menu_bar(ui, &state) {
                sink.borrow_mut().push(action);
            }
        });
    h.run();
    h.get_by_label("Make").click();
    h.run();
    h.get_by_label("Stock...").click();
    h.run();
    assert_eq!(*seen.borrow(), vec![Action::Stock]);
    assert_eq!(
        ViewState::new().apply(Action::Stock, (800.0, 600.0)),
        Effect::Stock
    );
}

// -- the form's data ------------------------------------------------------------------------

#[test]
fn new_forms_start_with_defaults() {
    let board = StockForm::new_board(Unit::Millimeter);
    assert!(!board.sheet);
    assert_eq!(board.editing, None);
    assert_eq!((board.name.as_str(), board.nominal.as_str()), ("", ""));
    assert_eq!((board.thickness, board.width), (0.019, 0.089));
    assert!(board.lengths.is_empty());
    assert_eq!(board.grain, Grain::Length);
    assert_eq!((board.material, board.source.clone()), (None, None));

    let sheet = StockForm::new_sheet(Unit::Millimeter);
    assert!(sheet.sheet);
    assert_eq!(sheet.thickness, 0.019);
    assert_eq!(sheet.width, DEFAULT_SHEET_SIZE.x);
    assert_eq!(sheet.length, DEFAULT_SHEET_SIZE.y);
}

#[test]
fn new_forms_start_at_round_sizes_in_the_model_units() {
    for unit in [Unit::Inch, Unit::Foot] {
        let board = StockForm::new_board(unit);
        assert_eq!(
            (board.thickness, board.width),
            (0.01905, 0.0889),
            "{unit:?}"
        );
        assert!(!board.sheet);
        let sheet = StockForm::new_sheet(unit);
        assert_eq!(sheet.thickness, 0.01905, "{unit:?}");
        assert_eq!(sheet.width, DEFAULT_SHEET_SIZE.x);
        assert_eq!(sheet.length, DEFAULT_SHEET_SIZE.y);
        assert!(sheet.sheet);
    }
    for unit in [Unit::Millimeter, Unit::Centimeter, Unit::Meter] {
        let board = StockForm::new_board(unit);
        assert_eq!((board.thickness, board.width), (0.019, 0.089), "{unit:?}");
        assert_eq!(StockForm::new_sheet(unit).thickness, 0.019, "{unit:?}");
    }
}

#[test]
fn an_inch_board_from_the_defaults_has_exact_volume() {
    // 30 in of 3/4 x 3-1/2 in: 78.75 cubic inches, 0.21875 board feet (144 in3 per bf is 1/12 ft x 1 ft x 1 ft).
    let board = StockForm::new_board(Unit::Inch);
    let inch = 0.0254;
    let volume_in3 = board.thickness * board.width * (30.0 * inch) / (inch * inch * inch);
    assert!((volume_in3 - 78.75).abs() < 1e-9, "{volume_in3}");
}

#[test]
fn the_add_buttons_use_the_model_unit() {
    let mut model = Model::new();
    model
        .set_length_format(
            LengthFormat::Decimal {
                unit: Unit::Inch,
                decimals: 2,
            },
            &mut ModelEdit::new(),
        )
        .unwrap();
    let dialog = Rc::new(RefCell::new(StockDialog::default()));
    let shared = dialog.clone();
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(800.0, 600.0))
        .build_ui(move |ui| {
            stock_ui(ui, &mut shared.borrow_mut(), &model);
        });
    h.run();
    h.get_by_label("Add Board...").click();
    h.run();
    let form = dialog.borrow().form.clone().unwrap();
    assert_eq!((form.thickness, form.width), (0.01905, 0.0889));
    dialog.borrow_mut().form = None;
    h.run();
    h.get_by_label("Add Sheet...").click();
    h.run();
    let form = dialog.borrow().form.clone().unwrap();
    assert!(form.sheet);
    assert_eq!(form.thickness, 0.01905);
}

#[test]
fn the_form_makes_items_and_edit_reads_them_back() {
    let mut model = model_mm();
    let material = {
        let mut edit = ModelEdit::new();
        model.add_material(Material::new("Oak", [0.6, 0.4, 0.2, 1.0]), &mut edit)
    };
    let mut item = StockItem::board("  Oak 1x4 ", 0.019, 0.089);
    let mut form = StockForm::new_board(Unit::Millimeter);
    form.name = "  Oak 1x4 ".into();
    form.nominal = "1x4".into();
    form.lengths = vec![2.4, 1.8, 2.4];
    form.grain = Grain::Width;
    form.material = Some(material);
    item.name = "Oak 1x4".into();
    item.nominal = "1x4".into();
    item.kind = StockKind::Board {
        width: 0.089,
        lengths: vec![2.4, 1.8, 2.4],
    };
    item.grain = Grain::Width;
    item.material = Some(material);
    assert_eq!(form.problem(), None);
    assert_eq!(form.item(), Some(item.clone()));

    let id = add(&mut model, item.clone());
    let again = StockForm::edit(id, model.stock_item(id).unwrap());
    assert_eq!(again.editing, Some(id));
    assert_eq!(again.name, "Oak 1x4");
    assert_eq!(again.lengths, vec![2.4, 1.8, 2.4]);
    assert_eq!(again.item(), Some(item));

    let mut sheet = StockItem::sheet("Ply", 0.018, 2.4, 1.2);
    sheet.source = Some(Source::new("official", "ply-18", "2"));
    let form = StockForm::edit(StockId(7), &sheet);
    assert!(form.sheet);
    assert_eq!((form.length, form.width), (2.4, 1.2));
    assert_eq!(form.source, sheet.source);
    assert_eq!(form.item(), Some(sheet), "an edit keeps the source");
}

#[test]
fn the_form_says_what_is_wrong() {
    let mut form = StockForm::new_board(Unit::Millimeter);
    assert_eq!(form.problem(), Some("Enter a name."));
    assert_eq!(form.item(), None);
    form.name = " \t ".into();
    assert_eq!(form.problem(), Some("Enter a name."));
    form.name = "Pine".into();
    assert_eq!(form.problem(), None);

    form.thickness = 0.0;
    assert_eq!(form.problem(), Some("Thickness must be more than zero."));
    form.thickness = f64::NAN;
    assert_eq!(form.problem(), Some("Thickness must be more than zero."));
    form.thickness = 0.019;

    form.width = -1.0;
    assert_eq!(form.problem(), Some("Width must be more than zero."));
    form.width = 0.089;

    form.lengths = vec![2.4, 0.0];
    assert_eq!(form.problem(), Some("Each length must be more than zero."));
    form.lengths = vec![1.0; 64];
    assert_eq!(form.problem(), None);
    form.lengths = vec![1.0; 65];
    assert_eq!(form.problem(), Some("A board can list at most 64 lengths."));
    assert_eq!(form.item(), None);

    // A sheet's lengths list is not looked at; its length is.
    let mut sheet = StockForm::new_sheet(Unit::Millimeter);
    sheet.name = "Ply".into();
    sheet.lengths = vec![0.0; 100];
    assert_eq!(sheet.problem(), None);
    sheet.length = f64::INFINITY;
    assert_eq!(sheet.problem(), Some("Length must be more than zero."));
    sheet.length = 2.4;
    sheet.width = 0.0;
    assert_eq!(sheet.problem(), Some("Width must be more than zero."));
}

// -- the table as text --------------------------------------------------------------------

#[test]
fn the_table_lists_every_item_in_the_model_units() {
    let mut model = model_mm();
    let material = {
        let mut edit = ModelEdit::new();
        model.add_material(Material::new("Maple", [0.9, 0.8, 0.6, 1.0]), &mut edit)
    };
    let mut maple = StockItem::board("Maple 1x6", 0.019, 0.14);
    maple.kind = StockKind::Board {
        width: 0.14,
        lengths: vec![2.4, 3.0],
    };
    maple.material = Some(material);
    maple.grain = Grain::None;
    let a = add(&mut model, maple);
    let b = ply(&mut model);
    let c = oak(&mut model);
    let (def, _) = solid_part(&mut model, "Rail");
    model
        .set_made_from(def, Some(a), &mut ModelEdit::new())
        .unwrap();

    let table = stock_table(&model);
    assert_eq!(
        table.header,
        [
            "Name",
            "Type",
            "Thickness (mm)",
            "Width (mm)",
            "Length (mm)",
            "Grain",
            "Material",
            "Parts"
        ]
    );
    let rows: Vec<(StockId, Vec<&str>)> = table
        .rows
        .iter()
        .map(|r| (r.id, r.cells.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                a,
                vec![
                    "Maple 1x6",
                    "Board",
                    "19",
                    "140",
                    "2400, 3000",
                    "None",
                    "Maple",
                    "1"
                ]
            ),
            (
                b,
                vec![
                    "Birch ply",
                    "Sheet",
                    "18",
                    "1200",
                    "2400",
                    "Length",
                    "",
                    "0"
                ]
            ),
            (
                c,
                vec!["Oak 1x4", "Board", "19", "89", "Any", "Length", "", "0"]
            ),
        ]
    );
}

#[test]
fn architectural_headers_have_no_unit() {
    let mut model = Model::new();
    model
        .set_length_format(
            LengthFormat::Architectural { denominator: 8 },
            &mut ModelEdit::new(),
        )
        .unwrap();
    let table = stock_table(&model);
    assert_eq!(table.header[2..5], ["Thickness", "Width", "Length"]);
    assert!(table.rows.is_empty());
}

#[test]
fn a_source_line_only_for_items_with_a_source() {
    let mut item = StockItem::board("Oak", 0.019, 0.089);
    assert_eq!(source_line(&item), None);
    item.source = Some(Source::new("official", "oak-1x4", "3"));
    assert_eq!(
        source_line(&item).as_deref(),
        Some("Source: official / oak-1x4 (3)")
    );
}

// -- the window ---------------------------------------------------------------------------

struct State {
    dialog: StockDialog,
    model: Model,
    events: Vec<StockEvent>,
}

fn harness(model: Model) -> Harness<'static, State> {
    let mut h = Harness::new_ui_state(
        |ui, s: &mut State| {
            let event = stock_ui(ui, &mut s.dialog, &s.model);
            if event != StockEvent::None {
                s.events.push(event);
            }
        },
        State {
            dialog: StockDialog::default(),
            model,
            events: vec![],
        },
    );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

#[test]
fn an_empty_model_offers_add_and_nothing_to_edit() {
    let mut h = harness(model_mm());
    h.get_by_label("Add Board...");
    h.get_by_label("Add Sheet...");
    assert!(h.get_by_label("Edit...").accesskit_node().is_disabled());
    assert!(h.get_by_label("Remove").accesskit_node().is_disabled());
    for header in ["Name", "Type", "Thickness (mm)", "Parts"] {
        h.get_by_label(header);
    }
    assert_eq!(stock_table(&h.state().model).rows, vec![]);
    h.get_by_label("Edit...").click();
    h.run();
    assert!(h.state().events.is_empty());
}

#[test]
fn the_window_lists_the_items_and_a_click_selects_one() {
    let mut model = model_mm();
    let a = oak(&mut model);
    let b = ply(&mut model);
    let mut h = harness(model);
    h.get_by_label("Oak 1x4");
    h.get_by_label("Birch ply");
    h.get_by_label("2400");
    assert_eq!(h.state().dialog.selected, None);
    h.get_by_label("Birch ply").click();
    h.run();
    assert_eq!(h.state().dialog.selected, Some(b));
    h.get_by_label("Oak 1x4").click();
    h.run();
    assert_eq!(h.state().dialog.selected, Some(a));
    assert!(!h.get_by_label("Edit...").accesskit_node().is_disabled());
}

#[test]
fn the_selected_item_shows_its_nominal_and_its_source() {
    let mut model = model_mm();
    let mut item = StockItem::board("Oak 1x4", 0.019, 0.089);
    item.nominal = "1x4 S4S".into();
    item.source = Some(Source::new("official", "oak-1x4", "3"));
    let a = add(&mut model, item);
    let b = ply(&mut model);
    let mut h = harness(model);
    assert!(h.query_by_label_contains("Source:").is_none());
    h.state_mut().dialog.selected = Some(a);
    h.run();
    h.get_by_label("Source: official / oak-1x4 (3)");
    h.get_by_label("Nominal: 1x4 S4S");
    h.state_mut().dialog.selected = Some(b);
    h.run();
    assert!(h.query_by_label_contains("Source:").is_none());
}

#[test]
fn add_board_opens_the_form_and_ok_waits_for_a_name() {
    let mut h = harness(model_mm());
    h.get_by_label("Add Board...").click();
    h.run();
    let form = h.state().dialog.form.clone().expect("the form is open");
    assert!(!form.sheet && form.editing.is_none());
    for label in [
        "Name:",
        "Nominal:",
        "Thickness (mm):",
        "Width (mm):",
        "Grain:",
    ] {
        h.get_by_label(label);
    }
    assert!(h.query_by_label("Length (mm):").is_none());
    h.get_by_label("Enter a name.");
    assert!(h.get_by_label("OK").accesskit_node().is_disabled());

    h.get_by_role_and_label(Role::TextInput, "Name:").click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Name:")
        .type_text("Pine 2x4");
    h.run();
    assert_eq!(h.state().dialog.form.as_ref().unwrap().name, "Pine 2x4");
    assert!(h.query_by_label("Enter a name.").is_none());
    h.get_by_label("OK").click();
    h.run();
    let mut want = StockItem::board("Pine 2x4", 0.019, 0.089);
    want.nominal = String::new();
    assert_eq!(h.state().events, vec![StockEvent::Add(want)]);
    assert!(h.state().dialog.form.is_none(), "OK closes the form");
}

#[test]
fn add_sheet_shows_the_sheet_size_fields() {
    let mut h = harness(model_mm());
    h.get_by_label("Add Sheet...").click();
    h.run();
    assert!(h.state().dialog.form.as_ref().unwrap().sheet);
    for label in ["Thickness (mm):", "Width (mm):", "Length (mm):"] {
        h.get_by_label(label);
    }
    assert!(h.query_by_label("Add length").is_none());
    h.state_mut().dialog.form.as_mut().unwrap().name = "MDF".into();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let [StockEvent::Add(item)] = h.state().events.as_slice() else {
        panic!("{:?}", h.state().events);
    };
    assert_eq!(item.name, "MDF");
    assert_eq!(
        item.kind,
        StockKind::Sheet {
            length: DEFAULT_SHEET_SIZE.y,
            width: DEFAULT_SHEET_SIZE.x
        }
    );
}

#[test]
fn a_bad_size_disables_ok_and_says_why() {
    let mut h = harness(model_mm());
    h.get_by_label("Add Board...").click();
    h.run();
    {
        let form = h.state_mut().dialog.form.as_mut().unwrap();
        form.name = "Pine".into();
        form.thickness = 0.0;
    }
    h.run();
    h.get_by_label("Thickness must be more than zero.");
    assert!(h.get_by_label("OK").accesskit_node().is_disabled());
    h.get_by_label("OK").click();
    h.run();
    assert!(h.state().events.is_empty());
}

#[test]
fn board_lengths_are_added_and_removed_in_the_form() {
    let mut h = harness(model_mm());
    h.get_by_label("Add Board...").click();
    h.run();
    h.get_by_label("Add length").click();
    h.run();
    // The first one is 8 ft; the next copies the last.
    assert_eq!(
        h.state().dialog.form.as_ref().unwrap().lengths,
        vec![2.4384]
    );
    h.state_mut().dialog.form.as_mut().unwrap().lengths[0] = 1.8;
    h.run();
    h.get_by_label("Add length").click();
    h.run();
    assert_eq!(
        h.state().dialog.form.as_ref().unwrap().lengths,
        vec![1.8, 1.8]
    );
    assert_eq!(h.get_all_by_label("Remove length").count(), 2);
    h.get_all_by_label("Remove length").next().unwrap().click();
    h.run();
    assert_eq!(h.state().dialog.form.as_ref().unwrap().lengths, vec![1.8]);
}

#[test]
fn the_material_dropdown_lists_the_models_materials() {
    let mut model = model_mm();
    let material = {
        let mut edit = ModelEdit::new();
        model.add_material(Material::new("Walnut", [0.3, 0.2, 0.1, 1.0]), &mut edit)
    };
    let mut h = harness(model);
    h.get_by_label("Add Board...").click();
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Material:").click();
    h.run();
    h.get_by_label("Walnut").click();
    h.run();
    assert_eq!(
        h.state().dialog.form.as_ref().unwrap().material,
        Some(material)
    );
}

#[test]
fn edit_fills_the_form_and_ok_replaces_the_item_keeping_its_source() {
    let mut model = model_mm();
    let mut item = StockItem::sheet("Birch ply", 0.018, 2.4, 1.2);
    item.source = Some(Source::new("official", "birch-18", "1"));
    let id = add(&mut model, item);
    let mut h = harness(model);
    h.state_mut().dialog.selected = Some(id);
    h.run();
    h.get_by_label("Edit...").click();
    h.run();
    let form = h.state().dialog.form.clone().expect("the form is open");
    assert_eq!(form.editing, Some(id));
    assert_eq!(form.name, "Birch ply");
    assert!(form.sheet);
    h.state_mut().dialog.form.as_mut().unwrap().name = "Baltic birch".into();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let mut want = StockItem::sheet("Baltic birch", 0.018, 2.4, 1.2);
    want.nominal = "Birch ply".into();
    want.source = Some(Source::new("official", "birch-18", "1"));
    assert_eq!(h.state().events, vec![StockEvent::Set(id, want)]);
    assert!(h.state().dialog.form.is_none());
}

#[test]
fn cancel_closes_the_form_without_an_event() {
    let mut h = harness(model_mm());
    h.get_by_label("Add Board...").click();
    h.run();
    h.get_by_label("Cancel").click();
    h.run();
    assert!(h.state().dialog.form.is_none());
    assert!(h.state().events.is_empty());
}

#[test]
fn remove_asks_for_the_selected_item() {
    let mut model = model_mm();
    let a = oak(&mut model);
    let _ = ply(&mut model);
    let mut h = harness(model);
    h.state_mut().dialog.selected = Some(a);
    h.run();
    h.get_by_label("Remove").click();
    h.run();
    assert_eq!(h.state().events, vec![StockEvent::Remove(a)]);
}

#[test]
fn the_selection_goes_when_its_item_does() {
    let mut model = model_mm();
    let a = oak(&mut model);
    let mut h = harness(model);
    h.state_mut().dialog.selected = Some(a);
    h.run();
    h.state_mut()
        .model
        .remove_stock_item(a, &mut ModelEdit::new())
        .unwrap();
    h.run();
    assert_eq!(h.state().dialog.selected, None);
    assert!(h.get_by_label("Edit...").accesskit_node().is_disabled());
}

// -- the editor ---------------------------------------------------------------------------

#[test]
fn adding_an_item_is_one_undo_step() {
    let mut model = Model::new();
    let mut editor = Editor::new();
    let id = editor
        .add_stock_item(&mut model, StockItem::board("Oak", 0.019, 0.089))
        .expect("added");
    assert_eq!(model.stock_item(id).unwrap().name, "Oak");
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Add Stock"));
    editor.key(EditKey::Undo, &mut model);
    assert!(model.stock_item(id).is_none());
    editor.key(EditKey::Redo, &mut model);
    assert!(model.stock_item(id).is_some());
}

#[test]
fn a_bad_item_is_refused_with_a_message_and_no_step() {
    let mut model = Model::new();
    let mut editor = Editor::new();
    assert_eq!(
        editor.add_stock_item(&mut model, StockItem::board("", 0.019, 0.089)),
        None
    );
    assert!(editor.message().is_some());
    assert_eq!(editor.undo_stack().undo_count(), 0);
    assert_eq!(model.stock_items().count(), 0);
}

#[test]
fn editing_an_item_is_one_step_and_the_same_item_is_none() {
    let mut model = Model::new();
    let id = oak(&mut model);
    let mut editor = Editor::new();
    let same = model.stock_item(id).unwrap().clone();
    assert!(!editor.set_stock_item(&mut model, id, same));
    assert_eq!(editor.undo_stack().undo_count(), 0);

    let mut changed = model.stock_item(id).unwrap().clone();
    changed.name = "Red oak".into();
    assert!(editor.set_stock_item(&mut model, id, changed));
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Edit Stock"));
    assert_eq!(model.stock_item(id).unwrap().name, "Red oak");
    editor.key(EditKey::Undo, &mut model);
    assert_eq!(model.stock_item(id).unwrap().name, "Oak 1x4");

    let mut bad = model.stock_item(id).unwrap().clone();
    bad.thickness = 0.0;
    assert!(!editor.set_stock_item(&mut model, id, bad));
    assert!(editor.message().is_some());
    assert!(!editor.set_stock_item(&mut model, StockId(99), StockItem::board("x", 1.0, 1.0)));
}

#[test]
fn removing_an_item_clears_made_from_in_the_same_step() {
    let mut model = Model::new();
    let id = oak(&mut model);
    let (def, _) = solid_part(&mut model, "Rail");
    let mut editor = Editor::new();
    assert!(editor.set_made_from(&mut model, def, Some(id)));
    assert!(editor.remove_stock_item(&mut model, id));
    assert!(model.stock_item(id).is_none());
    assert_eq!(model.made_from(def), None);
    assert_eq!(editor.undo_stack().undo_count(), 2);
    assert_eq!(editor.undo_stack().undo_label(), Some("Remove Stock"));
    editor.key(EditKey::Undo, &mut model);
    assert!(model.stock_item(id).is_some());
    assert_eq!(model.made_from(def), Some(id));
    assert!(model.validate().is_empty());
    assert!(!editor.remove_stock_item(&mut model, StockId(99)));
}

#[test]
fn made_from_changes_are_single_labelled_steps() {
    let mut model = Model::new();
    let a = oak(&mut model);
    let b = ply(&mut model);
    let (def, _) = solid_part(&mut model, "Rail");
    let mut editor = Editor::new();

    assert!(
        !editor.set_made_from(&mut model, def, None),
        "nothing to clear"
    );
    assert_eq!(editor.undo_stack().undo_count(), 0);

    assert!(editor.set_made_from(&mut model, def, Some(a)));
    assert_eq!(editor.undo_stack().undo_label(), Some("Set Stock"));
    assert!(editor.set_made_from(&mut model, def, Some(b)));
    assert!(!editor.set_made_from(&mut model, def, Some(b)), "unchanged");
    assert!(editor.set_made_from(&mut model, def, None));
    assert_eq!(editor.undo_stack().undo_label(), Some("Clear Stock"));
    assert_eq!(editor.undo_stack().undo_count(), 3);
    assert_eq!(model.made_from(def), None);
    editor.key(EditKey::Undo, &mut model);
    assert_eq!(model.made_from(def), Some(b));

    assert!(!editor.set_made_from(&mut model, def, Some(StockId(99))));
    assert!(editor.message().is_some());
    assert!(!editor.set_made_from(&mut model, DefinitionId(99), Some(a)));
}

// -- Entity Info --------------------------------------------------------------------------

#[test]
fn made_from_state_follows_the_solid_check() {
    let mut model = Model::new();
    let a = oak(&mut model);
    let (def, solid) = solid_part(&mut model, "Rail");
    let (open_def, open) = open_part(&mut model);
    model
        .set_made_from(def, Some(a), &mut ModelEdit::new())
        .unwrap();

    let status = solid_status(&model, BodyId::Root, &[Entity::Instance(solid)]).unwrap();
    let state = made_from_state(&model, &status);
    assert_eq!(
        (state.definition, state.stock, state.enabled),
        (def, Some(a), true)
    );

    let status = solid_status(&model, BodyId::Root, &[Entity::Instance(open)]).unwrap();
    let state = made_from_state(&model, &status);
    assert_eq!(
        (state.definition, state.stock, state.enabled),
        (open_def, None, false)
    );
}

#[test]
fn a_board_is_not_made_from_here() {
    let mut model = Model::new();
    let a = oak(&mut model);
    let instance = model
        .add_board(
            BodyId::Root,
            &BoardParams::new(a, 1.0).into(),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap();
    let status = solid_status(&model, BodyId::Root, &[Entity::Instance(instance)]).unwrap();
    assert!(
        !made_from_state(&model, &status).enabled,
        "its stock is part of its parameters"
    );
}

#[test]
fn the_dropdown_text() {
    let mut model = Model::new();
    let a = oak(&mut model);
    assert_eq!(made_from_label(&model, None), "None");
    assert_eq!(made_from_label(&model, Some(a)), "Oak 1x4");
    assert_eq!(made_from_label(&model, Some(StockId(99))), "?");
}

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

fn made_from_box(h: &Harness<'_, Info>) -> Option<String> {
    h.query_by_role_and_label(Role::ComboBox, "Made from")
        .and_then(|n| n.accesskit_node().value())
}

#[test]
fn a_solid_part_has_a_made_from_dropdown_that_sets_its_stock() {
    let mut model = Model::new();
    let a = oak(&mut model);
    let _ = ply(&mut model);
    let (def, instance) = solid_part(&mut model, "Rail");
    let mut h = info(model, vec![Entity::Instance(instance)]);
    assert_eq!(made_from_box(&h).as_deref(), Some("None"));
    h.get_by_role_and_label(Role::ComboBox, "Made from").click();
    h.run();
    h.get_by_label("Birch ply");
    h.get_by_label("Oak 1x4").click();
    h.run();
    assert_eq!(
        h.state().actions,
        vec![InfoAction::SetMadeFrom(def, Some(a))]
    );
}

#[test]
fn the_dropdown_shows_the_current_stock_and_none_clears_it() {
    let mut model = Model::new();
    let a = oak(&mut model);
    let (def, instance) = solid_part(&mut model, "Rail");
    model
        .set_made_from(def, Some(a), &mut ModelEdit::new())
        .unwrap();
    let mut h = info(model, vec![Entity::Instance(instance)]);
    assert_eq!(made_from_box(&h).as_deref(), Some("Oak 1x4"));
    // Picking what is already chosen is not a change.
    h.get_by_role_and_label(Role::ComboBox, "Made from").click();
    h.run();
    h.get_all_by_label("Oak 1x4").last().unwrap().click();
    h.run();
    assert!(h.state().actions.is_empty());
    h.get_by_role_and_label(Role::ComboBox, "Made from").click();
    h.run();
    h.get_by_label("None").click();
    h.run();
    assert_eq!(h.state().actions, vec![InfoAction::SetMadeFrom(def, None)]);
}

#[test]
fn the_dropdown_is_disabled_for_something_that_is_not_a_solid() {
    let mut model = Model::new();
    let _ = oak(&mut model);
    let (_, open) = open_part(&mut model);
    let mut h = info(model, vec![Entity::Instance(open)]);
    let combo = h.get_by_role_and_label(Role::ComboBox, "Made from");
    assert!(combo.accesskit_node().is_disabled());
    combo.click();
    h.run();
    assert!(h.query_by_label("Oak 1x4").is_none());
    assert!(h.state().actions.is_empty());
}

#[test]
fn no_dropdown_without_exactly_one_group_or_component() {
    let mut model = Model::new();
    let _ = oak(&mut model);
    let (_, a) = solid_part(&mut model, "Rail");
    let (_, b) = solid_part(&mut model, "Stile");
    let h = info(model.clone(), vec![]);
    assert!(h.query_by_label("Made from").is_none());
    let h = info(model, vec![Entity::Instance(a), Entity::Instance(b)]);
    assert!(h.query_by_label("Made from").is_none());
}

// -- the guide ----------------------------------------------------------------------------

#[test]
fn the_guide_page_names_the_window_and_the_field() {
    let page = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/guide/stock.md"),
    )
    .expect("docs/guide/stock.md exists");
    for needle in [
        "Make > Stock",
        "Made from",
        "Entity Info",
        "Add Board",
        "Add Sheet",
    ] {
        assert!(
            page.contains(needle),
            "the Stock page doesn't mention {needle}"
        );
    }
    let summary = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/guide/SUMMARY.md"),
    )
    .unwrap();
    assert!(summary.contains("(stock.md)"));
}

#[test]
fn the_board_and_panel_tools_point_to_the_make_menu() {
    for text in [
        drydock::board_tool::NO_STOCK_TEXT,
        drydock::panel_tool::NO_STOCK_TEXT,
    ] {
        assert!(text.contains("Make > Stock"), "{text}");
    }
}
