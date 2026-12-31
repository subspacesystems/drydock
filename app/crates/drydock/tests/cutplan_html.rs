// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Saving the cut layout as a printable page (`docs/specs/m20-cutplan-export.md`).

mod cutlist_ui_common;
use cutlist_ui_common::*;

use std::path::PathBuf;

use drydock::cutplan_html::*;
use drydock::cutplan_ui::*;
use drydock::file_dialogs::{SaveDialog, SaveOutcome};
use drydock::files::{csv_request, cut_layout_request};
use drydock::look;
use drydock::picker::{PickKind, PickPurpose, finish_path};
use drydock::tool_windows::cut_layout_window;
use drydock_kernel::cutplan::Settings;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::StockItem;
use drydock_kernel::units::{LengthFormat, Unit};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use glam::{DMat4, DVec2};

const IN: f64 = 0.0254;

fn inches() -> LengthFormat {
    LengthFormat::Decimal {
        unit: Unit::Inch,
        decimals: 2,
    }
}

fn allowances() -> Settings {
    Settings {
        kerf: 0.125 * IN,
        trim: 0.5 * IN,
    }
}

fn part(label: &str, at: [f64; 2], size: [f64; 2]) -> PartView {
    PartView {
        label: label.to_owned(),
        at: DVec2::from(at),
        size: DVec2::from(size),
    }
}

/// A sheet group with two sheets and a board group, lengths in meters.
fn view() -> LayoutView {
    let sheet = |title: &str, parts| PieceView {
        title: title.to_owned(),
        size: DVec2::new(2.4, 1.2),
        parts,
    };
    let board = |title: &str, length: f64, parts| PieceView {
        title: title.to_owned(),
        size: DVec2::new(length, 0.09),
        parts,
    };
    LayoutView {
        groups: vec![
            GroupView {
                board: false,
                name: "Birch ply".to_owned(),
                buy: vec!["Buy 2 of 2.4 x 1.2".to_owned()],
                waste: "Waste: 41%".to_owned(),
                pieces: vec![
                    sheet(
                        "Sheet 1: 2.4 x 1.2",
                        vec![
                            part("Top: 0.8 x 0.3", [0.0, 0.0], [0.8, 0.3]),
                            part("Shelf: 0.6 x 0.3", [0.81, 0.31], [0.6, 0.3]),
                            part("Cleat: 0.2 x 0.1", [1.5, 0.0], [0.2, 0.1]),
                            part("Shim: 0.01 x 0.01", [2.0, 1.0], [0.01, 0.01]),
                        ],
                    ),
                    sheet(
                        "Sheet 2: 2.4 x 1.2",
                        vec![part("Side: 1.0 x 0.5", [0.0, 0.0], [1.0, 0.5])],
                    ),
                ],
            },
            GroupView {
                board: true,
                name: "Oak 1x4".to_owned(),
                buy: vec!["Buy 1 of 2.4".to_owned(), "Buy 1 of 1.2".to_owned()],
                waste: "Waste: 7%".to_owned(),
                pieces: vec![
                    board(
                        "Board 1: 2.4",
                        2.4,
                        vec![part("Leg: 1.1 x 0.09", [0.0, 0.0], [1.1, 0.09])],
                    ),
                    board(
                        "Board 2: 1.2",
                        1.2,
                        vec![part("Rail: 0.5 x 0.09", [0.6, 0.0], [0.5, 0.09])],
                    ),
                ],
            },
        ],
        unplaced: vec![
            "1 x Back (9 x 9 x 1): bigger than its stock".to_owned(),
            "2 x Block (1 x 1 x 1): no stock item".to_owned(),
        ],
    }
}

fn page(view: &LayoutView) -> String {
    cut_layout_html(view, "shed", allowances(), inches())
}

/// The text between each `open` and the next `close` after it.
fn blocks<'a>(html: &'a str, open: &str, close: &str) -> Vec<&'a str> {
    html.split(open)
        .skip(1)
        .map(|rest| rest.split_once(close).expect(close).0)
        .collect()
}

/// The value of `name="..."` in a tag's text.
fn attribute<'a>(tag: &'a str, name: &str) -> &'a str {
    let start = format!(" {name}=\"");
    let rest = &tag[tag
        .find(&start)
        .unwrap_or_else(|| panic!("{name} in {tag}"))
        + start.len()..];
    &rest[..rest.find('"').unwrap()]
}

