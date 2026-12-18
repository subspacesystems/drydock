// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut List window and the Tools > Cut List item, driven with egui_kittest
//! (`docs/specs/m14-cutlist-ui.md`).

use std::cell::RefCell;
use std::rc::Rc;

use drydock::chrome::{MenuState, menu_bar};
use drydock::cutlist_ui::{CutListEvent, CutListTable, MaterialsRow, cut_list_ui};
use drydock::input::Action;
use drydock::look;
use drydock::viewstate::{Effect, ViewState};
use eframe::egui;
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

#[test]
fn the_tools_menu_has_cut_list_and_it_asks_the_app() {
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
    h.get_by_label("Tools").click();
    h.run();
    h.get_by_label_contains("Cut List").click();
    h.run();
    assert_eq!(*seen.borrow(), vec![Action::CutList]);
    assert_eq!(
        ViewState::new().apply(Action::CutList, (800.0, 600.0)),
        Effect::CutList
    );
}

fn table() -> CutListTable {
    CutListTable {
        parts_header: [
            "Qty",
            "Name",
            "Stock",
            "Length (in)",
            "Width (in)",
            "Thickness (in)",
            "Material",
            "Ends",
        ]
        .map(String::from)
        .to_vec(),
        parts: vec![
            ["2", "Side", "", "30", "5.5", "0.75", "Oak", ""]
                .map(String::from)
                .to_vec(),
            ["1", "Top", "", "48", "24", "0.75", "Birch ply", ""]
                .map(String::from)
                .to_vec(),
        ],
        parts_oversize: vec![false, false],
        parts_warning: None,
        materials_header: [
            "Material",
            "Stock",
            "Thickness (in)",
            "Sheet size (in)",
            "Amount",
            "Unit",
        ]
        .map(String::from)
        .to_vec(),
        materials: vec![
            MaterialsRow {
                cells: ["Oak", "", "", "", "1.72", "board feet"].map(String::from),
                warning: false,
            },
            MaterialsRow {
                cells: [
                    "Birch ply",
                    "3/4 Birch ply",
                    "0.75",
                    "96 x 48",
                    "",
                    "Too large for the sheet: Back",
                ]
                .map(String::from),
                warning: true,
            },
        ],
    }
}

struct State {
    selection_only: bool,
    can_select: bool,
    table: CutListTable,
    events: Vec<CutListEvent>,
}

fn harness(can_select: bool, selection_only: bool) -> Harness<'static, State> {
    let mut h = Harness::new_ui_state(
        |ui, s: &mut State| {
            let event = cut_list_ui(ui, &mut s.selection_only, s.can_select, &s.table);
            if event != CutListEvent::None {
                s.events.push(event);
            }
        },
        State {
            selection_only,
            can_select,
            table: table(),
            events: vec![],
        },
    );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

#[test]
fn the_window_shows_both_tables() {
    let h = harness(true, false);
    for header in [
        "Qty",
        "Name",
        "Stock",
        "Length (in)",
        "Width (in)",
        "Thickness (in)",
        "Material",
        "Ends",
        "Sheet size (in)",
        "Amount",
        "Unit",
    ] {
        h.get_by_label(header);
    }
    h.get_by_label("Side");
    h.get_by_label("3/4 Birch ply");
    h.get_by_label("96 x 48");
    h.get_by_label("Birch ply");
    h.get_by_label("30");
    h.get_by_label("1.72");
    h.get_by_label("board feet");
    h.get_by_label("Too large for the sheet: Back");
}

#[test]
fn selection_only_is_a_checkbox_that_toggles() {
    let mut h = harness(true, false);
    let node = h.get_by_label("Selection only");
    assert_eq!(node.accesskit_node().role(), Role::CheckBox);
    assert_eq!(node.accesskit_node().toggled(), Some(Toggled::False));
    assert!(!node.accesskit_node().is_disabled());
    node.click();
    h.run();
    assert!(h.state().selection_only);
    h.get_by_label("Selection only").click();
    h.run();
    assert!(!h.state().selection_only);
}

#[test]
fn selection_only_is_disabled_with_nothing_selected() {
    let mut h = harness(false, false);
    let node = h.get_by_label("Selection only");
    assert!(node.accesskit_node().is_disabled());
    node.click();
    h.run();
    assert!(!h.state().selection_only);
}

