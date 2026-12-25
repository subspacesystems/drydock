// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Menu behaviour that no other suite clicks through, pinned before the menu bar moves out
//! of `chrome.rs` (`docs/specs/m17-split-menubar.md`).

use drydock::chrome::{MenuState, menu_bar, menu_bar_with_toolbars, open_submenu};
use drydock::dock::PanelId;
use drydock::input::Action;
use drydock::toolbars::ToolbarLayout;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

type Seen = Rc<RefCell<Vec<Action>>>;

fn chosen(state: MenuState<'static>, menu: &str, item: &str) -> Vec<Action> {
    let seen = Seen::default();
    let sink = seen.clone();
    let mut h = Harness::new_ui(move |ui| {
        if let Some(action) = menu_bar(ui, &state) {
            sink.borrow_mut().push(action);
        }
    });
    h.run();
    h.get_by_label(menu).click();
    h.run();
    h.get_by_label(item).click();
    h.run();
    seen.borrow().clone()
}

#[test]
fn edit_clipboard_and_erase_items_send_their_actions() {
    let state = MenuState {
        has_selection: true,
        has_clipboard: true,
        ..MenuState::default()
    };
    for (item, action) in [
        ("Cut", Action::Cut),
        ("Copy", Action::Copy),
        ("Paste", Action::Paste),
        ("Erase", Action::Erase),
    ] {
        assert_eq!(chosen(state, "Edit", item), vec![action], "{item}");
    }
}

#[test]
fn view_panel_items_and_reset_panels_send_their_actions() {
    for (item, action) in [
        ("Entity Info", Action::TogglePanel(PanelId::EntityInfo)),
        ("Materials", Action::TogglePanel(PanelId::Materials)),
        ("Reset Panels...", Action::ResetPanels),
    ] {
        assert_eq!(
            chosen(MenuState::default(), "View", item),
            vec![action],
            "{item}"
        );
    }
}

#[test]
fn a_second_click_on_an_open_submenu_row_leaves_it_open() {
    let mut layout = ToolbarLayout::default();
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(900.0, 700.0))
        .build_ui(move |ui| {
            menu_bar_with_toolbars(ui, &MenuState::default(), &mut layout);
        });
    h.run();
    h.get_by_label("View").click();
    h.run();
    for _ in 0..2 {
        h.get_by_label("Toolbars").click();
        h.run();
        assert_eq!(open_submenu(&h.ctx).as_deref(), Some("Toolbars"));
    }
}

#[test]
fn hovering_a_recent_file_shows_its_full_path() {
    let recent: &'static [PathBuf] =
        Box::leak(vec![PathBuf::from("/models/desk.dae")].into_boxed_slice());
    let state = MenuState {
        recent,
        ..MenuState::default()
    };
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(900.0, 700.0))
        .build_ui(move |ui| {
            menu_bar(ui, &state);
        });
    h.run();
    h.get_by_label("File").click();
    h.run();
    h.get_by_label("1  desk.dae").hover();
    for _ in 0..12 {
        h.step();
    }
    assert!(h.query_by_label("/models/desk.dae").is_some());
}
