// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m19-menu-model: the menus described as data. See docs/specs/m19-menu-model.md.

use drydock::chrome::{MenuOutcome, MenuState, menu_bar_with_toolbars};
use drydock::dock::PanelId;
use drydock::input::{Action, EditKey, Tool};
use drydock::look;
use drydock::menu_model::{
    Menu, MenuCommand, MenuEntry, MenuModel, MenuPlatform, apply, menu_model, toolbar_entries,
};
use drydock::mesh_export::ExportFormat;
use drydock::toolbars::ToolbarLayout;
use drydock_view::StandardView;
use eframe::egui::accesskit::Role;
use eframe::egui::{self};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use std::collections::HashSet;
use std::path::PathBuf;

const PLAIN: MenuPlatform = MenuPlatform {
    app_menu_installed: false,
    updates_supported: false,
};

fn line(entry: &MenuEntry) -> String {
    match entry {
        MenuEntry::Separator => "---".to_owned(),
        MenuEntry::Submenu(menu) => format!("> {} | {}", menu.id, menu.title),
        MenuEntry::Item(item) => {
            let mut text = format!("{} | {}", item.id, item.label);
            if !item.shortcut.is_empty() {
                text.push_str(&format!(" | {}", item.shortcut));
            }
            if !item.enabled {
                text.push_str(" (off)");
            }
            match item.checked {
                Some(true) => text.push_str(" [x]"),
                Some(false) => text.push_str(" [ ]"),
                None => {}
            }
            text
        }
    }
}

fn menu<'a>(model: &'a MenuModel, id: &str) -> &'a Menu {
    model
        .menus
        .iter()
        .find(|menu| menu.id == id)
        .unwrap_or_else(|| panic!("no menu {id}"))
}

fn lines(model: &MenuModel, id: &str) -> Vec<String> {
    menu(model, id).entries.iter().map(line).collect()
}

/// Every id in the model, submenus and their items included.
fn ids(menus: &[Menu]) -> Vec<String> {
    let mut out = Vec::new();
    for menu in menus {
        out.push(menu.id.clone());
        for entry in &menu.entries {
            match entry {
                MenuEntry::Item(item) => out.push(item.id.clone()),
                MenuEntry::Submenu(sub) => out.extend(ids(std::slice::from_ref(sub))),
                MenuEntry::Separator => {}
            }
        }
    }
    out
}

/// A state with everything available and two recent files of the same name.
fn full(recent: &[PathBuf]) -> MenuState<'_> {
    MenuState {
        undo: Some("Move"),
        redo: Some("Erase"),
        parallel: true,
        has_selection: true,
        has_clipboard: true,
        can_explode: true,
        hide_rest: true,
        axes: true,
        overhangs: true,
        fit_check: true,
        can_fit_check: true,
        can_offset: true,
        can_text: true,
        can_export: true,
        update_channel: true,
        shadows: true,
        entity_info: true,
        materials: true,
        components: true,
        texture_position: true,
        tags: true,
        recent,
        tool: Tool::Line,
    }
}

fn two_recent() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/a/one/house.drydock"),
        PathBuf::from("/a/two/house.drydock"),
    ]
}

#[test]
fn the_bar_has_the_six_menus() {
    let model = menu_model(&MenuState::default(), None, PLAIN);
    let menus: Vec<(&str, &str)> = model
        .menus
        .iter()
        .map(|menu| (menu.id.as_str(), menu.title.as_str()))
        .collect();
    assert_eq!(
        menus,
        [
            ("file", "File"),
            ("edit", "Edit"),
            ("view", "View"),
            ("tools", "Tools"),
            ("make", "Make"),
            ("help", "Help"),
        ]
    );
}

#[test]
fn file_menu_of_an_empty_state() {
    let model = menu_model(&MenuState::default(), None, PLAIN);
    assert_eq!(
        lines(&model, "file"),
        [
            "file.new | New | Ctrl+N",
            "file.open | Open... | Ctrl+O",
            "file.import | Import...",
            "file.library | Library... | Ctrl+Shift+L",
            "---",
            "file.export_3mf | Export 3MF... (off)",
            "file.export_stl | Export STL... (off)",
            "---",
            "file.save | Save | Ctrl+S",
            "file.save_as | Save As... | Ctrl+Shift+S",
            "---",
            "file.exit | Exit",
        ]
    );
}

