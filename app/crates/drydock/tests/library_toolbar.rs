// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m15-library-toolbar: the Library button on the default toolbar
//! (`docs/specs/m15-library-toolbar.md`).

use std::cell::RefCell;
use std::rc::Rc;

use drydock::chrome::{MenuState, TOOL_BUTTONS, TOOL_GROUPS, menu_bar, tool_shortcut};
use drydock::icons::{self, Icon, TOOLS};
use drydock::input::{Action, Tool};
use drydock::toolbars::{
    Edge, Placement, Toolbar, ToolbarEvent, ToolbarLayout, available_tools, tool_from_key,
    tool_key, tool_tooltip, toolbar_strip,
};
use drydock::viewstate::{Effect, ViewState};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

#[test]
fn the_button_table_ends_with_library() {
    let (tool, label) = *TOOL_BUTTONS.last().unwrap();
    assert_eq!((tool, label), (Tool::Library, "Library"));
    assert_eq!(
        *TOOLS.last().unwrap(),
        Tool::Library,
        "icons::TOOLS follows the buttons"
    );
    assert_eq!(TOOL_BUTTONS.len(), 21);
}

#[test]
fn the_default_toolbar_holds_it_after_zoom() {
    let camera = TOOL_GROUPS[4];
    assert_eq!(camera, &[Tool::Orbit, Tool::Pan, Tool::Zoom, Tool::Library]);
    let layout = ToolbarLayout::default();
    assert_eq!(layout.toolbars().len(), 5, "no new toolbar");
    assert_eq!(layout.toolbars()[4].tools, camera.to_vec());
}

#[test]
fn the_tooltip_is_just_library_and_the_button_has_no_key() {
    assert_eq!(tool_tooltip(Tool::Library), "Library");
    assert_eq!(tool_shortcut(Tool::Library), "");
    // The other tooltips keep their key.
    assert_eq!(tool_tooltip(Tool::Line), "Line (L)");
}

#[test]
fn it_has_an_icon_of_its_own() {
    let icon = Icon::Tool(Tool::Library);
    assert!(icons::all().contains(&icon));
    assert_eq!(icons::name(icon), "library");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../design/brand/icons");
    assert!(dir.join("library.svg").is_file());
    assert!(
        !dir.join("cursors/library.svg").exists(),
        "a button has no cursor"
    );
}

struct State {
    toolbar: Toolbar,
    events: Vec<ToolbarEvent>,
}

#[test]
fn clicking_the_toolbar_button_reports_it() {
    let toolbar = Toolbar {
        name: "Camera".to_string(),
        tools: vec![Tool::Zoom, Tool::Library],
        visible: true,
        placement: Placement::Docked {
            edge: Edge::Top,
            slot: 0,
        },
    };
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(300.0, 100.0))
        .build_ui_state(
            |ui, state: &mut State| {
                if let Some(event) = toolbar_strip(ui, &state.toolbar, 0, Tool::Select, false) {
                    state.events.push(event);
                }
            },
            State {
                toolbar,
                events: Vec::new(),
            },
        );
    h.run();
    h.get_by_label("Library").click();
    h.run();
    assert_eq!(h.state().events, vec![ToolbarEvent::Select(Tool::Library)]);
}

#[test]
fn selecting_it_opens_the_library_and_keeps_the_tool() {
    let mut view = ViewState::new();
    view.apply(Action::SelectTool(Tool::Line), (800.0, 600.0));
    let effect = view.apply(Action::SelectTool(Tool::Library), (800.0, 600.0));
    assert_eq!(effect, Effect::Library);
    assert_eq!(view.tool, Tool::Line, "the drawing tool stays active");
    // Other tools still just switch.
    let effect = view.apply(Action::SelectTool(Tool::Circle), (800.0, 600.0));
    assert_ne!(effect, Effect::Library);
    assert_eq!(view.tool, Tool::Circle);
}

#[test]
fn the_tools_menu_still_has_its_one_library_item() {
    let seen: Rc<RefCell<Vec<Action>>> = Rc::default();
    let sink = seen.clone();
    let state = MenuState::default();
    // Tall enough that the whole Tools menu, down to its last item, is on screen.
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(800.0, 1600.0))
        .build_ui(move |ui| {
            if let Some(action) = menu_bar(ui, &state) {
                sink.borrow_mut().push(action);
            }
        });
    h.run();
    h.get_by_label("Tools").click();
    h.run();
    assert_eq!(h.query_all_by_label("Library...").count(), 1);
    assert!(
        h.query_by_label("Library").is_none(),
        "the toolbar button is not a second menu row"
    );
    h.get_by_label("Library...").click();
    h.run();
    assert_eq!(*seen.borrow(), vec![Action::Library]);
}

#[test]
fn a_layout_saved_before_the_button_gets_it_after_zoom() {
    let old = "modeler toolbars 1
toolbar 1 top 0 Camera
tools orbit pan zoom
toolbar 1 top 1 Mine
tools line zoom
";
    let layout = ToolbarLayout::parse(old);
    assert_eq!(
        layout.toolbars()[0].tools,
        vec![Tool::Orbit, Tool::Pan, Tool::Zoom, Tool::Library]
    );
    assert_eq!(
        layout.toolbars()[1].tools,
        vec![Tool::Line, Tool::Zoom],
        "only the first toolbar holding Zoom gains it"
    );
    // It survives a save and load.
    let again = ToolbarLayout::parse(&layout.to_text());
    assert_eq!(again.toolbars()[0].tools, layout.toolbars()[0].tools);
    // A layout that already has it, or has no Zoom, is left as written.
    let kept = "modeler toolbars 1
toolbar 1 top 0 Camera
tools library orbit zoom
";
    assert_eq!(
        ToolbarLayout::parse(kept).toolbars()[0].tools,
        vec![Tool::Library, Tool::Orbit, Tool::Zoom]
    );
    let no_zoom = "modeler toolbars 1
toolbar 1 top 0 Drawing
tools line
";
    assert_eq!(ToolbarLayout::parse(no_zoom).to_text(), no_zoom);
}

#[test]
fn the_customize_list_offers_it_and_the_file_word_round_trips() {
    // Toolbar 1 (Drawing) does not hold it, so it is on offer, last in button order.
    let free = available_tools(&ToolbarLayout::default(), 1);
    assert_eq!(*free.last().unwrap(), Tool::Library);
    assert_eq!(tool_key(Tool::Library), "library");
    assert_eq!(tool_from_key("library"), Some(Tool::Library));
}
