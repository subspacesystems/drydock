// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The pure parts of the toolbar, panel and status bar code
//! (`docs/specs/m17-split-app-panels.md`).

use drydock::chrome::{measurement_label, texture_warnings_label};
use drydock::dock::{
    DockLayout, EDGE_ZONE, PanelId, Side, StackRow, drop_middles, drop_tint_rect, float_changed,
    sync_stack_rows,
};
use drydock::input::Tool;
use drydock::toolbars::{Edge, ToolbarLayout, edge_rects};
use eframe::egui::{Rect, pos2, vec2};

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Entity Info and Materials open and expanded, the other panels closed: the layout most
/// of these tests start from.
fn two_open() -> DockLayout {
    let mut layout = DockLayout::default();
    layout.set_collapsed(PanelId::EntityInfo, false);
    layout.set_open(PanelId::Components, false);
    layout.set_open(PanelId::Tags, false);
    layout
}

fn row(collapsed: bool, weight: f32) -> StackRow {
    StackRow { collapsed, weight }
}

const IDS: [PanelId; 2] = [PanelId::EntityInfo, PanelId::Materials];

#[test]
fn a_column_with_another_panel_count_starts_its_rows_again() {
    let mut layout = two_open();
    layout.set_collapsed(PanelId::Materials, true);
    let mut rows = vec![row(true, 3.0)];
    sync_stack_rows(&mut rows, &layout, &IDS);
    assert_eq!(rows, [row(false, 1.0), row(true, 1.0)]);
}

#[test]
fn a_column_with_the_same_count_keeps_its_weights() {
    let mut layout = two_open();
    layout.set_collapsed(PanelId::EntityInfo, true);
    let mut rows = vec![row(false, 3.0), row(true, 0.5)];
    sync_stack_rows(&mut rows, &layout, &IDS);
    assert_eq!(rows, [row(true, 3.0), row(false, 0.5)]);
}

#[test]
fn a_floating_panel_changes_beyond_half_a_point() {
    let stored = rect(100.0, 100.0, 200.0, 300.0);
    assert!(!float_changed(stored, stored));
    assert!(!float_changed(stored, rect(100.4, 100.0, 200.0, 300.4)));
    assert!(!float_changed(stored, rect(100.5, 100.0, 200.0, 300.0)));
    assert!(float_changed(stored, rect(100.6, 100.0, 200.0, 300.0)));
    assert!(float_changed(stored, rect(100.0, 100.0, 200.0, 301.0)));
    // The corner is judged by its distance, not per axis.
    assert!(float_changed(stored, rect(100.4, 100.4, 200.0, 300.0)));
}

#[test]
fn the_tint_covers_the_drawn_column() {
    let screen = rect(0.0, 0.0, 1000.0, 800.0);
    let left = rect(0.0, 20.0, 240.0, 700.0);
    let right = rect(760.0, 20.0, 240.0, 700.0);
    let columns = [(Side::Left, left), (Side::Right, right)];
    assert_eq!(drop_tint_rect(Side::Left, screen, &columns), left);
    assert_eq!(drop_tint_rect(Side::Right, screen, &columns), right);
}

#[test]
fn the_tint_without_a_column_is_a_strip_on_that_side() {
    let screen = rect(10.0, 20.0, 1000.0, 800.0);
    assert_eq!(
        drop_tint_rect(Side::Left, screen, &[]),
        rect(10.0, 20.0, EDGE_ZONE, 800.0)
    );
    assert_eq!(
        drop_tint_rect(Side::Right, screen, &[(Side::Left, screen)]),
        rect(1010.0 - EDGE_ZONE, 20.0, EDGE_ZONE, 800.0)
    );
}

#[test]
fn a_dropped_panel_is_placed_among_the_others_in_that_column() {
    let mut layout = two_open();
    layout.dock(PanelId::Tags, Side::Right, usize::MAX);
    let screen = rect(0.0, 0.0, 1000.0, 800.0);
    // Out of order, with a panel of no column; Materials has no rectangle.
    let rects = [
        (PanelId::Tags, rect(760.0, 500.0, 240.0, 100.0)),
        (PanelId::Components, rect(0.0, 0.0, 240.0, 100.0)),
        (PanelId::EntityInfo, rect(760.0, 0.0, 240.0, 200.0)),
    ];
    let near_right = pos2(995.0, 400.0);
    assert_eq!(
        drop_middles(&layout, screen, near_right, PanelId::Shadows, &rects),
        [100.0, 550.0]
    );
    assert_eq!(
        drop_middles(&layout, screen, near_right, PanelId::EntityInfo, &rects),
        [550.0]
    );
    let middle = pos2(500.0, 400.0);
    assert!(drop_middles(&layout, screen, middle, PanelId::Shadows, &rects).is_empty());
}

#[test]
fn a_toolbar_is_placed_among_the_others_on_that_edge() {
    let mut layout = ToolbarLayout::default();
    let drawn: Vec<(usize, Rect)> = [3, 0, 2, 4]
        .into_iter()
        .map(|i| (i, rect(i as f32 * 100.0, 0.0, 90.0, 30.0)))
        .collect();
    let lefts = |layout: &ToolbarLayout, index, edge| -> Vec<f32> {
        edge_rects(layout, &drawn, index, edge)
            .iter()
            .map(|r| r.left())
            .collect()
    };
    // Docked order, not drawn order; toolbar 1 has no rectangle.
    assert_eq!(lefts(&layout, 2, Edge::Top), [0.0, 300.0, 400.0]);
    assert!(lefts(&layout, 2, Edge::Left).is_empty());
    // A toolbar from elsewhere leaves the whole edge.
    layout.float(2, 50.0, 50.0);
    assert_eq!(lefts(&layout, 2, Edge::Top), [0.0, 300.0, 400.0]);
    layout.dock(2, Edge::Left, 0);
    assert_eq!(lefts(&layout, 0, Edge::Left), [200.0]);
}

#[test]
fn a_copying_move_labels_its_distance() {
    assert_eq!(
        measurement_label("Distance", Tool::Move, true),
        "Distance (copy)"
    );
    assert_eq!(measurement_label("Distance", Tool::Move, false), "Distance");
    assert_eq!(measurement_label("Distance", Tool::Line, true), "Distance");
    assert_eq!(measurement_label("Angle", Tool::Move, true), "Angle");
}

#[test]
fn texture_warnings_are_counted() {
    assert_eq!(texture_warnings_label(1), "1 texture warning");
    assert_eq!(texture_warnings_label(2), "2 texture warnings");
}