#[test]
fn recent_files_are_items_with_their_path_as_hover_text() {
    let recent = two_recent();
    let model = menu_model(&full(&recent), None, PLAIN);
    assert_eq!(
        lines(&model, "file")[8..],
        [
            "file.save | Save | Ctrl+S",
            "file.save_as | Save As... | Ctrl+Shift+S",
            "---",
            "file.recent.0 | 1  house.drydock (one)",
            "file.recent.1 | 2  house.drydock (two)",
            "---",
            "file.exit | Exit",
        ]
    );
    let item = model.item("file.recent.1").unwrap();
    assert_eq!(item.hover.as_deref(), Some("/a/two/house.drydock"));
    assert_eq!(item.command, MenuCommand::Action(Action::OpenRecent(1)));
}

#[test]
fn edit_menu_follows_the_state() {
    let off = menu_model(&MenuState::default(), None, PLAIN);
    assert_eq!(
        lines(&off, "edit"),
        [
            "edit.undo | Undo | Ctrl+Z (off)",
            "edit.redo | Redo | Ctrl+Y (off)",
            "---",
            "edit.cut | Cut | Ctrl+X (off)",
            "edit.copy | Copy | Ctrl+C (off)",
            "edit.paste | Paste | Ctrl+V (off)",
            "---",
            "edit.erase | Erase | Delete (off)",
            "---",
            "edit.make_component | Make Component... (off)",
            "edit.make_group | Make Group... (off)",
            "edit.explode | Explode (off)",
            "---",
            "edit.flip_red | Flip Along Red (off)",
            "edit.flip_green | Flip Along Green (off)",
            "edit.flip_blue | Flip Along Blue (off)",
        ]
    );
    let on = menu_model(&full(&[]), None, PLAIN);
    assert!(lines(&on, "edit").iter().all(|row| !row.ends_with("(off)")));
    assert_eq!(lines(&on, "edit")[0], "edit.undo | Undo Move | Ctrl+Z");
    assert_eq!(lines(&on, "edit")[1], "edit.redo | Redo Erase | Ctrl+Y");
}

#[test]
fn view_menu_without_toolbars() {
    let model = menu_model(&MenuState::default(), None, PLAIN);
    assert_eq!(
        lines(&model, "view"),
        [
            "view.projection | Switch to Parallel Projection | Shift+P",
            "view.zoom_extents | Zoom Extents | Shift+Z",
            "---",
            "view.iso | Iso | F2",
            "view.top | Top | F3",
            "view.front | Front | F4",
            "view.right | Right | F5",
            "view.back | Back | F6",
            "view.left | Left | F7",
            "view.bottom | Bottom | F8",
            "---",
            "view.hide_rest | Hide Rest of Model",
            "---",
            "view.axes | Axes [ ]",
            "view.overhangs | Overhangs [ ]",
            "---",
            "view.entity_info | Entity Info [ ]",
            "view.materials | Materials [ ]",
            "view.components | Components [ ]",
            "view.tags | Tags [ ]",
            "view.shadows | Shadows [ ]",
            "view.texture_position | Texture Position [ ]",
            "view.reset_panels | Reset Panels...",
            "---",
            "view.model_info | Model Info...",
        ]
    );
}

#[test]
fn view_menu_ticks_labels_and_the_toolbars_submenu() {
    let mut layout = ToolbarLayout::default();
    layout.set_visible(1, false);
    let model = menu_model(&full(&[]), Some(&layout), PLAIN);
    let rows = lines(&model, "view");
    assert_eq!(rows[0], "view.projection | Switch to Perspective | Shift+P");
    assert!(rows.contains(&"view.hide_rest | Show Rest of Model".to_owned()));
    for row in [
        "view.axes | Axes [x]",
        "view.overhangs | Overhangs [x]",
        "view.entity_info | Entity Info [x]",
        "view.shadows | Shadows [x]",
        "view.texture_position | Texture Position [x]",
    ] {
        assert!(rows.contains(&row.to_owned()), "{row}: {rows:?}");
    }
    let at = rows.len() - 6;
    assert_eq!(
        rows[at..],
        [
            "view.texture_position | Texture Position [x]",
            "---",
            "> view.toolbars | Toolbars",
            "view.reset_panels | Reset Panels...",
            "---",
            "view.model_info | Model Info...",
        ]
    );

    let sub = menu(&model, "view")
        .entries
        .iter()
        .find_map(|entry| match entry {
            MenuEntry::Submenu(sub) => Some(sub),
            _ => None,
        })
        .unwrap();
    assert_eq!(sub.entries, toolbar_entries(&layout));
    let mut expected: Vec<String> = layout
        .toolbars()
        .iter()
        .enumerate()
        .map(|(index, toolbar)| {
            let tick = if toolbar.visible { "[x]" } else { "[ ]" };
            format!("view.toolbars.{index} | {} {tick}", toolbar.name)
        })
        .collect();
    expected.extend(
        [
            "---",
            "view.toolbars.customize | Customize...",
            "view.toolbars.reset | Reset Toolbars...",
        ]
        .map(str::to_owned),
    );
    assert_eq!(sub.entries.iter().map(line).collect::<Vec<_>>(), expected);
}

