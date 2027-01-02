// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The viewport and editor overlay painting for the viewer window
//! (`docs/specs/m17-split-app-overlays.md`).

use drydock::editor::Viewport as EditorViewport;
use drydock::hints::{axis_color, hint_label, shows_guide, shows_label};
use drydock::icons::{self, Icon};
use drydock::input::Tool;
use drydock::look;
use drydock::overlay::{self, Primitive};
use drydock::print_setup;
use drydock::solid_ui::mark_primitives;
use drydock::texture_handles;
use drydock_kernel::model::BodyId;
use drydock_kernel::tools::plane::DrawPlane;
use drydock_kernel::tools::scale;
use eframe::egui::{self, Color32, Pos2, Rect};
use glam::{DMat4, DVec3};

use super::App;

const ACCENT_COLOR: Color32 = Color32::from_rgb(230, 140, 25);
const PREVIEW_COLOR: Color32 = Color32::from_rgb(55, 60, 70);
/// The Rotate protractor's radius on screen before its start point is placed.
const PROTRACTOR_PX: f64 = 48.0;

impl App {
    /// Make the offscreen target match the panel, re-render if needed, and paint it.
    pub(super) fn paint_viewport(&mut self, ui: &egui::Ui, frame: &eframe::Frame, rect: Rect) {
        let theme = look::theme_of(&ui.ctx().global_style().visuals);
        let mut extra = if self.view.axes {
            overlay::axis_lines(
                self.open_transform(),
                self.view.camera.distance * 100.0,
                ui.ctx().pixels_per_point(),
                theme,
            )
        } else {
            Vec::new()
        };
        if self.view.bed_visible {
            extra.extend(print_setup::bed_outline(
                &self.view.bed,
                ui.ctx().pixels_per_point(),
            ));
        }
        let (Some(gpu), Some(state)) = (&mut self.gpu, frame.wgpu_render_state()) else {
            return;
        };
        let scale = ui.ctx().pixels_per_point();
        let width = (rect.width() * scale).round().max(1.0) as u32;
        let height = (rect.height() * scale).round().max(1.0) as u32;
        let resized = gpu
            .viewport
            .as_ref()
            .is_none_or(|v| (v.width, v.height) != (width, height));
        if resized {
            let viewport = gpu.renderer.viewport(&state.device, width, height);
            let mut egui_renderer = state.renderer.write();
            match gpu.texture {
                Some(id) => egui_renderer.update_egui_texture_from_wgpu_texture(
                    &state.device,
                    &viewport.display_view,
                    wgpu::FilterMode::Linear,
                    id,
                ),
                None => {
                    gpu.texture = Some(egui_renderer.register_native_texture(
                        &state.device,
                        &viewport.display_view,
                        wgpu::FilterMode::Linear,
                    ));
                }
            }
            gpu.viewport = Some(viewport);
            self.dirty = true;
        }
        if let Some(viewport) = &gpu.viewport
            && self.dirty
        {
            gpu.renderer.render_with_lines(
                &state.device,
                &state.queue,
                viewport,
                &gpu.scene,
                &self.view.camera,
                &self.style,
                &extra,
            );
            self.dirty = false;
        }
        if let Some(texture) = gpu.texture {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ui.painter().image(texture, rect, uv, Color32::WHITE);
        }
    }

    /// The transform of the open instance, or the identity when none is open.
    fn open_transform(&self) -> DMat4 {
        self.editor
            .as_ref()
            .zip(self.model.as_ref())
            .and_then(|(editor, document)| {
                document
                    .kernel
                    .as_ref()
                    .map(|kernel| editor.path().transform(kernel).unwrap_or(DMat4::IDENTITY))
            })
            .unwrap_or(DMat4::IDENTITY)
    }