fn number(tag: &str, name: &str) -> f64 {
    attribute(tag, name).trim_end_matches("mm").parse().unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

fn rect(tag: &str) -> [f64; 4] {
    ["x", "y", "width", "height"].map(|name| number(tag, name))
}

#[test]
fn the_page_is_self_contained_html_for_landscape_printing() {
    let html = page(&view());
    assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
    assert!(html.trim_end().ends_with("</html>"));
    for text in [
        "<meta charset=\"utf-8\">",
        "<title>Cut Layout: shed</title>",
        "<h1>Cut Layout: shed</h1>",
        "@page",
        "landscape",
        "break-before: page",
        "break-inside: avoid",
    ] {
        assert!(html.contains(text), "lacks {text}");
    }
    for text in [
        "<script", "<link", "<img", "src=", "href=", "@import", "url(", "http",
    ] {
        assert!(!html.contains(text), "has {text}");
    }
}

/// The `[top, right, bottom, left]` margins the page's printed style gives `selector`, starting
/// from the browser's `default`. Rules for the screen only are left out.
fn printed_margins(html: &str, selector: &str, default: [&str; 4]) -> [String; 4] {
    let mut css = blocks(html, "<style>", "</style>").concat();
    while let Some(start) = css.find("@media screen") {
        let mut depth = 0;
        let end = css[start..].char_indices().find_map(|(at, c)| {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(start + at + 1);
                    }
                }
                _ => {}
            }
            None
        });
        css.replace_range(start..end.expect("a closed @media block"), "");
    }
    let mut margins = default.map(str::to_owned);
    for rule in css.split('}') {
        let Some((selectors, declarations)) = rule.split_once('{') else {
            continue;
        };
        if !selectors.split(',').any(|s| s.trim() == selector) {
            continue;
        }
        for declaration in declarations.split(';') {
            let Some((property, value)) = declaration.split_once(':') else {
                continue;
            };
            let values: Vec<&str> = value.split_whitespace().collect();
            let side = match property.trim() {
                "margin" => {
                    let order: [usize; 4] = match values.len() {
                        1 => [0, 0, 0, 0],
                        2 => [0, 1, 0, 1],
                        3 => [0, 1, 2, 1],
                        _ => [0, 1, 2, 3],
                    };
                    margins = order.map(|i| values[i].to_owned());
                    continue;
                }
                "margin-top" => 0,
                "margin-right" => 1,
                "margin-bottom" => 2,
                "margin-left" => 3,
                _ => continue,
            };
            margins[side] = values[0].to_owned();
        }
    }
    margins
}

#[test]
fn a_full_width_diagram_fits_a_letter_page() {
    // US Letter landscape less the page's 10 mm margins.
    const PRINTABLE_MM: f64 = 279.4 - 2.0 * 10.0;
    const { assert!(PAGE_WIDTH_MM <= PRINTABLE_MM) };
    let html = page(&view());
    assert!(html.contains("margin: 10mm"), "{html}");
    let zero = |length: &str| {
        length
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .parse::<f64>()
            == Ok(0.0)
    };
    let body = printed_margins(&html, "body", ["8px"; 4]);
    assert!(zero(&body[1]) && zero(&body[3]), "body: {body:?}");
    let figure = printed_margins(&html, "figure", ["1em", "40px", "1em", "40px"]);
    assert!(zero(&figure[1]) && zero(&figure[3]), "figure: {figure:?}");
    assert!(!zero(&figure[0]) && !zero(&figure[2]), "figure: {figure:?}");
}

#[test]
fn the_allowances_are_written_as_the_window_shows_them() {
    let html = page(&view());
    // Inch lengths may carry a quote mark, which is escaped like any other text.
    let shown = |length| field_text(length, inches()).replace('"', "&quot;");
    let kerf = shown(allowances().kerf);
    let trim = shown(allowances().trim);
    assert!(html.contains(&format!("<p>Saw kerf: {kerf}</p>")), "{html}");
    assert!(
        html.contains(&format!("<p>Edge trim: {trim}</p>")),
        "{html}"
    );
}

#[test]
fn each_group_is_a_section_with_its_lines_and_diagrams_in_order() {
    let html = page(&view());
    let groups = blocks(&html, "<section class=\"group\">", "</section>");
    assert_eq!(groups.len(), 2);
    for (section, group) in groups.iter().zip(view().groups) {
        let mut want = vec![format!("<h2>{}</h2>", group.name)];
        want.extend(group.buy.iter().map(|line| format!("<p>{line}</p>")));
        want.push(format!("<p>{}</p>", group.waste));
        want.extend(
            group
                .pieces
                .iter()
                .map(|piece| format!("<figcaption>{}</figcaption>", piece.title)),
        );
        let mut from = 0;
        for text in want {
            let at = section[from..]
                .find(&text)
                .unwrap_or_else(|| panic!("{text}"));
            from += at + text.len();
        }
        assert_eq!(blocks(section, "<figure>", "</figure>").len(), 2);
        assert_eq!(blocks(section, "<svg", "</svg>").len(), 2);
    }
}