#[test]
fn tools_menu_has_icons_shortcuts_and_ticks_the_current_tool() {
    let model = menu_model(&full(&[]), None, PLAIN);
    assert_eq!(
        lines(&model, "tools"),
        [
            "tools.select | Select | Space [ ]",
            "---",
            "tools.line | Line | L [x]",
            "tools.rectangle | Rectangle | R [ ]",
            "tools.circle | Circle | C [ ]",
            "tools.arc | Arc | A [ ]",
            "tools.arc3 | 3-Point Arc | Shift+A [ ]",
            "tools.board | Board | W [ ]",
            "tools.panel | Panel | Shift+W [ ]",
            "---",
            "tools.pushpull | Extrude | P [ ]",
            "tools.offset | Offset | I [ ]",
            "tools.followme | Follow Me | F [ ]",
            "tools.move | Move | M [ ]",
            "tools.rotate | Rotate | Q [ ]",
            "tools.scale | Scale | S [ ]",
            "---",
            "tools.tape | Tape Measure | T [ ]",
            "tools.erase | Erase | E [ ]",
            "tools.paint | Paint Bucket | B [ ]",
            "---",
            "tools.orbit | Orbit | O [ ]",
            "tools.pan | Pan | H [ ]",
            "tools.zoom | Zoom | Z [ ]",
            "---",
            "tools.text_3d | 3D Text...",
        ]
    );
    for entry in &menu(&model, "tools").entries {
        if let MenuEntry::Item(item) = entry {
            let tool_row = matches!(item.command, MenuCommand::Action(Action::SelectTool(_)));
            assert_eq!(item.icon.is_some(), tool_row, "{}", item.id);
        }
    }
    let off = menu_model(&MenuState::default(), None, PLAIN);
    assert!(!off.item("tools.text_3d").unwrap().enabled);
}

#[test]
fn make_menu_holds_what_works_on_the_whole_model_or_its_parts() {
    let model = menu_model(&full(&[]), None, PLAIN);
    assert_eq!(
        lines(&model, "make"),
        [
            "make.stock | Stock...",
            "make.cut_list | Cut List...",
            "make.print_setup | Print Setup...",
            "---",
            "make.fit_check | Fit Check [x]",
            "make.grow | Grow by Clearance",
            "make.shrink | Shrink by Clearance",
        ]
    );
    for entry in &menu(&model, "make").entries {
        if let MenuEntry::Item(item) = entry {
            assert!(item.icon.is_none(), "{}", item.id);
        }
    }
    let off = menu_model(&MenuState::default(), None, PLAIN);
    for id in ["make.fit_check", "make.grow", "make.shrink"] {
        assert!(!off.item(id).unwrap().enabled, "{id}");
    }
    for id in ["make.stock", "make.cut_list", "make.print_setup"] {
        assert!(off.item(id).unwrap().enabled, "{id}");
    }
    let showing = MenuState {
        fit_check: true,
        ..MenuState::default()
    };
    let showing = menu_model(&showing, None, PLAIN);
    assert!(showing.item("make.fit_check").unwrap().enabled);
}

#[test]
fn help_and_exit_follow_the_platform() {
    let state = full(&[]);
    let plain = menu_model(&state, None, PLAIN);
    assert_eq!(
        lines(&plain, "help"),
        [
            "help.user_guide | User Guide | F1",
            "help.about | About Drydock...",
        ]
    );
    let updates = MenuPlatform {
        updates_supported: true,
        ..PLAIN
    };
    assert_eq!(
        lines(&menu_model(&state, None, updates), "help")[1],
        "help.check_updates | Check for Updates..."
    );
    let no_channel = menu_model(&MenuState::default(), None, updates);
    assert_eq!(
        lines(&no_channel, "help")[1],
        "help.check_updates | Check for Updates... (not set up) (off)"
    );
    let mac = MenuPlatform {
        app_menu_installed: true,
        ..updates
    };
    let mac = menu_model(&state, None, mac);
    assert_eq!(
        lines(&mac, "help"),
        [
            "help.user_guide | User Guide | F1",
            "help.check_updates | Check for Updates...",
        ]
    );
    assert!(mac.item("file.exit").is_none());
    assert_eq!(
        lines(&mac, "file").last().unwrap(),
        "file.save_as | Save As... | Ctrl+Shift+S"
    );
}

