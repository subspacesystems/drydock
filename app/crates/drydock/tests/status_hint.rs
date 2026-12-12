// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-status-bar-overlap: the tool hint on the right of the status bar gives way to the
//! messages on the left. See docs/specs/m14-status-bar-overlap.md.
//!
//! The row below is laid out like `App::status_bar`: left to right inside `ui.horizontal`,
//! then a right-to-left group with the projection, the tool name and the hint.

use drydock::chrome::status_hint;
use eframe::egui::{self, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const HINT: &str = "Click the opposite corner or type two lengths and press Enter. Esc cancels.";
const REFUSAL: &str = "That is bigger than the sheet.";
const SAVED: &str = "Saved cabinet2.drydock";
const FILE: &str = "cabinet2.drydock";

fn row(width: f32, hint: &'static str) -> Harness<'static> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(width, 40.0))
        .build_ui(move |ui| {
            ui.horizontal(|ui| {
                ui.label(FILE);
                ui.separator();
                ui.colored_label(egui::Color32::RED, REFUSAL);
                ui.separator();
                ui.label(SAVED);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Perspective");
                    ui.separator();
                    ui.label("Panel");
                    ui.separator();
                    status_hint(ui, hint);
                });
            });
        });
    h.run();
    h
}

fn rect(h: &Harness<'_>, label: &str) -> Rect {
    let r = h.get_by_label(label).rect();
    Rect::from_min_max(egui::pos2(r.min.x, r.min.y), egui::pos2(r.max.x, r.max.y))
}

#[test]
fn a_hint_that_does_not_fit_stays_clear_of_the_messages() {
    let h = row(640.0, HINT);
    let hint = rect(&h, HINT);
    for other in [FILE, REFUSAL, SAVED, "Panel", "Perspective"] {
        let other_rect = rect(&h, other);
        assert!(
            !hint.intersects(other_rect),
            "hint {hint:?} overlaps {other:?} at {other_rect:?}"
        );
    }
}

#[test]
fn the_hint_ends_left_of_the_tool_name_and_starts_right_of_the_last_message() {
    let h = row(640.0, HINT);
    let hint = rect(&h, HINT);
    assert!(hint.right() <= rect(&h, "Panel").left() + 0.5);
    assert!(hint.left() >= rect(&h, SAVED).right() - 0.5);
}

#[test]
fn a_cut_off_hint_is_narrower_than_a_hint_with_room() {
    let narrow = rect(&row(640.0, HINT), HINT);
    let wide = rect(&row(1600.0, HINT), HINT);
    assert!(
        narrow.width() < wide.width() - 20.0,
        "narrow {narrow:?}, wide {wide:?}"
    );
}

#[test]
fn a_hint_with_room_is_not_cut_and_does_not_wrap() {
    let wide = rect(&row(1600.0, HINT), HINT);
    // One line of text, and wide enough for 75 characters.
    assert!(wide.height() < 30.0, "{wide:?}");
    assert!(wide.width() > 350.0, "{wide:?}");
}

#[test]
fn the_row_keeps_one_line_when_the_hint_is_cut() {
    let narrow = rect(&row(640.0, HINT), HINT);
    assert!(narrow.height() < 30.0, "{narrow:?}");
    assert!(narrow.width() > 0.0, "{narrow:?}");
}

#[test]
fn a_short_hint_is_whole_at_any_width_that_fits_it() {
    let short = "Ctrl: copy";
    let h = row(640.0, short);
    let r = rect(&h, short);
    let overlap = rect(&h, SAVED);
    assert!(!r.intersects(overlap));
    // Not cut: about as wide as the same hint in a roomy row.
    let roomy = rect(&row(1600.0, short), short);
    assert!(
        (r.width() - roomy.width()).abs() < 1.0,
        "{r:?} vs {roomy:?}"
    );
}