#[test]
fn diagrams_are_drawn_to_one_scale_per_group() {
    let html = page(&view());
    let groups = blocks(&html, "<section class=\"group\">", "</section>");
    for (section, group) in groups.iter().zip(view().groups) {
        let longest = group.pieces.iter().map(|p| p.size.x).fold(0.0, f64::max);
        let widest = group.pieces.iter().map(|p| p.size.y).fold(0.0, f64::max);
        let scale = (PAGE_WIDTH_MM / longest).min(PAGE_HEIGHT_MM / widest);
        for (svg, piece) in blocks(section, "<svg", "</svg>").iter().zip(&group.pieces) {
            let tag = svg.split('>').next().unwrap();
            let size = piece.size * scale;
            assert!(attribute(tag, "width").ends_with("mm"), "{tag}");
            assert!(attribute(tag, "height").ends_with("mm"), "{tag}");
            assert!(near(number(tag, "width"), size.x), "{tag}");
            assert!(near(number(tag, "height"), size.y), "{tag}");
            let view_box: Vec<f64> = attribute(tag, "viewBox")
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect();
            assert_eq!(view_box.len(), 4);
            assert!(near(view_box[0], 0.0) && near(view_box[1], 0.0));
            assert!(near(view_box[2], size.x) && near(view_box[3], size.y));

            let stock = blocks(svg, "<rect class=\"stock\"", ">");
            assert_eq!(stock.len(), 1);
            let want = [0.0, 0.0, size.x, size.y];
            assert!(rect(stock[0]).iter().zip(want).all(|(a, b)| near(*a, b)));

            let parts = blocks(svg, "<g class=\"part\">", "</g>");
            assert_eq!(parts.len(), piece.parts.len());
            for (drawn, part) in parts.iter().zip(&piece.parts) {
                let got = rect(blocks(drawn, "<rect", ">")[0]);
                let want = [
                    part.at.x * scale,
                    part.at.y * scale,
                    part.size.x * scale,
                    part.size.y * scale,
                ];
                assert!(
                    got.iter().zip(want).all(|(a, b)| near(*a, b)),
                    "{}: {got:?} {want:?}",
                    part.label
                );
                let title = format!("<title>{}</title>", part.label);
                assert!(drawn.contains(&title), "{drawn}");
            }
        }
    }
}

#[test]
fn a_narrow_board_is_drawn_tall_enough_for_its_names() {
    // 16 ft of 1.5 in wide board is 1.95 mm high at one scale.
    let (length, width) = (4.8768, 0.0381);
    let mut view = view();
    view.groups[1].pieces = vec![PieceView {
        title: "Board 1: 4.9".to_owned(),
        size: DVec2::new(length, width),
        parts: vec![
            part("Stud: 2.4 x 0.038", [0.0, 0.0], [2.4, width]),
            part("Strip: 1 x 0.019", [2.41, 0.0], [1.0, width / 2.0]),
        ],
    }];
    // A sheet that would be as low stays to scale.
    view.groups[0].pieces = vec![PieceView {
        title: "Sheet 1: 2.4 x 0.03".to_owned(),
        size: DVec2::new(2.4, 0.03),
        parts: vec![],
    }];
    let html = page(&view);
    let svgs = blocks(&html, "<svg", "</svg>");
    let sheet = svgs[0].split('>').next().unwrap();
    assert!(near(number(sheet, "height"), 0.03 * PAGE_WIDTH_MM / 2.4));

    let tag = svgs[1].split('>').next().unwrap();
    let along = PAGE_WIDTH_MM / length;
    let across = MIN_BOARD_HEIGHT_MM / width;
    assert!(near(number(tag, "width"), PAGE_WIDTH_MM), "{tag}");
    assert!(near(number(tag, "height"), MIN_BOARD_HEIGHT_MM), "{tag}");
    let view_box: Vec<f64> = attribute(tag, "viewBox")
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    assert!(near(view_box[3], MIN_BOARD_HEIGHT_MM), "{tag}");
    let stock = blocks(svgs[1], "<rect class=\"stock\"", ">");
    assert!(near(number(stock[0], "height"), MIN_BOARD_HEIGHT_MM));

    let parts = blocks(svgs[1], "<g class=\"part\">", "</g>");
    for (drawn, part) in parts.iter().zip(&view.groups[1].pieces[0].parts) {
        let got = rect(blocks(drawn, "<rect", ">")[0]);
        let want = [
            part.at.x * along,
            part.at.y * across,
            part.size.x * along,
            part.size.y * across,
        ];
        assert!(
            got.iter().zip(want).all(|(a, b)| near(*a, b)),
            "{got:?} {want:?}"
        );
    }
    assert!(
        parts[0].contains(">1: Stud: 2.4 x 0.038</text>"),
        "{}",
        parts[0]
    );
    assert!(!parts[1].contains("<text"), "{}", parts[1]);
}

