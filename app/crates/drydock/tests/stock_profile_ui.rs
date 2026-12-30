// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Stock form with a profiled item (`docs/specs/m19-profile-stock.md`): the profile is
//! kept, and the thickness and width are read-only.

use drydock::look;
use drydock::stock_ui::{StockDialog, StockEvent, StockForm, stock_ui};
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use drydock_kernel::units::{LengthFormat, Unit};
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::DVec2;

const HINT: &str = "The profile sets the thickness and width.";

fn casing() -> StockItem {
    let mut item = StockItem::board("Casing", 0.019, 0.089);
    item.profile = Some(vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.089, 0.0),
        DVec2::new(0.089, 0.019),
        DVec2::new(0.0, 0.006),
    ]);
    item
}

struct State {
    dialog: StockDialog,
    model: Model,
    events: Vec<StockEvent>,
}

/// The Stock window with the form open on `item`, in a millimeter model.
fn editing(item: StockItem) -> (Harness<'static, State>, StockId) {
    let mut model = Model::new();
    let mut edit = ModelEdit::new();
    model
        .set_length_format(
            LengthFormat::Decimal {
                unit: Unit::Millimeter,
                decimals: 0,
            },
            &mut edit,
        )
        .unwrap();
    let id = model.add_stock_item(item, &mut edit).unwrap();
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
    h.state_mut().dialog.selected = Some(id);
    h.run();
    h.get_by_label("Edit...").click();
    h.run();
    (h, id)
}

/// Whether the number field whose label starts with `field` is disabled.
fn field_is_disabled(h: &Harness<'_, State>, field: &str) -> bool {
    let found: Vec<bool> = h
        .get_all_by_role(Role::SpinButton)
        .filter(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with(field))
        })
        .map(|node| node.accesskit_node().is_disabled())
        .collect();
    assert_eq!(found.len(), 1, "fields labelled {field}");
    found[0]
}

#[test]
fn a_profiled_item_has_read_only_thickness_and_width() {
    let (h, _) = editing(casing());
    assert!(field_is_disabled(&h, "Thickness (mm)"));
    assert!(field_is_disabled(&h, "Width (mm)"));
    h.get_by_label(HINT);
}

#[test]
fn a_plain_board_can_change_them() {
    let (h, _) = editing(StockItem::board("2x4", 0.038, 0.089));
    assert!(!field_is_disabled(&h, "Thickness (mm)"));
    assert!(!field_is_disabled(&h, "Width (mm)"));
    assert!(h.query_by_label(HINT).is_none());
}

#[test]
fn editing_a_profiled_item_keeps_the_profile() {
    let (mut h, id) = editing(casing());
    assert_eq!(
        h.state().dialog.form.as_ref().unwrap().profile,
        casing().profile
    );
    h.state_mut().dialog.form.as_mut().unwrap().name = "Door casing".into();
    h.run();
    h.get_by_label("Add length").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let mut want = casing();
    want.name = "Door casing".into();
    want.kind = StockKind::Board {
        width: 0.089,
        lengths: vec![2.4384],
    };
    assert_eq!(h.state().events, vec![StockEvent::Set(id, want)]);
}

#[test]
fn the_form_reads_the_profile_and_writes_it_back() {
    let item = casing();
    let form = StockForm::edit(StockId(3), &item);
    assert_eq!(form.profile, item.profile);
    assert_eq!(form.problem(), None);
    assert_eq!(form.item(), Some(item));
    assert_eq!(StockForm::new_board(Unit::Inch).profile, None);
    assert_eq!(StockForm::new_sheet(Unit::Inch).profile, None);
}

#[test]
fn sizes_that_no_longer_fit_the_profile_are_a_problem() {
    let mut form = StockForm::edit(StockId(0), &casing());
    form.width = 0.1;
    assert_eq!(
        form.problem(),
        Some("The profile doesn't fit the width and thickness.")
    );
    assert_eq!(form.item(), None);
}
