// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `docs/specs/m12-cursor-set.md`: which cursor the viewport asks
//! egui for. Driven with egui_kittest; the request is read back from the context's
//! platform output of the last frame.

use std::sync::Arc;

use drydock::cursor_set::{apply, cursor_image, effective_tool};
use drydock::cursors;
use drydock::input::Tool;
use eframe::egui;
use egui_kittest::Harness;

const ALL: [Tool; 18] = [
    Tool::Orbit,
    Tool::Pan,
    Tool::Zoom,
    Tool::Select,
    Tool::Line,
    Tool::Rectangle,
    Tool::Circle,
    Tool::Arc,
    Tool::Arc3,
    Tool::PushPull,
    Tool::Rotate,
    Tool::Move,
    Tool::Scale,
    Tool::Tape,
    Tool::Erase,
    Tool::Paint,
    Tool::Offset,
    Tool::FollowMe,
];

/// Run one frame that calls `apply` and return (image, icon) as egui holds them.
fn requested(
    tool: Tool,
    grip: Option<egui::CursorIcon>,
    middle: bool,
    shift: bool,
) -> (Option<egui::CustomCursorImage>, egui::CursorIcon) {
    let mut h = Harness::new_ui(move |ui| apply(ui.ctx(), tool, grip, middle, shift));
    h.run();
    let o = &h.output().platform_output;
    (o.cursor_image.clone(), o.cursor_icon)
}

#[test]
fn select_has_no_image() {
    assert!(cursor_image(Tool::Select).is_none());
    let (image, icon) = requested(Tool::Select, None, false, false);
    assert!(image.is_none());
    assert_eq!(icon, egui::CursorIcon::Default);
}

#[test]
fn every_other_tool_gets_its_image_and_hotspot() {
    for tool in ALL.into_iter().filter(|t| *t != Tool::Select) {
        let image = cursor_image(tool).unwrap_or_else(|| panic!("{tool:?}: no image"));
        assert_eq!(image.size, [32, 32], "{tool:?}");
        assert_eq!(image.rgba.len(), 32 * 32 * 4, "{tool:?}");
        let (x, y) = cursors::hotspot(tool).unwrap();
        assert_eq!(image.hotspot, [x as u16, y as u16], "{tool:?}");
        // Same pixels as the PNG, straight alpha.
        let png = image::load_from_memory(cursors::image_png(tool).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(&image.rgba[..], png.as_raw().as_slice(), "{tool:?}");
        // The hotspot pixel is inside the image and not fully transparent.
        let at = ((y * 32 + x) * 4 + 3) as usize;
        assert!(
            image.rgba[at] > 0,
            "{tool:?}: hotspot on a transparent pixel"
        );
    }
}

#[test]
fn images_are_decoded_once() {
    for tool in ALL.into_iter().filter(|t| *t != Tool::Select) {
        let a = cursor_image(tool).unwrap();
        let b = cursor_image(tool).unwrap();
        assert!(Arc::ptr_eq(&a.rgba, &b.rgba), "{tool:?}");
    }
    let line = cursor_image(Tool::Line).unwrap();
    let rect = cursor_image(Tool::Rectangle).unwrap();
    assert!(!Arc::ptr_eq(&line.rgba, &rect.rgba));
}

#[test]
fn apply_requests_the_tools_image() {
    for tool in ALL.into_iter().filter(|t| *t != Tool::Select) {
        // Shift is off, so the Orbit tool stays Orbit.
        let (image, _) = requested(tool, None, false, false);
        let want = cursor_image(tool).unwrap();
        let got = image.unwrap_or_else(|| panic!("{tool:?}: no image requested"));
        assert_eq!(got.size, want.size, "{tool:?}");
        assert_eq!(got.hotspot, want.hotspot, "{tool:?}");
        assert_eq!(&got.rgba[..], &want.rgba[..], "{tool:?}");
    }
}

#[test]
fn tools_have_different_cursors() {
    let line = requested(Tool::Line, None, false, false).0.unwrap();
    let paint = requested(Tool::Paint, None, false, false).0.unwrap();
    assert_ne!(&line.rgba[..], &paint.rgba[..]);
    assert_ne!(line.hotspot, paint.hotspot);
}

#[test]
fn a_grip_wins_over_the_tool_image() {
    for grip in [
        egui::CursorIcon::Move,
        egui::CursorIcon::Grab,
        egui::CursorIcon::ResizeNwSe,
        egui::CursorIcon::ResizeNeSw,
    ] {
        let (image, icon) = requested(Tool::Move, Some(grip), false, false);
        assert!(image.is_none(), "{grip:?}");
        assert_eq!(icon, grip);
    }
}

#[test]
fn the_image_does_not_stick_after_the_tool_changes() {
    // One context over several frames: Line, then Select, then a grip.
    let tool = std::rc::Rc::new(std::cell::Cell::new(Tool::Line));
    let grip = std::rc::Rc::new(std::cell::Cell::new(None));
    let (t, g) = (tool.clone(), grip.clone());
    let mut h = Harness::new_ui(move |ui| apply(ui.ctx(), t.get(), g.get(), false, false));
    h.run();
    assert!(h.output().platform_output.cursor_image.clone().is_some());
    tool.set(Tool::Select);
    h.run();
    assert!(h.output().platform_output.cursor_image.clone().is_none());
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Default
    );
    tool.set(Tool::Rotate);
    h.run();
    assert!(h.output().platform_output.cursor_image.clone().is_some());
    grip.set(Some(egui::CursorIcon::Grab));
    h.run();
    assert!(h.output().platform_output.cursor_image.clone().is_none());
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Grab
    );
}