#[test]
fn a_part_shows_what_fits_and_the_list_under_the_diagram_names_every_part() {
    let html = page(&view());
    let first = blocks(&html, "<figure>", "</figure>")[0];
    let texts: Vec<Vec<&str>> = blocks(first, "<g class=\"part\">", "</g>")
        .iter()
        .map(|part| {
            blocks(part, "<text", "</text>")
                .iter()
                .map(|t| t.split_once('>').unwrap().1)
                .collect()
        })
        .collect();
    // At 250 mm for 2.4 m: 83 x 31, 62 x 31, 21 x 10 and 1 x 1 mm.
    assert_eq!(
        texts,
        vec![
            vec!["1: Top: 0.8 x 0.3"],
            vec!["2: Shelf: 0.6 x 0.3"],
            vec!["3: Cleat"],
            vec![],
        ]
    );
    let list = blocks(first, "<ol class=\"parts\">", "</ol>");
    assert_eq!(list.len(), 1);
    assert_eq!(
        blocks(list[0], "<li>", "</li>"),
        vec![
            "Top: 0.8 x 0.3",
            "Shelf: 0.6 x 0.3",
            "Cleat: 0.2 x 0.1",
            "Shim: 0.01 x 0.01",
        ]
    );
}

#[test]
fn only_the_number_is_shown_where_the_name_does_not_fit() {
    let mut view = view();
    // 6 mm wide at 250 mm for 2.4 m.
    view.groups[0].pieces[1].parts = vec![part("Upright: 1 x 1", [0.0, 0.0], [0.0576, 0.3])];
    let html = page(&view);
    let second = blocks(&html, "<figure>", "</figure>")[1];
    let texts = blocks(second, "<text", "</text>");
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].split_once('>').unwrap().1, "1");
}

#[test]
fn parts_with_no_place_are_listed_last() {
    let html = page(&view());
    let section = blocks(&html, "<section class=\"unplaced\">", "</section>");
    assert_eq!(section.len(), 1);
    assert!(section[0].contains("<h2>Not placed</h2>"));
    assert_eq!(blocks(section[0], "<li>", "</li>"), view().unplaced);
    assert!(html.find("class=\"unplaced\"") > html.rfind("class=\"group\""));

    let mut view = view();
    view.unplaced.clear();
    let html = page(&view);
    assert!(!html.contains("Not placed"));
    assert!(!html.contains("No parts"));
}

#[test]
fn an_empty_layout_says_so() {
    let html = page(&LayoutView::default());
    assert!(html.contains("<p>No parts</p>"), "{html}");
    assert!(!html.contains("<svg"));
}

#[test]
fn every_text_from_the_model_is_escaped() {
    let bad = "<b>&\"'</b>";
    let safe = "&lt;b&gt;&amp;&quot;&#39;&lt;/b&gt;";
    let mut view = view();
    view.groups[0].name = bad.to_owned();
    view.groups[0].buy = vec![bad.to_owned()];
    view.groups[0].waste = bad.to_owned();
    view.groups[0].pieces[0].title = bad.to_owned();
    view.groups[0].pieces[0].parts[0].label = format!("{bad}: 1 x 2");
    view.unplaced = vec![bad.to_owned()];
    let html = cut_layout_html(&view, bad, allowances(), inches());
    assert!(!html.contains("<b>"), "{html}");
    for text in [
        format!("<title>Cut Layout: {safe}</title>"),
        format!("<h1>Cut Layout: {safe}</h1>"),
        format!("<h2>{safe}</h2>"),
        format!("<p>{safe}</p>"),
        format!("<figcaption>{safe}</figcaption>"),
        format!("<title>{safe}: 1 x 2</title>"),
        format!("<li>{safe}: 1 x 2</li>"),
        format!(">1: {safe}: 1 x 2</text>"),
        format!("<li>{safe}</li>"),
    ] {
        assert!(html.contains(&text), "lacks {text}: {html}");
    }
}