    /// Draw the editor's preview, hint, selection and draw plane over the rendered view.
    pub(super) fn paint_overlays(&self, ui: &egui::Ui, rect: Rect) {
        let theme = look::theme_of(&ui.ctx().global_style().visuals);
        let view = EditorViewport {
            camera: self.view.camera,
            size_px: (f64::from(rect.width()), f64::from(rect.height())),
        };
        let projector = view.projector();
        let project = |p: DVec3| {
            projector
                .project(p)
                .map(|q| rect.min + egui::vec2(q.x as f32, q.y as f32))
        };
        let painter = ui.painter();
        let open_transform = self.open_transform();
        let (Some(editor), Some(document)) = (&self.editor, &self.model) else {
            return;
        };
        if editor.tool() == Tool::Select
            && let Some(start) = self.drag_start_px
            && let Some(now) = ui.input(|i| i.pointer.latest_pos())
        {
            let a = rect.min + egui::vec2(start.x as f32, start.y as f32);
            let band = Rect::from_two_pos(a, now);
            // Left to right is a window box, right to left a crossing box.
            let color = if now.x >= a.x {
                ACCENT_COLOR
            } else {
                Color32::from_rgb(60, 160, 60)
            };
            painter.rect_filled(band, 0.0, color.gamma_multiply(0.15));
            painter.rect_stroke(
                band,
                0.0,
                egui::Stroke::new(1.0, color),
                egui::StrokeKind::Inside,
            );
        }
        let plane = editor.draw_plane();
        let preview_color = preview_color(plane);
        for (a, b) in editor.preview() {
            if let (Some(a), Some(b)) = (project(a), project(b)) {
                painter.line_segment([a, b], egui::Stroke::new(1.5, preview_color));
            }
        }
        for (a, b) in editor.paste_preview() {
            if let (Some(a), Some(b)) = (project(a), project(b)) {
                painter.line_segment([a, b], egui::Stroke::new(1.5, preview_color));
            }
        }
        if let Some(model) = &document.kernel {
            for (a, b) in editor.place_preview(model) {
                if let (Some(a), Some(b)) = (project(a), project(b)) {
                    painter.line_segment([a, b], egui::Stroke::new(1.5, preview_color));
                }
            }
            for (a, b) in editor.text_preview(model) {
                if let (Some(a), Some(b)) = (project(a), project(b)) {
                    painter.line_segment([a, b], egui::Stroke::new(1.5, preview_color));
                }
            }
        }
        if let Some(kernel) = &document.kernel {
            let open_body = editor.path().body(kernel).unwrap_or(BodyId::Root);
            let primitives =
                overlay::selection(kernel, open_body, open_transform, editor.selection());
            paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
            if let Some(marks) = self.solid_marks.marks() {
                let primitives = mark_primitives(marks);
                paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
            }
            if let Some(handles) = editor.texture_handles(kernel) {
                let primitives = texture_handles::primitives(&handles);
                let primitives = overlay::transformed(primitives, open_transform);
                paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
            }
            if let Some(face) = editor.pushpull_face()
                && let Some(body) = kernel.body(open_body)
            {
                let primitives = overlay::face_highlight(body.geometry(), face);
                let primitives = overlay::transformed(primitives, open_transform);
                paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
            }
            if let Some(face) = editor.offset_face()
                && let Some(body) = kernel.body(open_body)
            {
                let primitives = overlay::face_highlight(body.geometry(), face);
                let primitives = overlay::transformed(primitives, open_transform);
                paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
            }
            if editor.resizes(kernel) {
                let primitives = overlay::resize_grips(
                    &editor.resize_grips(kernel),
                    editor.resize_hover(),
                    editor.resize_drag().map(|drag| drag.end()),
                );
                let primitives = overlay::transformed(primitives, open_transform);
                paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
            } else if let Some(tool) = editor.scale_tool() {
                let bounds = tool
                    .preview()
                    .or_else(|| scale::bounds(kernel, open_body, editor.selection()));
                if let Some(bounds) = bounds {
                    let primitives = overlay::scale_handles(
                        &bounds,
                        editor.scale_hover(),
                        tool.handle_grabbed(),
                    );
                    let primitives = overlay::transformed(primitives, open_transform);
                    paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
                }
            }
            let primitives = overlay::guides(
                kernel.root().guides(),
                self.view.camera.target,
                self.view.camera.distance * 10.0,
            );
            paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
        }
        if let Some(tool) = editor.rotate_tool() {
            // Before the center click the protractor follows the cursor, so the plane it
            // would rotate in shows; until the start click it keeps a fixed screen size.
            let center = tool.center().or_else(|| editor.hint().map(|h| h.point));
            if let Some(center) = center {
                let preview = tool.preview();
                let (radius, start) = match preview.first() {
                    Some((_, point)) if tool.center().is_some() => {
                        (point.distance(center), Some(*point - center))
                    }
                    _ => (protractor_radius(&view, center, tool.plane()), None),
                };
                let primitives =
                    overlay::protractor(center, tool.plane(), radius, start, tool.angle());
                paint_primitives(painter, &self.view.camera, &primitives, &project, theme);
            }
        }
        if let Some(hint) = editor.hint()
            && let Some(point) = project(hint.point)
        {
            let label = hint_label(&hint, theme);
            let color = Color32::from_rgb(label.color[0], label.color[1], label.color[2]);
            if shows_guide(&hint) {
                let preview = editor.preview();
                if let Some((anchor, _)) = preview.first()
                    && let Some(anchor) = project(*anchor)
                {
                    painter.line_segment([anchor, point], egui::Stroke::new(1.5, color));
                }
            }
            if let Some(axis) = hint.from_point
                && let Some([from, to]) = editor.from_point_guide()
                && let (Some(from), Some(to)) = (project(from), project(to))
            {
                let rgb = axis_color(theme, axis);
                let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                painter.line_segment([from, to], egui::Stroke::new(1.5, color));
            }
            if let Some([from, to]) = editor.pushpull_guide()
                && let (Some(from), Some(to)) = (project(from), project(to))
            {
                painter.extend(egui::Shape::dashed_line(
                    &[from, to],
                    egui::Stroke::new(1.5, color),
                    6.0,
                    4.0,
                ));
            }

            let square = Rect::from_center_size(point, egui::vec2(8.0, 8.0));
            painter.rect_filled(square, 1.0, color);
            painter.rect_stroke(
                square,
                1.0,
                egui::Stroke::new(1.0, Color32::from_rgb(30, 30, 30)),
                egui::StrokeKind::Outside,
            );

            let pushing = editor.tool() == Tool::PushPull && editor.pushpull_distance().is_some();
            if shows_label(&hint, pushing) {
                let mut text = label.text;
                if editor.is_locked() {
                    text = format!("Locked: {text}");
                }
                let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), color);
                let padding = egui::vec2(5.0, 2.0);
                let size = galley.size() + padding * 2.0;
                let mut min = point + egui::vec2(14.0, 14.0);
                min.x = min.x.min(rect.right() - size.x).max(rect.left());
                min.y = min.y.min(rect.bottom() - size.y).max(rect.top());
                let box_rect = Rect::from_min_size(min, size);
                painter.rect_filled(box_rect, 3.0, Color32::from_rgb(30, 30, 30));
                painter.rect_stroke(
                    box_rect,
                    3.0,
                    egui::Stroke::new(1.0, color),
                    egui::StrokeKind::Inside,
                );
                painter.galley(box_rect.min + padding, galley, color);
            }
        }
        if editor.eyedropper_armed()
            && let Some(pointer) = ui.ctx().input(|input| input.pointer.latest_pos())
            && rect.contains(pointer)
        {
            let cursor_rect = icons::eyedropper_cursor_rect(pointer);
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("eyedropper-cursor"),
            ));
            let color = ui.style().visuals.text_color();
            let brightness = u32::from(color.r()) + u32::from(color.g()) + u32::from(color.b());
            let contrast = if brightness > 384 {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            let shadow =
                Rect::from_min_size(cursor_rect.min + egui::vec2(1.0, 1.0), cursor_rect.size());
            icons::paint(&painter, shadow, Icon::Eyedropper, contrast);
            icons::paint(&painter, cursor_rect, Icon::Eyedropper, color);
        }
    }
}