#[test]
fn ids_are_unique_and_do_not_depend_on_the_state() {
    let recent = two_recent();
    let layout = ToolbarLayout::default();
    let platform = MenuPlatform {
        app_menu_installed: false,
        updates_supported: true,
    };
    let on = menu_model(&full(&recent), Some(&layout), platform);
    let all = ids(&on.menus);
    let unique: HashSet<&String> = all.iter().collect();
    assert_eq!(unique.len(), all.len(), "{all:?}");

    let off = MenuState {
        recent: &recent,
        ..MenuState::default()
    };
    assert_eq!(ids(&menu_model(&off, Some(&layout), platform).menus), all);
}

fn assert_outcome(outcome: MenuOutcome, action: Option<Action>, flags: [bool; 3], what: &str) {
    assert_eq!(outcome.action, action, "{what}");
    assert_eq!(
        [
            outcome.toolbars_changed,
            outcome.customize_toolbars,
            outcome.reset_toolbars,
        ],
        flags,
        "{what}"
    );
}

#[test]
fn choosing_an_id_gives_its_action() {
    let recent = two_recent();
    let platform = MenuPlatform {
        app_menu_installed: false,
        updates_supported: true,
    };
    let model = menu_model(&full(&recent), None, platform);
    let cases = [
        ("file.new", Action::New),
        ("file.open", Action::Open),
        ("file.import", Action::Import),
        ("file.library", Action::Library),
        ("file.export_3mf", Action::ExportMesh(ExportFormat::ThreeMf)),
        ("file.export_stl", Action::ExportMesh(ExportFormat::Stl)),
        ("file.save", Action::Save),
        ("file.save_as", Action::SaveAs),
        ("file.recent.0", Action::OpenRecent(0)),
        ("file.exit", Action::Exit),
        ("edit.undo", Action::Edit(EditKey::Undo)),
        ("edit.redo", Action::Edit(EditKey::Redo)),
        ("edit.cut", Action::Cut),
        ("edit.copy", Action::Copy),
        ("edit.paste", Action::Paste),
        ("edit.erase", Action::Erase),
        ("edit.make_component", Action::MakeComponent),
        ("edit.make_group", Action::MakeGroup),
        ("edit.explode", Action::Explode),
        ("edit.flip_red", Action::Flip(0)),
        ("edit.flip_green", Action::Flip(1)),
        ("edit.flip_blue", Action::Flip(2)),
        ("view.projection", Action::ToggleProjection),
        ("view.zoom_extents", Action::ZoomExtents),
        ("view.iso", Action::View(StandardView::Iso)),
        ("view.top", Action::View(StandardView::Top)),
        ("view.front", Action::View(StandardView::Front)),
        ("view.right", Action::View(StandardView::Right)),
        ("view.back", Action::View(StandardView::Back)),
        ("view.left", Action::View(StandardView::Left)),
        ("view.bottom", Action::View(StandardView::Bottom)),
        ("view.hide_rest", Action::ToggleHideRest),
        ("view.axes", Action::ToggleAxes),
        ("view.overhangs", Action::ToggleOverhangs),
        ("view.entity_info", Action::TogglePanel(PanelId::EntityInfo)),
        ("view.materials", Action::TogglePanel(PanelId::Materials)),
        ("view.components", Action::TogglePanel(PanelId::Components)),
        ("view.tags", Action::TogglePanel(PanelId::Tags)),
        ("view.shadows", Action::ToggleShadows),
        (
            "view.texture_position",
            Action::TogglePanel(PanelId::TexturePosition),
        ),
        ("view.reset_panels", Action::ResetPanels),
        ("view.model_info", Action::ModelInfo),
        ("tools.line", Action::SelectTool(Tool::Line)),
        ("tools.pushpull", Action::SelectTool(Tool::PushPull)),
        ("tools.text_3d", Action::Text3d),
        ("make.stock", Action::Stock),
        ("make.cut_list", Action::CutList),
        ("make.print_setup", Action::PrintSetup),
        ("make.fit_check", Action::FitCheck),
        ("make.grow", Action::GrowByClearance),
        ("make.shrink", Action::ShrinkByClearance),
        ("help.user_guide", Action::UserGuide),
        ("help.check_updates", Action::CheckForUpdates),
        ("help.about", Action::About),
    ];
    for (id, action) in cases {
        assert_outcome(model.choose(id, None), Some(action), [false; 3], id);
    }
}

