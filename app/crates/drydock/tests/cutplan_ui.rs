// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut layout window, its text view and its settings (`docs/specs/m20-cutplan-ui.md`).

mod cutlist_ui_common;
use cutlist_ui_common::*;

use drydock::cutlist_ui::{CutListDialog, CutListEvent};
use drydock::cutplan_ui::*;
use drydock::editor::Editor;
use drydock::look;
use drydock::tool_windows::{cut_layout_window, cut_list_window};
use drydock_kernel::cutlist::Scope;
use drydock_kernel::cutplan::Settings;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::{Grain, StockId, StockItem, StockKind};
use drydock_kernel::units::{LengthFormat, Unit, format_with};
use eframe::egui::accesskit::Role;
use eframe::egui::{self, Key, Modifiers, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::DMat4;

const IN: f64 = 0.0254;
const KERF: f64 = 0.125 * IN;

fn inches() -> LengthFormat {
    LengthFormat::Decimal {
        unit: Unit::Inch,
        decimals: 2,
    }
}

fn len(inches_long: f64) -> String {
    format_with(inches_long * IN, inches())
}

fn with_kerf(kerf: f64) -> Settings {
    Settings { kerf, trim: 0.0 }
}

fn add_stock(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

/// A 0.75 x 3.5 in board item sold in `lengths_in`.
fn one_by_four(model: &mut Model, lengths_in: &[f64]) -> StockId {
    let mut item = StockItem::board("Oak 1x4", 0.75 * IN, 3.5 * IN);
    item.kind = StockKind::Board {
        width: 3.5 * IN,
        lengths: lengths_in.iter().map(|l| l * IN).collect(),
    };
    add_stock(model, item)
}

fn ply(model: &mut Model) -> StockId {
    add_stock(
        model,
        StockItem::sheet("Birch ply", 0.75 * IN, 96.0 * IN, 48.0 * IN),
    )
}

/// `count` placed copies of a box named `name`, made from `stock`.
fn parts_of(
    model: &mut Model,
    name: &str,
    size_in: [f64; 3],
    stock: Option<StockId>,
    count: usize,
) -> Vec<InstanceId> {
    let (def, _) = board(
        model,
        name,
        v(size_in[0] * IN, size_in[1] * IN, size_in[2] * IN),
    );
    model
        .set_made_from(def, stock, &mut ModelEdit::new())
        .unwrap();
    (0..count)
        .map(|_| place_root(model, def, DMat4::IDENTITY))
        .collect()
}

/// Two 30 in and two 17 in boards, panels on a sheet, one panel too big and one block with
/// no stock. Returns the model and the 30 in boards.
fn cabinet() -> (Model, Vec<InstanceId>) {
    let mut model = Model::new();
    let oak = one_by_four(&mut model, &[96.0]);
    let sheet = ply(&mut model);
    let sides = parts_of(&mut model, "Side", [30.0, 3.5, 0.75], Some(oak), 2);
    parts_of(&mut model, "Rail", [17.0, 3.5, 0.75], Some(oak), 2);
    parts_of(&mut model, "Top", [30.0, 12.0, 0.75], Some(sheet), 2);
    parts_of(&mut model, "Shelf", [24.0, 12.0, 0.75], Some(sheet), 2);
    parts_of(&mut model, "Back", [100.0, 50.0, 0.75], Some(sheet), 1);
    parts_of(&mut model, "Block", [24.0, 2.0, 1.0], None, 1);
    (model, sides)
}

fn labels(view: &LayoutView) -> Vec<String> {
    view.groups
        .iter()
        .flat_map(|g| &g.pieces)
        .flat_map(|p| &p.parts)
        .map(|p| p.label.clone())
        .collect()
}

fn count(labels: &[String], prefix: &str) -> usize {
    labels.iter().filter(|l| l.starts_with(prefix)).count()
}

// -- settings -------------------------------------------------------------------------------

#[test]
fn the_defaults_are_an_eighth_inch_kerf_and_no_trim() {
    assert_eq!(default_settings(), with_kerf(KERF));
}

#[test]
fn settings_text_round_trips_and_bad_lines_keep_the_defaults() {
    let settings = Settings {
        kerf: 0.0025,
        trim: 0.0127,
    };
    assert_eq!(parse_settings(&settings_text(settings)), settings);
    assert_eq!(settings_text(settings), "kerf 0.0025\ntrim 0.0127\n");
    assert_eq!(parse_settings(""), default_settings());
    assert_eq!(
        parse_settings("kerf -1\ntrim nan\nnonsense\ntrim inf\n"),
        default_settings()
    );
    assert_eq!(
        parse_settings("kerf 0\r\ntrim 0.01\r\nkerf x\r\n"),
        Settings {
            kerf: 0.0,
            trim: 0.01
        }
    );
}

#[test]
fn settings_are_saved_to_a_file_and_read_back() {
    let dir = std::env::temp_dir().join(format!("drydock-cutplan-{}", std::process::id()));
    let file = dir.join("new").join("cut-layout");
    assert_eq!(load_settings(&file), default_settings());
    let settings = Settings {
        kerf: 0.002,
        trim: 0.006,
    };
    save_settings(&file, settings).unwrap();
    assert_eq!(load_settings(&file), settings);
    assert_eq!(CutLayoutDialog::new(Some(file)).settings, settings);
    assert_eq!(CutLayoutDialog::new(None).settings, default_settings());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_settings_file_is_in_the_config_folder() {
    let file = settings_file(|name| (name == "DRYDOCK_CONFIG_DIR").then(|| "/tmp/cfg".into()));
    assert_eq!(file, Some("/tmp/cfg/cut-layout".into()));
}

#[test]
fn the_boxes_show_at_least_three_decimals() {
    let three = LengthFormat::Decimal {
        unit: Unit::Inch,
        decimals: 3,
    };
    assert_eq!(field_text(KERF, inches()), format_with(KERF, three));
    let arch = LengthFormat::Architectural { denominator: 16 };
    assert_eq!(field_text(KERF, arch), format_with(KERF, arch));
}

// -- the view -------------------------------------------------------------------------------

#[test]
fn boards_are_listed_with_what_to_buy_and_the_waste() {
    let mut model = Model::new();
    let oak = one_by_four(&mut model, &[96.0]);
    parts_of(&mut model, "Leg", [48.0, 3.5, 0.75], Some(oak), 2);

    let view = layout_view(&model, &Scope::Model, inches(), with_kerf(0.0));
    assert_eq!(view.unplaced, Vec::<String>::new());
    let [group] = view.groups.as_slice() else {
        panic!("{view:?}");
    };
    assert_eq!(group.name, "Oak 1x4");
    assert_eq!(group.buy, vec![format!("Buy 1 of {}", len(96.0))]);
    assert_eq!(group.waste, "Waste: 0%");
    assert_eq!(group.pieces[0].title, format!("Board 1: {}", len(96.0)));
    assert_eq!(group.pieces[0].parts.len(), 2);
    let part = format!("Leg: {} x {}", len(48.0), len(3.5));
    assert_eq!(labels(&view), vec![part.clone(), part]);

    let view = layout_view(&model, &Scope::Model, inches(), with_kerf(KERF));
    let group = &view.groups[0];
    assert_eq!(group.buy, vec![format!("Buy 2 of {}", len(96.0))]);
    assert_eq!(group.waste, "Waste: 50%");
    assert_eq!(group.pieces.len(), 2);
    assert_eq!(group.pieces[1].title, format!("Board 2: {}", len(96.0)));
}

#[test]
fn a_board_item_without_lengths_gives_a_total_length() {
    let mut model = Model::new();
    let oak = one_by_four(&mut model, &[]);
    parts_of(&mut model, "Side", [30.0, 3.5, 0.75], Some(oak), 2);
    let view = layout_view(&model, &Scope::Model, inches(), with_kerf(KERF));
    let group = &view.groups[0];
    assert_eq!(
        group.buy,
        vec![format!("Buy {} of board in total", len(60.125))]
    );
    assert_eq!(group.pieces.len(), 1);
    assert_eq!(
        group.pieces[0].title,
        format!("Total length: {}", len(60.125))
    );
}

#[test]
fn sheets_and_the_parts_with_no_place() {
    let (mut model, _) = cabinet();
    let oak = model.stock_items().next().unwrap().0;
    parts_of(&mut model, "Post", [10.0, 3.5, 1.5], Some(oak), 3);
    let view = layout_view(&model, &Scope::Model, inches(), with_kerf(KERF));
    let sheet = view.groups.iter().find(|g| g.name == "Birch ply").unwrap();
    assert_eq!(
        sheet.buy,
        vec![format!("Buy 1 of {} x {}", len(96.0), len(48.0))]
    );
    assert_eq!(
        sheet.pieces[0].title,
        format!("Sheet 1: {} x {}", len(96.0), len(48.0))
    );
    let labels = labels(&view);
    assert_eq!(labels.len(), 8, "{labels:?}");
    for name in ["Side:", "Rail:", "Top:", "Shelf:"] {
        assert_eq!(count(&labels, name), 2, "{name} {labels:?}");
    }

    let line = |q: usize, name: &str, size: [f64; 3], why: &str| {
        format!(
            "{q} x {name} ({} x {} x {}): {why}",
            len(size[0]),
            len(size[1]),
            len(size[2])
        )
    };
    let mut unplaced = view.unplaced.clone();
    unplaced.sort();
    let mut want = vec![
        line(1, "Back", [100.0, 50.0, 0.75], "bigger than its stock"),
        line(1, "Block", [24.0, 2.0, 1.0], "no stock item"),
        line(3, "Post", [10.0, 3.5, 1.5], "thicker than its stock"),
    ];
    want.sort();
    assert_eq!(unplaced, want);
}

#[test]
fn the_grain_and_trim_reasons() {
    let mut model = Model::new();
    let sheet = ply(&mut model);
    parts_of(&mut model, "Tall", [60.0, 20.0, 0.75], Some(sheet), 1);
    parts_of(&mut model, "Full", [96.0, 10.0, 0.75], Some(sheet), 1);
    let trimmed = Settings {
        kerf: KERF,
        trim: 0.5 * IN,
    };
    let view = layout_view(&model, &Scope::Model, inches(), trimmed);
    assert!(
        view.unplaced
            .iter()
            .any(|l| l.starts_with("1 x Full") && l.ends_with(": no room after the edge trim")),
        "{:?}",
        view.unplaced
    );

    let mut model = Model::new();
    let sheet = ply(&mut model);
    // Longer than the sheet is wide, and the sheet's grain runs along its width.
    let mut item = model.stock_item(sheet).unwrap().clone();
    item.grain = Grain::Width;
    let across = add_stock(&mut model, item);
    parts_of(&mut model, "Tall", [60.0, 20.0, 0.75], Some(across), 1);
    let view = layout_view(&model, &Scope::Model, inches(), with_kerf(KERF));
    assert!(view.groups.is_empty());
    assert!(
        view.unplaced[0].ends_with(": only fits across the grain"),
        "{:?}",
        view.unplaced
    );
}

#[test]
fn the_view_is_built_again_only_when_something_changes() {
    let (model, sides) = cabinet();
    let mut cache = CutLayoutCache::default();
    let first = cache.get(&model, &Scope::Model, inches(), with_kerf(KERF));
    assert_eq!(
        *first,
        layout_view(&model, &Scope::Model, inches(), with_kerf(KERF))
    );
    cache.get(&model, &Scope::Model, inches(), with_kerf(KERF));
    assert_eq!(cache.computed(), 1);
    cache.get(&model, &Scope::Model, inches(), with_kerf(0.0));
    assert_eq!(cache.computed(), 2);
    let some = Scope::Instances(sides);
    let view = cache.get(&model, &some, inches(), with_kerf(0.0));
    assert_eq!(cache.computed(), 3);
    assert_eq!(labels(&view).len(), 2);
}

// -- the window -----------------------------------------------------------------------------

struct State {
    dialog: CutLayoutDialog,
    editor: Option<Editor>,
    model: Option<Model>,
    selection_only: bool,
}

fn harness(model: Option<Model>, file: Option<std::path::PathBuf>) -> Harness<'static, State> {
    let mut dialog = CutLayoutDialog::new(file);
    dialog.open = true;
    let state = State {
        dialog,
        editor: None,
        model,
        selection_only: false,
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 1600.0))
        .build_ui_state(
            |root, s: &mut State| {
                let ctx = root.ctx().clone();
                cut_layout_window(
                    &ctx,
                    &mut s.dialog,
                    s.selection_only,
                    s.editor.as_ref(),
                    s.model.as_ref(),
                );
            },
            state,
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

fn view_of(h: &Harness<'static, State>) -> LayoutView {
    let model = h.state().model.as_ref().unwrap();
    layout_view(
        model,
        &Scope::Model,
        model.length_format(),
        h.state().dialog.settings,
    )
}

fn close(a: Rect, b: Rect) -> bool {
    (a.min - b.min).length() < 1.0 && (a.max - b.max).length() < 1.0
}

#[test]
fn every_part_is_drawn_once_to_scale() {
    let h = harness(Some(cabinet().0), None);
    let view = view_of(&h);
    assert_eq!(labels(&view).len(), 8);
    for label in labels(&view) {
        let want = count(&labels(&view), &label);
        assert_eq!(h.query_all_by_label(&label).count(), want, "{label}");
    }
    for group in &view.groups {
        h.get_by_label(&group.name);
        h.get_by_label(&group.waste);
        for line in &group.buy {
            h.get_by_label(line);
        }
        let longest = group.pieces.iter().map(|p| p.size.x).fold(0.0, f64::max);
        let widest = group.pieces.iter().map(|p| p.size.y).fold(0.0, f64::max);
        let scale = (f64::from(DIAGRAM_WIDTH) / longest).min(f64::from(DIAGRAM_HEIGHT) / widest);
        for piece in &group.pieces {
            let mut up = scale;
            if group.board {
                up = up.max(f64::from(MIN_BOARD_HEIGHT) / piece.size.y);
            }
            h.get_by_label(&piece.title);
            let diagram = h
                .get_by_label(&format!("Diagram: {}, {}", group.name, piece.title))
                .rect();
            let size = egui::vec2((piece.size.x * scale) as f32, (piece.size.y * up) as f32);
            assert!(
                (diagram.size() - size).length() < 1.0,
                "{diagram:?} {size:?}"
            );
            for part in &piece.parts {
                let at = egui::vec2((part.at.x * scale) as f32, (part.at.y * up) as f32);
                let size = egui::vec2((part.size.x * scale) as f32, (part.size.y * up) as f32);
                let want = Rect::from_min_size(diagram.min + at, size);
                let found: Vec<Rect> = h
                    .query_all_by_label(&part.label)
                    .map(|n| n.rect())
                    .collect();
                assert!(
                    found.iter().any(|r| close(*r, want)),
                    "{} at {want:?}, found {found:?}",
                    part.label
                );
            }
        }
    }
    h.get_by_label("Not placed");
    for line in &view.unplaced {
        h.get_by_label(line);
    }
}

/// Every line of text painted in the last frame, with where it is.
fn painted_text(h: &Harness<'static, State>) -> Vec<(String, Rect)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) => out.push((
                t.galley.text().to_owned(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

#[test]
fn a_narrow_board_is_drawn_tall_enough_to_show_its_part_names() {
    let mut model = Model::new();
    let mut item = StockItem::board("SPF 2x4", 1.5 * IN, 3.5 * IN);
    item.kind = StockKind::Board {
        width: 3.5 * IN,
        lengths: vec![192.0 * IN],
    };
    let stock = add_stock(&mut model, item);
    parts_of(&mut model, "Stud", [92.0, 3.5, 1.5], Some(stock), 2);
    parts_of(&mut model, "Cripple", [40.0, 2.0, 1.5], Some(stock), 1);
    let h = harness(Some(model), None);
    let view = view_of(&h);
    let group = &view.groups[0];
    assert!(group.board);
    let painted = painted_text(&h);
    let mut studs = 0;
    for piece in &group.pieces {
        let diagram = h
            .get_by_label(&format!("Diagram: {}, {}", group.name, piece.title))
            .rect();
        // Along the board it stays to scale; across it is stretched to the least height.
        let along = f64::from(DIAGRAM_WIDTH) / piece.size.x;
        let across = f64::from(MIN_BOARD_HEIGHT) / piece.size.y;
        let size = egui::vec2(DIAGRAM_WIDTH, MIN_BOARD_HEIGHT);
        assert!((diagram.size() - size).length() < 1.0, "{diagram:?}");
        for part in &piece.parts {
            let at = egui::vec2((part.at.x * along) as f32, (part.at.y * across) as f32);
            let size = egui::vec2((part.size.x * along) as f32, (part.size.y * across) as f32);
            let want = Rect::from_min_size(diagram.min + at, size);
            assert!(
                h.query_all_by_label(&part.label)
                    .any(|n| close(n.rect(), want)),
                "{} at {want:?}",
                part.label
            );
            if part.label.starts_with("Stud") {
                studs += 1;
                assert!(
                    painted.iter().any(|(text, at)| text.starts_with("Stud")
                        && want.expand(1.0).contains_rect(*at)),
                    "no name painted in {want:?}: {painted:?}"
                );
            }
        }
    }
    assert_eq!(studs, 2);
}

#[test]
fn the_window_is_titled_cut_layout_in_title_case() {
    let h = harness(Some(cabinet().0), None);
    h.get_by_label("Cut Layout");
}

#[test]
fn window_titles_use_title_capitalization() {
    let update = include_str!("../src/update_ui.rs");
    assert_eq!(update.matches("title: \"Update Available\"").count(), 2);
    assert!(update.contains("title: \"Update Ready\""));
    for source in [
        include_str!("../src/picker.rs"),
        include_str!("../src/file_dialogs.rs"),
    ] {
        for title in ["\"Save Cut List\"", "\"Save Cut Layout\""] {
            assert!(source.contains(title), "lacks {title}");
        }
    }
}

#[test]
fn an_empty_model_says_so() {
    let h = harness(Some(Model::new()), None);
    h.get_by_label("No parts");
    assert!(h.query_by_label("Not placed").is_none());
}

#[test]
fn the_window_closes_without_a_model() {
    let h = harness(None, None);
    assert!(!h.state().dialog.open);
}

#[test]
fn selection_only_lays_out_the_selection() {
    let (model, sides) = cabinet();
    let mut h = harness(Some(model), None);
    let mut editor = Editor::new();
    editor.select(vec![Entity::Instance(sides[0])]);
    h.state_mut().editor = Some(editor);
    h.state_mut().selection_only = true;
    h.run();
    let format = h.state().model.as_ref().unwrap().length_format();
    let side = format!(
        "Side: {} x {}",
        format_with(30.0 * IN, format),
        format_with(3.5 * IN, format)
    );
    assert_eq!(h.query_all_by_label(&side).count(), 1);
    assert!(h.query_by_label("Birch ply").is_none());
}

fn value(h: &Harness<'static, State>, label: &str) -> String {
    h.get_by_role_and_label(Role::TextInput, label)
        .accesskit_node()
        .value()
        .unwrap_or_default()
}

fn enter(h: &mut Harness<'static, State>, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    h.run();
    h.key_press(Key::Enter);
    h.run();
}

#[test]
fn typing_a_kerf_or_trim_changes_the_layout_and_saves_it() {
    let dir = std::env::temp_dir().join(format!("drydock-cutplan-ui-{}", std::process::id()));
    let file = dir.join("cut-layout");
    let mut model = Model::new();
    let oak = one_by_four(&mut model, &[96.0]);
    parts_of(&mut model, "Leg", [48.0, 3.5, 0.75], Some(oak), 2);
    let format = model.length_format();
    let mut h = harness(Some(model), Some(file.clone()));
    assert_eq!(value(&h, "Saw kerf"), field_text(KERF, format));
    assert_eq!(value(&h, "Edge trim"), field_text(0.0, format));
    let boards = |n: usize| format!("Buy {n} of {}", format_with(96.0 * IN, format));
    h.get_by_label(&boards(2));

    enter(&mut h, "Saw kerf", "0in");
    assert_eq!(h.state().dialog.settings.kerf, 0.0);
    assert_eq!(load_settings(&file).kerf, 0.0);
    h.get_by_label(&boards(1));

    enter(&mut h, "Edge trim", "1in");
    assert!((h.state().dialog.settings.trim - IN).abs() < 1e-12);
    assert!((load_settings(&file).trim - IN).abs() < 1e-12);
    h.get_by_label(&boards(2));

    enter(&mut h, "Edge trim", "wide");
    assert!((h.state().dialog.settings.trim - IN).abs() < 1e-12);
    assert_eq!(value(&h, "Edge trim"), field_text(IN, format));
    enter(&mut h, "Saw kerf", "-1in");
    assert_eq!(h.state().dialog.settings.kerf, 0.0);
    assert_eq!(value(&h, "Saw kerf"), field_text(0.0, format));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_cut_list_window_has_a_cut_layout_button() {
    let dialog = CutListDialog {
        open: true,
        ..CutListDialog::default()
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            |root, s: &mut (CutListDialog, Model, Vec<CutListEvent>)| {
                let ctx = root.ctx().clone();
                let event = cut_list_window(&ctx, &mut s.0, None, Some(&s.1));
                if event != CutListEvent::None {
                    s.2.push(event);
                }
            },
            (dialog, cabinet().0, Vec::new()),
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h.get_by_label("Cut layout...").click();
    h.run();
    assert_eq!(h.state().2, vec![CutListEvent::CutLayout]);
}

// -- documents ------------------------------------------------------------------------------

#[test]
fn the_guide_and_readme_describe_the_cut_layout() {
    let guide = include_str!("../../../../docs/guide/cut-list.md");
    for text in [
        "## Cut layout",
        "Cut layout...",
        "Cut Layout window",
        "Saw kerf",
        "Edge trim",
    ] {
        assert!(guide.contains(text), "cut-list.md lacks {text}");
    }
    assert!(!guide.contains("it does not pack the parts onto sheets"));
    let readme = include_str!("../../../../README.md");
    assert!(readme.contains("cut layout"));
}