/// Stroke colour and width for an overlay primitive.
fn overlay_style(style: overlay::Style, theme: look::Theme) -> (Color32, f32) {
    match style {
        overlay::Style::FaceHighlight => (ACCENT_COLOR, 2.0),
        overlay::Style::BoundsBox => (Color32::from_rgb(130, 140, 155), 1.0),
        overlay::Style::Handle => (Color32::from_rgb(190, 200, 215), 1.0),
        overlay::Style::HandleHover => (Color32::from_rgb(255, 220, 120), 1.5),
        overlay::Style::HandleGrabbed => (Color32::from_rgb(255, 255, 255), 2.0),
        overlay::Style::ProtractorRing => (Color32::from_rgb(120, 200, 210), 1.5),
        overlay::Style::ProtractorTick => (Color32::from_rgb(120, 200, 210), 1.0),
        overlay::Style::ProtractorArm => (Color32::from_rgb(220, 240, 245), 2.0),
        overlay::Style::Guide => (Color32::from_rgb(160, 160, 160), 1.0),
        overlay::Style::GuidePoint => (Color32::from_rgb(220, 220, 220), 1.0),
        overlay::Style::Selected | overlay::Style::SelectedFace => (ACCENT_COLOR, 3.0),
        overlay::Style::Problem => {
            let ([r, g, b, a], width) = overlay::problem_stroke();
            (Color32::from_rgba_unmultiplied(r, g, b, a), width)
        }
        overlay::Style::Axis { axis, .. } => {
            let [r, g, b] = look::axis_color(theme, axis);
            (Color32::from_rgb(r, g, b), 1.5)
        }
    }
}