#[test]
fn save_as_csv_sends_an_event() {
    let mut h = harness(true, false);
    assert!(h.state().events.is_empty());
    h.get_by_label_contains("Save as CSV").click();
    h.run();
    assert_eq!(h.state().events, vec![CutListEvent::SaveCsv]);
}

#[test]
fn an_empty_cut_list_says_so() {
    let mut h = harness(false, false);
    h.state_mut().table.parts.clear();
    h.state_mut().table.materials.clear();
    h.run();
    h.get_by_label("No parts");
}

fn stocked_table() -> CutListTable {
    let mut t = table();
    t.parts.push(
        [
            "1",
            "Block",
            "2x4 SPF",
            "30",
            "3",
            "2",
            "",
            "45\u{b0} miter one end",
        ]
        .map(String::from)
        .to_vec(),
    );
    t.parts_oversize = vec![false, false, true];
    t.parts_warning = Some("Bigger than its stock: Block".to_string());
    t
}

#[test]
fn stock_and_end_cuts_are_cells_of_the_parts_table() {
    let mut h = harness(true, false);
    h.state_mut().table = stocked_table();
    h.run();
    h.get_by_label("2x4 SPF");
    h.get_by_label("45\u{b0} miter one end");
}

#[test]
fn an_oversize_row_gets_a_warning_line_under_the_parts_table() {
    let mut h = harness(true, false);
    h.state_mut().table = stocked_table();
    h.run();
    h.get_by_label("Bigger than its stock: Block");
}

#[test]
fn no_warning_line_without_oversize_rows() {
    let h = harness(true, false);
    assert!(h.query_by_label_contains("Bigger than its stock").is_none());
}

// m14-cutlist-width: every column is reachable, by width or by scrolling sideways.

const LONG_ENDS: &str = "30\u{b0} miter one end; 45\u{b0} miter other end";

fn sized_harness(width: f32) -> Harness<'static, State> {
    let mut t = table();
    t.parts.push(
        [
            "1",
            "Mitered rail",
            "1x4 Oak",
            "30",
            "3.5",
            "0.75",
            "Oak",
            LONG_ENDS,
        ]
        .map(String::from)
        .to_vec(),
    );
    t.parts_oversize = vec![false, false, false];
    let mut h = Harness::builder().with_size([width, 400.0]).build_ui_state(
        |ui, s: &mut State| {
            let event = cut_list_ui(ui, &mut s.selection_only, s.can_select, &s.table);
            if event != CutListEvent::None {
                s.events.push(event);
            }
        },
        State {
            selection_only: false,
            can_select: true,
            table: t,
            events: vec![],
        },
    );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

#[test]
fn the_ends_column_is_in_view_when_the_window_is_wide() {
    let h = sized_harness(1600.0);
    let rect = h.get_by_label(LONG_ENDS).rect();
    assert!(
        rect.min.x >= 0.0 && rect.max.x <= 1600.0,
        "Ends text at {rect:?} is outside a 1600-wide window"
    );
}

#[test]
fn the_ends_column_is_reachable_by_scrolling_sideways_when_the_window_is_narrow() {
    let mut h = sized_harness(400.0);
    // The table is wider than the window, so the Ends text starts out beyond its right edge.
    assert!(
        h.get_by_label(LONG_ENDS).rect().max.x > 400.0,
        "the test table must be wider than a 400-point window"
    );
    h.hover_at(egui::pos2(100.0, 250.0));
    h.run();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-3000.0, 0.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
    });
    h.run_steps(30);
    let rect = h.get_by_label(LONG_ENDS).rect();
    assert!(
        rect.max.x <= 400.5,
        "after scrolling right the Ends text still ends at {} (window 400)",
        rect.max.x
    );
}

#[test]
fn the_first_column_stays_reachable_after_scrolling_back() {
    let mut h = sized_harness(400.0);
    h.hover_at(egui::pos2(100.0, 250.0));
    h.run();
    for dx in [-3000.0, 3000.0] {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(dx, 0.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        h.run_steps(30);
    }
    let rect = h.get_by_label("Mitered rail").rect();
    assert!(
        rect.min.x >= 0.0,
        "Name column at {rect:?} stayed off-screen"
    );
}