#[test]
fn middle_drag_and_shift_pick_orbit_or_pan() {
    // (tool, middle, shift) -> shown tool
    for (tool, middle, shift, want) in [
        (Tool::Line, false, false, Tool::Line),
        (Tool::Line, true, false, Tool::Orbit),
        (Tool::Line, true, true, Tool::Pan),
        (Tool::Select, true, false, Tool::Orbit),
        (Tool::Select, true, true, Tool::Pan),
        (Tool::Select, false, true, Tool::Select),
        (Tool::Orbit, false, false, Tool::Orbit),
        (Tool::Orbit, false, true, Tool::Pan),
        (Tool::Pan, false, false, Tool::Pan),
        (Tool::Zoom, false, false, Tool::Zoom),
        (Tool::Zoom, true, false, Tool::Orbit),
        (Tool::Move, false, true, Tool::Move),
    ] {
        assert_eq!(
            effective_tool(tool, middle, shift),
            want,
            "{tool:?} {middle} {shift}"
        );
    }
    // And apply shows that cursor.
    let (image, _) = requested(Tool::Select, None, true, false);
    assert_eq!(
        image.unwrap().hotspot,
        cursor_image(Tool::Orbit).unwrap().hotspot
    );
    let (image, _) = requested(Tool::Line, None, true, true);
    assert_eq!(
        &image.unwrap().rgba[..],
        &cursor_image(Tool::Pan).unwrap().rgba[..]
    );
}

// --- The cursor must not outlive the frame that asked for it (#59) ---

use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy)]
struct Rects {
    text: egui::Rect,
    empty: egui::Rect,
    viewport: egui::Rect,
    edge: egui::Rect,
}

impl Default for Rects {
    fn default() -> Self {
        let r = egui::Rect::NOTHING;
        Rects {
            text: r,
            empty: r,
            viewport: r,
            edge: r,
        }
    }
}

/// A resizable left panel (a text field on top, empty space below) next to a "viewport"
/// area that calls `apply` for `tool` while the pointer is over it.
fn scene(tool: Tool) -> (Harness<'static>, Rc<Cell<Rects>>) {
    let rects = Rc::new(Cell::new(Rects::default()));
    let r = rects.clone();
    let mut text = String::new();
    let h = Harness::new_ui(move |ui| {
        let mut now = r.get();
        let panel = egui::Panel::left("side")
            .resizable(true)
            .default_size(160.0)
            .show(ui, |ui| {
                let edit = ui.add(egui::TextEdit::singleline(&mut text));
                now.text = edit.rect;
                now.empty = egui::Rect::from_min_size(
                    ui.cursor().min + egui::vec2(10.0, 40.0),
                    egui::vec2(60.0, 60.0),
                );
                ui.allocate_space(egui::vec2(10.0, 150.0));
            });
        let outer = panel.response.rect;
        now.edge = egui::Rect::from_center_size(
            egui::pos2(outer.right() - 2.0, outer.center().y),
            egui::vec2(2.0, 20.0),
        );
        let area = ui.available_rect_before_wrap();
        now.viewport = area;
        if ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| area.contains(p))
        {
            apply(ui.ctx(), tool, None, false, false);
        }
        r.set(now);
    });
    (h, rects)
}

fn shown(h: &Harness<'_>) -> (Option<egui::CustomCursorImage>, egui::CursorIcon) {
    let o = &h.output().platform_output;
    (o.cursor_image.clone(), o.cursor_icon)
}

#[test]
fn the_text_cursor_goes_back_to_the_arrow_in_empty_panel_space() {
    let (mut h, rects) = scene(Tool::Select);
    h.run();
    h.hover_at(rects.get().text.center());
    h.run();
    assert_eq!(shown(&h).1, egui::CursorIcon::Text);
    h.hover_at(rects.get().empty.center());
    h.run();
    let (image, icon) = shown(&h);
    assert_eq!(icon, egui::CursorIcon::Default);
    assert!(image.is_none());
}

#[test]
fn a_tool_image_does_not_follow_the_pointer_into_a_panel() {
    let (mut h, rects) = scene(Tool::Line);
    h.run();
    h.hover_at(rects.get().viewport.center());
    h.run();
    assert!(shown(&h).0.is_some(), "the Line image over the viewport");
    h.hover_at(rects.get().empty.center());
    h.run();
    let (image, icon) = shown(&h);
    assert!(image.is_none());
    assert_eq!(icon, egui::CursorIcon::Default);
    // And into the text field and back out again.
    h.hover_at(rects.get().text.center());
    h.run();
    assert_eq!(shown(&h), (None, egui::CursorIcon::Text));
    h.hover_at(rects.get().empty.center());
    h.run();
    assert_eq!(shown(&h), (None, egui::CursorIcon::Default));
}

#[test]
fn a_resize_cursor_goes_back_to_the_arrow_after_the_panel_edge() {
    let (mut h, rects) = scene(Tool::Line);
    h.run();
    h.hover_at(rects.get().viewport.center());
    h.run();
    h.hover_at(rects.get().edge.center());
    h.run();
    assert!(
        matches!(
            shown(&h).1,
            egui::CursorIcon::ResizeHorizontal | egui::CursorIcon::ResizeColumn
        ),
        "over the panel edge: {:?}",
        shown(&h).1
    );
    h.hover_at(rects.get().empty.center());
    h.run();
    assert_eq!(shown(&h), (None, egui::CursorIcon::Default));
}

#[test]
fn the_cursor_set_code_keeps_nothing_between_frames() {
    // No plugin that copies one frame's cursor into the next.
    let src = include_str!("../src/cursor_set.rs");
    assert!(!src.contains("add_plugin"), "no plugin may be installed");
    assert!(!src.contains("StickyCursorOutput"));
}
