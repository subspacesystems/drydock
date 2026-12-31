// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m22-tag-icons: the Tags panel's Add, No tag, Assign and delete buttons are icon buttons
//! with tooltips. See docs/specs/m22-tag-icons.md.

use drydock::icons::{self, BUTTON_SIZE, Icon};
use drydock::tags_panel::*;
use drydock_kernel::model::*;
use eframe::egui::{Color32, Rect, Shape, TextureId, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

const WIDTH: f32 = 240.0;

const ADD: &str = "Add";
const NO_TAG: &str = "No tag";
const ASSIGN: &str = "Assign selection to Walls";
const DELETE: &str = "Delete Walls";

/// Label, icon and tooltip of every button.
const BUTTONS: [(&str, Icon, &str); 4] = [
    (ADD, Icon::New, "New tag"),
    (NO_TAG, Icon::TagOff, "Remove the tag from the selection"),
    (ASSIGN, Icon::Tag, "Assign the selection to this tag"),
    (DELETE, Icon::Purge, "Delete this tag"),
];

struct State {
    panel: TagsPanel,
    model: Model,
}

fn harness(selected: usize) -> Harness<'static, State> {
    let mut model = Model::new();
    model.add_tag("Walls", &mut ModelEdit::new()).unwrap();
    let mut h = Harness::builder()
        .with_size(vec2(500.0, 400.0))
        .build_ui_state(
            |ui, state: &mut State| {
                ui.allocate_ui(vec2(WIDTH, 300.0), |ui| {
                    ui.set_max_width(WIDTH);
                    tags_panel(ui, &mut state.panel, &state.model);
                });
                // One plain button per icon, to learn which texture each icon is drawn from.
                ui.horizontal(|ui| {
                    for (label, icon, _) in BUTTONS {
                        icons::icon_button(ui, icon, &reference(label), "", false);
                    }
                });
            },
            State {
                panel: TagsPanel {
                    selected,
                    ..TagsPanel::default()
                },
                model,
            },
        );
    h.run();
    h.run();
    h
}

fn flat(shape: &Shape, out: &mut Vec<Shape>) {
    if let Shape::Vec(v) = shape {
        v.iter().for_each(|s| flat(s, out));
    } else {
        out.push(shape.clone());
    }
}

fn shapes(h: &Harness<'_, State>) -> Vec<Shape> {
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        flat(&clipped.shape, &mut out);
    }
    out
}

/// Textured quads (bounds, tint, texture) other than the font atlas.
fn quads(shapes: &[Shape]) -> Vec<(Rect, Color32, TextureId)> {
    let mut out = Vec::new();
    for shape in shapes {
        match shape {
            Shape::Mesh(m) if m.texture_id != TextureId::Managed(0) => {
                if let Some(first) = m.vertices.first() {
                    let mut rect = Rect::NOTHING;
                    m.vertices.iter().for_each(|v| rect.extend_with(v.pos));
                    out.push((rect, first.color, m.texture_id));
                }
            }
            Shape::Rect(r) if r.fill_texture_id() != TextureId::default() => {
                out.push((r.rect, r.fill, r.fill_texture_id()));
            }
            _ => {}
        }
    }
    out
}

fn reference(label: &str) -> String {
    format!("Reference: {label}")
}

/// The texture and tint of the one image inside the button labelled `label`.
fn image_in(h: &Harness<'_, State>, label: &str) -> (TextureId, Color32) {
    let button = h.get_by_label(label).rect();
    let inside: Vec<_> = quads(&shapes(h))
        .into_iter()
        .filter(|(r, _, _)| button.expand(0.5).contains_rect(*r))
        .collect();
    assert_eq!(inside.len(), 1, "one image in {label}");
    (inside[0].2, inside[0].1)
}

/// The tint of the button labelled `label`, which must show the icon of its reference.
fn tint(h: &Harness<'_, State>, label: &str) -> Color32 {
    let (texture, tint) = image_in(h, label);
    let (want, _) = image_in(h, &reference(label));
    assert_eq!(texture, want, "{label} shows the wrong icon");
    tint
}

#[test]
fn each_button_is_a_square_icon_button_with_its_icon() {
    let h = harness(1);
    for (label, _, _) in BUTTONS {
        let size = h.get_by_label(label).rect().size();
        assert!(
            (size - vec2(BUTTON_SIZE, BUTTON_SIZE)).length() < 0.5,
            "{label}: {size:?}"
        );
        tint(&h, label);
    }
}

#[test]
fn the_buttons_show_no_text() {
    let h = harness(1);
    for shape in shapes(&h) {
        if let Shape::Text(text) = shape {
            let text = text.galley.text();
            assert!(
                !["Add", "No tag", "Assign", "x"].contains(&text),
                "text button left: {text:?}"
            );
        }
    }
}

#[test]
fn hovering_each_button_says_what_it_does() {
    for (label, _, tooltip) in BUTTONS {
        let mut h = harness(1);
        h.get_by_label(label).hover();
        for _ in 0..90 {
            h.step();
        }
        h.run();
        assert!(h.query_by_label(tooltip).is_some(), "{label}: {tooltip}");
    }
}

#[test]
fn the_disabled_buttons_still_say_what_they_do() {
    for (label, _, tooltip) in [BUTTONS[1], BUTTONS[2]] {
        let mut h = harness(0);
        h.get_by_label(label).hover();
        for _ in 0..90 {
            h.step();
        }
        h.run();
        assert!(h.query_by_label(tooltip).is_some(), "{label}: {tooltip}");
    }
}

#[test]
fn assign_and_no_tag_are_disabled_and_greyed_without_a_selection() {
    let without = harness(0);
    let with = harness(1);
    for (label, _, _) in BUTTONS {
        let needs_selection = label == ASSIGN || label == NO_TAG;
        let disabled = without.get_by_label(label).accesskit_node().is_disabled();
        assert_eq!(disabled, needs_selection, "{label}");
        assert!(
            !with.get_by_label(label).accesskit_node().is_disabled(),
            "{label}"
        );
        let (a, b) = (tint(&without, label), tint(&with, label));
        assert_eq!(a != b, needs_selection, "{label}: {a:?} and {b:?}");
    }
}

#[test]
fn add_and_no_tag_share_the_top_row() {
    let h = harness(1);
    let add = h.get_by_label(ADD).rect();
    let no_tag = h.get_by_label(NO_TAG).rect();
    assert!((add.center().y - no_tag.center().y).abs() < 0.5);
    assert!(add.max.x <= no_tag.min.x);
    assert!(add.max.y <= h.get_by_label(DELETE).rect().min.y);
}

#[test]
fn everything_in_a_row_is_centred_on_one_line() {
    let h = harness(1);
    let centre = |label: &str| h.get_by_label(label).rect().center().y;
    let want = centre(DELETE);
    for label in ["Visible: Walls", "Walls", ASSIGN] {
        let y = centre(label);
        assert!((y - want).abs() <= 1.5, "{label} at {y}, delete at {want}");
    }
}