/// The world radius that draws `PROTRACTOR_PX` pixels wide at `center` in `plane`.
fn protractor_radius(view: &EditorViewport, center: DVec3, plane: DrawPlane) -> f64 {
    let step = view.camera.distance.max(1e-6) * 0.01;
    let (Some(a), Some(b)) = (view.project(center), view.project(center + plane.u * step)) else {
        return 0.0;
    };
    let px = a.distance(b);
    if px > 1e-9 {
        PROTRACTOR_PX * step / px
    } else {
        0.0
    }
}

/// Paint overlay primitives, projecting world points into the viewport.
fn paint_primitives(
    painter: &egui::Painter,
    camera: &drydock_view::Camera,
    primitives: &[Primitive],
    project: &dyn Fn(DVec3) -> Option<Pos2>,
    theme: look::Theme,
) {
    for primitive in primitives {
        match primitive {
            Primitive::Line { a, b, style } => {
                let (color, width) = overlay_style(*style, theme);
                let Some((a, b)) = overlay::clip_in_front(camera, *a, *b) else {
                    continue;
                };
                if let (Some(a), Some(b)) = (project(a), project(b)) {
                    let stroke = egui::Stroke::new(width, color);
                    if matches!(
                        style,
                        overlay::Style::Axis {
                            positive: false,
                            ..
                        }
                    ) {
                        painter.extend(egui::Shape::dashed_line(&[a, b], stroke, 6.0, 4.0));
                    } else {
                        painter.line_segment([a, b], stroke);
                    }
                }
            }
            Primitive::Polygon { points, style } => {
                let (color, width) = overlay_style(*style, theme);
                let projected: Vec<Pos2> = points.iter().filter_map(|p| project(*p)).collect();
                if projected.len() < 2 {
                    continue;
                }
                if *style == overlay::Style::SelectedFace {
                    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 55);
                    painter.add(egui::Shape::convex_polygon(
                        projected.clone(),
                        fill,
                        egui::Stroke::NONE,
                    ));
                    continue;
                }
                if *style == overlay::Style::FaceHighlight {
                    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 45);
                    painter.add(egui::Shape::convex_polygon(
                        projected.clone(),
                        fill,
                        egui::Stroke::NONE,
                    ));
                }
                for (i, &a) in projected.iter().enumerate() {
                    let b = projected[(i + 1) % projected.len()];
                    painter.line_segment([a, b], egui::Stroke::new(width, color));
                }
            }
            Primitive::Marker { at, style } => {
                let (color, _) = overlay_style(*style, theme);
                let Some(at) = project(*at) else {
                    continue;
                };
                if *style == overlay::Style::GuidePoint {
                    let r = 3.0;
                    painter.line_segment(
                        [at + egui::vec2(-r, 0.0), at + egui::vec2(r, 0.0)],
                        egui::Stroke::new(1.0, color),
                    );
                    painter.line_segment(
                        [at + egui::vec2(0.0, -r), at + egui::vec2(0.0, r)],
                        egui::Stroke::new(1.0, color),
                    );
                } else {
                    let square = Rect::from_center_size(at, egui::vec2(7.0, 7.0));
                    painter.rect_filled(square, 0.0, color);
                    painter.rect_stroke(
                        square,
                        0.0,
                        egui::Stroke::new(1.0, Color32::from_rgb(25, 25, 25)),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
    }
}

/// The preview is dark; a non-ground draw plane tints it to show its normal.
fn preview_color(plane: Option<DrawPlane>) -> Color32 {
    let Some(plane) = plane else {
        return PREVIEW_COLOR;
    };
    let normal = plane.normal();
    if normal.z.abs() > 0.9 {
        PREVIEW_COLOR
    } else if normal.y.abs() > normal.x.abs() {
        Color32::from_rgb(30, 95, 75)
    } else {
        Color32::from_rgb(110, 45, 45)
    }
}