// -- the file name and dialogs ----------------------------------------------------------------

#[test]
fn the_page_is_named_after_the_document() {
    let dir = std::env::temp_dir();
    let request = cut_layout_request(&dir.join("shed.drydock"));
    assert_eq!(request.name, "shed-cut-layout.html");
    assert_eq!(request.dir, dir);
    assert_eq!(request.kind, PickKind::SaveFile);
    assert_eq!(request.title, "Save Cut Layout");
    assert_eq!(request.filters.len(), 1);
    assert_eq!(request.filters[0].label, "HTML");
    assert_eq!(request.filters[0].extensions, ["html"]);
    assert_ne!(
        request.purpose,
        csv_request(&dir.join("shed.drydock")).purpose
    );
    assert_eq!(
        finish_path(request.purpose, dir.join("plan")),
        dir.join("plan.html")
    );
    assert_eq!(
        finish_path(request.purpose, dir.join("plan.htm")),
        dir.join("plan.htm")
    );
}

#[test]
fn our_own_save_dialog_adds_the_extension() {
    let dir = std::env::temp_dir().join(format!("drydock-cutplan-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let request = cut_layout_request(&dir.join("shed.drydock"));
    let PickPurpose::Save(mode) = request.purpose else {
        panic!("{request:?}");
    };
    let dialog = SaveDialog::with_mode(dir.clone(), "plan".to_owned(), mode);
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            |root, s: &mut (SaveDialog, Option<PathBuf>)| {
                let ctx = root.ctx().clone();
                if let SaveOutcome::Save(path) = s.0.show(&ctx) {
                    s.1 = Some(path);
                }
            },
            (dialog, None),
        );
    h.run();
    h.get_by_label("Save Cut Layout");
    h.get_by_label("Save").click();
    h.run();
    assert_eq!(h.state().1, Some(dir.join("plan.html")));
    std::fs::remove_dir_all(dir).unwrap();
}

// -- the button and the app -------------------------------------------------------------------

fn window(model: Model) -> Harness<'static, (CutLayoutDialog, Model)> {
    let mut dialog = CutLayoutDialog::new(None);
    dialog.open = true;
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 1200.0))
        .build_ui_state(
            |root, s: &mut (CutLayoutDialog, Model)| {
                let ctx = root.ctx().clone();
                cut_layout_window(&ctx, &mut s.0, false, None, Some(&s.1));
            },
            (dialog, model),
        );
    h.ctx.set_fonts(look::font_definitions());
    h.run();
    h
}

#[test]
fn the_window_has_a_save_button() {
    let mut model = Model::new();
    let item = StockItem::sheet("Birch ply", 0.75 * IN, 96.0 * IN, 48.0 * IN);
    let ply = model.add_stock_item(item, &mut ModelEdit::new()).unwrap();
    let (def, _) = board(&mut model, "Top", v(30.0 * IN, 12.0 * IN, 0.75 * IN));
    model
        .set_made_from(def, Some(ply), &mut ModelEdit::new())
        .unwrap();
    place_root(&mut model, def, DMat4::IDENTITY);

    let mut h = window(model);
    assert!(!h.state().0.save_clicked);
    h.get_by_label("Save as HTML...").click();
    h.run();
    assert!(h.state().0.save_clicked);
}

#[test]
fn there_is_nothing_to_save_without_parts() {
    let mut h = window(Model::new());
    let button = h.get_by_label("Save as HTML...");
    assert!(button.accesskit_node().is_disabled());
    button.click();
    h.run();
    assert!(!h.state().0.save_clicked);
}

#[test]
fn the_app_asks_for_a_file_and_writes_the_page() {
    let windows = include_str!("../src/app/windows.rs");
    for text in ["save_clicked", "cut_layout_request", "cut_layout_html"] {
        assert!(windows.contains(text), "app/windows.rs lacks {text}");
    }
    let app = include_str!("../src/app.rs");
    assert!(app.contains("self.write_cut_layout_html("));
}

#[test]
fn the_guide_and_readme_say_the_layout_can_be_saved() {
    let guide = include_str!("../../../../docs/guide/cut-list.md");
    assert!(guide.contains("Save as HTML..."));
    let readme = include_str!("../../../../README.md");
    assert!(readme.contains("printable"));
}