#[test]
fn choosing_a_disabled_or_unknown_item_does_nothing() {
    let model = menu_model(&MenuState::default(), None, PLAIN);
    for id in [
        "edit.undo",
        "edit.cut",
        "file.export_stl",
        "nothing",
        "file",
    ] {
        assert_outcome(model.choose(id, None), None, [false; 3], id);
    }
}

#[test]
fn the_toolbar_items_give_the_outcomes_of_the_submenu() {
    let mut layout = ToolbarLayout::default();
    let model = menu_model(&MenuState::default(), Some(&layout), PLAIN);
    assert!(layout.toolbars()[0].visible);
    let outcome = model.choose("view.toolbars.0", Some(&mut layout));
    assert_outcome(outcome, None, [true, false, false], "toggle");
    assert!(!layout.toolbars()[0].visible);

    let outcome = apply(MenuCommand::ToggleToolbar(0), Some(&mut layout));
    assert_outcome(outcome, None, [true, false, false], "toggle back");
    assert!(layout.toolbars()[0].visible);

    let outcome = model.choose("view.toolbars.customize", Some(&mut layout));
    assert_outcome(outcome, None, [false, true, false], "customize");
    let outcome = model.choose("view.toolbars.reset", Some(&mut layout));
    assert_outcome(outcome, None, [false, false, true], "reset");

    let count = layout.toolbars().len();
    let outcome = apply(MenuCommand::ToggleToolbar(count), Some(&mut layout));
    assert_outcome(outcome, None, [false; 3], "no such toolbar");
    let outcome = apply(MenuCommand::ToggleToolbar(0), None);
    assert_outcome(outcome, None, [false; 3], "no toolbars");
}

/// The labels of the open menu's rows, top to bottom.
fn drawn_rows(h: &Harness<'_>, bar_bottom: f32) -> Vec<String> {
    let mut rows: Vec<(String, f32)> = h
        .query_all_by_role(Role::Button)
        .chain(h.query_all_by_role(Role::CheckBox))
        .filter(|node| node.rect().top() >= bar_bottom - 0.5)
        .map(|node| {
            (
                node.accesskit_node().label().unwrap_or_default(),
                node.rect().top(),
            )
        })
        .collect();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    rows.into_iter().map(|(label, _)| label).collect()
}

#[test]
fn the_window_menus_draw_the_models_rows() {
    let recent = two_recent();
    for title in ["File", "Edit", "View", "Tools", "Make", "Help"] {
        let recent_paths = recent.clone();
        let mut layout = ToolbarLayout::default();
        let mut h = Harness::builder()
            .with_size(egui::vec2(1000.0, 1400.0))
            .build_ui(move |ui| {
                drydock::shortcuts::set_os(ui.ctx(), look::Os::Linux);
                menu_bar_with_toolbars(ui, &full(&recent_paths), &mut layout);
            });
        h.ctx.set_fonts(look::font_definitions());
        h.run();
        let bar_bottom = h.get_by_label(title).rect().bottom();
        h.get_by_label(title).click();
        h.run();
        h.run();

        let platform = MenuPlatform {
            app_menu_installed: false,
            updates_supported: drydock::update_ui::supported(),
        };
        let layout = ToolbarLayout::default();
        let model = menu_model(&full(&recent), Some(&layout), platform);
        let expected: Vec<String> = menu(&model, &title.to_lowercase())
            .entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some(item.label.clone()),
                MenuEntry::Submenu(sub) => Some(sub.title.clone()),
                MenuEntry::Separator => None,
            })
            .collect();
        assert_eq!(drawn_rows(&h, bar_bottom), expected, "{title}");
    }
}

#[test]
fn the_menu_bar_has_no_menu_tree_of_its_own() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/menubar.rs");
    let source = std::fs::read_to_string(path).unwrap();
    assert!(
        source.contains("menu_model("),
        "menubar.rs builds the model"
    );
    for label in [
        "\"Open...\"",
        "\"Make Group...\"",
        "\"Zoom Extents\"",
        "\"3D Text...\"",
        "\"User Guide\"",
    ] {
        assert!(!source.contains(label), "menubar.rs still spells {label}");
    }
}
