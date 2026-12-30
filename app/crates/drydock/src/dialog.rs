// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Shared dialog pieces after the Windows guidelines (`docs/specs/m6-dialogs.md`): text box
//! labels that end with a colon, and a row of buttons at the bottom right with a default
//! button that Enter presses.

use eframe::egui::{self, Color32, Vec2};

use crate::look;

/// Focus the text field `id` once its window has the keyboard, so an X11 input context is
/// not created for a window that does not have focus yet (which would stop the window from
/// ever getting its focus event). Call it before adding the field, so a key that arrives in
/// the frame the window gains focus is not dropped. Before the window reports focus (`None`,
/// as in UI tests and inline dialogs) this behaves like
/// [`egui::Memory::request_focus`].
pub fn focus_when_window_active(ui: &mut egui::Ui, id: egui::Id) {
    if ui.memory(|memory| memory.has_focus(id)) {
        return;
    }
    if !ui.memory(|memory| memory.allows_interaction(ui.layer_id())) {
        return;
    }
    let window_active = ui.ctx().input(|i| i.viewport().focused != Some(false));
    if window_active {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
}

/// Smallest size of a dialog button, in points.
pub const BUTTON_MIN_SIZE: Vec2 = Vec2::new(88.0, 28.0);

/// Space above a button row, in points.
pub const ROW_GAP: f32 = 12.0;

/// One button of a [`button_row`].
#[derive(Clone, Copy, Debug)]
pub struct DialogButton<'a> {
    pub label: &'a str,
    /// Highlighted, and pressed by Enter. At most one button of a row.
    pub default: bool,
    pub enabled: bool,
}

/// `label` with trailing whitespace removed and a ":" at the end (unchanged if it already
/// ends with one).
pub fn field_label(label: &str) -> String {
    let label = label.trim_end();
    if label.ends_with(':') {
        label.to_owned()
    } else {
        format!("{label}:")
    }
}

/// The fill of the default button under `visuals`: the selection colour, which differs from
/// an ordinary button's resting fill.
pub fn default_fill(visuals: &egui::Visuals) -> Color32 {
    visuals.selection.bg_fill
}

/// [`default_fill`] composited over the resting button fill, so the translucent selection
/// tint is painted as an opaque colour that keeps the label readable.
fn default_fill_over(visuals: &egui::Visuals) -> Color32 {
    let [r, g, b, a] = default_fill(visuals).to_srgba_unmultiplied();
    let base = visuals.widgets.inactive.weak_bg_fill;
    let alpha = f32::from(a) / 255.0;
    let mix = |top: u8, under: u8| {
        (f32::from(top) * alpha + f32::from(under) * (1.0 - alpha)).round() as u8
    };
    Color32::from_rgb(mix(r, base.r()), mix(g, base.g()), mix(b, base.b()))
}

/// Draw `buttons` on one line at the right edge of `ui`, left to right in the order given,
/// [`ROW_GAP`] below whatever is above. Each is at least [`BUTTON_MIN_SIZE`] with a visible
/// border; the default one is filled with [`default_fill`]. Returns the index of the button
/// clicked this frame, or of the default one when Enter is pressed and it is enabled.
/// Escape is the caller's.
pub fn button_row(ui: &mut egui::Ui, buttons: &[DialogButton<'_>]) -> Option<usize> {
    ui.add_space(ROW_GAP);
    let count = buttons.len() as f32;
    let spacing = ui.spacing().item_spacing.x;
    let available = ui.available_width();
    let needed = count * BUTTON_MIN_SIZE.x + (count - 1.0).max(0.0) * spacing;
    let width = if needed <= available || count == 0.0 {
        BUTTON_MIN_SIZE.x
    } else {
        ((available - (count - 1.0) * spacing) / count - 0.5).max(1.0)
    };
    let min_size = egui::vec2(width, BUTTON_MIN_SIZE.y);
    let mut clicked = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        for (index, button) in buttons.iter().enumerate().rev() {
            let primary = button.default && button.label != "Cancel" && button.label != "Close";
            if primary {
                ui.add_enabled_ui(button.enabled, |ui| {
                    if look::primary_button_sized(ui, button.label, min_size).clicked() {
                        clicked = Some(index);
                    }
                });
            } else {
                let fill = button.default.then(|| default_fill_over(ui.visuals()));
                let response = ui.add_enabled_ui(button.enabled, |ui| {
                    if let Some(fill) = fill {
                        let widgets = &mut ui.visuals_mut().widgets;
                        for widget in [
                            &mut widgets.inactive,
                            &mut widgets.hovered,
                            &mut widgets.active,
                        ] {
                            widget.weak_bg_fill = fill;
                        }
                    }
                    look::sized_button(ui, button.label, min_size)
                });
                if response.inner.clicked() {
                    clicked = Some(index);
                }
            }
        }
    });
    if clicked.is_some() {
        return clicked;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        buttons
            .iter()
            .position(|button| button.default && button.enabled)
    } else {
        None
    }
}

/// A modal confirmation (`docs/specs/m6-confirm.md`): `title`, `message`, then a
/// [`button_row`] of `action` and "Cancel", Cancel the default. `Some(true)` on the frame
/// `action` is clicked, `Some(false)` on Cancel, Enter or Escape, `None` while it waits.
pub fn confirm_dialog(
    ctx: &egui::Context,
    id: egui::Id,
    title: &str,
    message: &str,
    action: &str,
) -> Option<bool> {
    let mut answer = None;
    let mut open = true;
    let window = DialogWindow {
        title,
        size: Vec2::new(380.0, 130.0),
    };
    modal_prompt_window(ctx, id, &window, &mut open, |ui| {
        ui.label(message);
        match button_row(
            ui,
            &[
                DialogButton {
                    label: action,
                    default: false,
                    enabled: true,
                },
                DialogButton {
                    label: "Cancel",
                    default: true,
                    enabled: true,
                },
            ],
        ) {
            Some(0) => answer = Some(true),
            Some(1) => answer = Some(false),
            _ => {}
        }
    });
    if answer.is_none() && !open {
        answer = Some(false);
    }
    answer
}

/// A modal name prompt (`docs/specs/m6-confirm.md`): `title`, a "Name:" text box editing
/// `name`, then a [`button_row`] of "OK" (the default, enabled while `name` isn't blank)
/// and "Cancel". `Some(true)` on OK or Enter with a name, `Some(false)` on Cancel or
/// Escape, `None` while it waits.
pub fn name_dialog(
    ctx: &egui::Context,
    id: egui::Id,
    title: &str,
    name: &mut String,
) -> Option<bool> {
    let mut answer = None;
    let mut open = true;
    let window = DialogWindow {
        title,
        size: Vec2::new(360.0, 120.0),
    };
    modal_prompt_window(ctx, id, &window, &mut open, |ui| {
        ui.horizontal(|ui| {
            let field_id = id.with("name");
            focus_when_window_active(ui, field_id);
            let label = ui.label(field_label("Name"));
            ui.add(egui::TextEdit::singleline(name).id(field_id))
                .labelled_by(label.id);
        });
        let enabled = !name.trim().is_empty();
        match button_row(
            ui,
            &[
                DialogButton {
                    label: "OK",
                    default: true,
                    enabled,
                },
                DialogButton {
                    label: "Cancel",
                    default: false,
                    enabled: true,
                },
            ],
        ) {
            Some(0) if enabled => answer = Some(true),
            Some(1) => answer = Some(false),
            _ => {}
        }
    });
    if answer.is_none() && !open {
        answer = Some(false);
    }
    answer
}

/// The dialog's title: strong, and a little larger than the body text.
fn dialog_title(ui: &mut egui::Ui, title: &str) {
    let size = ui.text_style_height(&egui::TextStyle::Body) + 3.0;
    ui.label(egui::RichText::new(title).strong().size(size));
}

/// How a dialog shows up in its own window (`docs/specs/m11-dialog-window.md`).
#[derive(Clone, Copy, Debug)]
pub struct DialogWindow<'a> {
    /// The window's title; also its identity: two dialogs need two titles.
    pub title: &'a str,
    /// The initial inner size in points.
    pub size: Vec2,
}

/// Space kept free of a dialog window's height on the monitor (title bar, panels), in points.
pub const SCREEN_MARGIN: f32 = 80.0;

/// The finite height a real-window dialog's content is measured with, in points, so that inner
/// scroll areas report their natural height instead of the window's current height.
const FIT_CONTENT_HEIGHT: f32 = 10_000.0;

/// The finite width a width-fitting real-window dialog's content is measured with, in points,
/// so that grids report their natural width instead of the window's current width.
const FIT_CONTENT_WIDTH: f32 = 10_000.0;

/// A dialog window's height and whether its content scrolls (`docs/specs/m11-dialog-fit-content.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DialogFit {
    pub height: f32,
    pub scroll: bool,
}

/// The window height for content that needs `content_height` points (panel margins
/// included): the content's height, never below 0; but when `monitor_height` is known (and
/// above [`SCREEN_MARGIN`]) at most `monitor_height - SCREEN_MARGIN`, in which case `scroll`
/// is true. Unknown or unusable monitor heights do not clamp.
pub fn fit_height(content_height: f32, monitor_height: Option<f32>) -> DialogFit {
    let height = content_height.max(0.0);
    if let Some(monitor_height) = monitor_height
        && monitor_height > SCREEN_MARGIN
        && height > monitor_height - SCREEN_MARGIN
    {
        return DialogFit {
            height: monitor_height - SCREEN_MARGIN,
            scroll: true,
        };
    }
    DialogFit {
        height,
        scroll: false,
    }
}

/// The window width for content that needs `content_width` points (panel margins included)
/// in a dialog whose default width is `window_width`: the larger of the two, at most
/// `monitor_width - SCREEN_MARGIN` when `monitor_width` is known and above [`SCREEN_MARGIN`].
/// Unknown or unusable monitor widths do not cap.
pub fn fit_width(content_width: f32, window_width: f32, monitor_width: Option<f32>) -> f32 {
    let width = content_width.max(0.0).max(window_width);
    if let Some(monitor_width) = monitor_width
        && monitor_width > SCREEN_MARGIN
    {
        return width.min(monitor_width - SCREEN_MARGIN);
    }
    width
}

/// Whether a window whose inner height is `current` should be sent `target`: only when they
/// differ by more than 1 point, so a settled window is not resized every frame.
pub fn needs_resize(current: f32, target: f32) -> bool {
    (current - target).abs() > 1.0
}

/// Where a dialog of `size` goes so it is centered over `root_outer` (the main window's outer
/// rectangle in screen points); each coordinate is at least 0.
pub fn centered_position(root_outer: egui::Rect, size: Vec2) -> egui::Pos2 {
    let offset = (root_outer.size() - size) * 0.5;
    egui::pos2(
        (root_outer.min.x + offset.x).max(0.0),
        (root_outer.min.y + offset.y).max(0.0),
    )
}

/// How far, in points, a dialog window may be from where it was last placed and still count
/// as not moved by the user (window decorations shift it a little).
pub const MOVE_SLACK: f32 = 48.0;

/// The height one pass of a real-window dialog asks for. `content_height` is what the pass
/// measured (panel margins included), `None` when the pass did not draw the content; such a
/// pass asks for nothing. A dialog that is already `scrolling` gets the full allowed height,
/// `monitor_height - SCREEN_MARGIN`, whatever it measured.
/// `docs/specs/m20-dialog-fit-tall.md`.
pub fn pass_fit(
    content_height: Option<f32>,
    scrolling: bool,
    monitor_height: Option<f32>,
) -> Option<DialogFit> {
    let content_height = content_height?;
    if scrolling {
        return Some(match monitor_height {
            Some(monitor_height) if monitor_height > SCREEN_MARGIN => DialogFit {
                height: monitor_height - SCREEN_MARGIN,
                scroll: true,
            },
            _ => DialogFit {
                height: content_height.max(0.0),
                scroll: true,
            },
        });
    }
    Some(fit_height(content_height, monitor_height))
}

/// Where a dialog last placed at `placed` and now reported at `at` goes when it takes `size`:
/// centred over `root_outer` again, or `None` to leave it where it is (the user moved it, or
/// `root_outer` is unknown). `docs/specs/m20-dialog-fit-tall.md`.
pub fn refit_position(
    root_outer: Option<egui::Rect>,
    placed: egui::Pos2,
    at: Option<egui::Pos2>,
    size: Vec2,
) -> Option<egui::Pos2> {
    let root_outer = root_outer?;
    if let Some(at) = at
        && (at - placed).length() > MOVE_SLACK
    {
        return None;
    }
    Some(centered_position(root_outer, size))
}

/// Where the dialog window `viewport_id` of `size` was first placed: the stored position if
/// there is one; else, when `root_outer` (the main window's outer rectangle) is known, its
/// [`centered_position`], which is stored in `ctx` temp data under `viewport_id` and returned;
/// else `None`. Later calls return the same position whatever `root_outer` is then, so the
/// viewport builder does not change when the main window moves.
pub fn opening_position(
    ctx: &egui::Context,
    viewport_id: egui::ViewportId,
    root_outer: Option<egui::Rect>,
    size: Vec2,
) -> Option<egui::Pos2> {
    let key = viewport_id.0.with("dialog-opening-position");
    if let Some(position) = ctx.data(|data| data.get_temp::<egui::Pos2>(key)) {
        return Some(position);
    }
    let root_outer = root_outer?;
    let position = centered_position(root_outer, size);
    ctx.data_mut(|data| data.insert_temp(key, position));
    Some(position)
}

/// Forgets the position stored by [`opening_position`] for `viewport_id`, so the next opening
/// is centred again. Does nothing when none is stored.
pub fn forget_opening_position(ctx: &egui::Context, viewport_id: egui::ViewportId) {
    let key = viewport_id.0.with("dialog-opening-position");
    ctx.data_mut(|data| data.remove_temp::<egui::Pos2>(key));
}

/// The viewport id of the dialog titled `title`; the same title always gives the same id.
pub fn dialog_viewport_id(title: &str) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("drydock-dialog-window", title))
}

/// Shows `content` as a dialog while `*open`. With `ctx.embed_viewports()` false it is its own
/// OS window (`show_viewport_immediate`); true, an `egui::Window` with the same title. The
/// title bar's close, and Escape, clear `open`. Nothing is drawn when `!*open`.
pub fn dialog_window(
    ctx: &egui::Context,
    window: &DialogWindow<'_>,
    open: &mut bool,
    content: impl FnOnce(&mut egui::Ui),
) {
    dialog_window_impl(
        ctx,
        egui::Id::NULL,
        window,
        open,
        false,
        false,
        false,
        content,
    );
}

/// Like [`dialog_window`], but a real-window dialog widens to fit its content
/// (`docs/specs/m14-cutlist-width.md`), capped at the monitor less [`SCREEN_MARGIN`]. Embedded
/// (`ctx.embed_viewports()`), it behaves like [`dialog_window`].
pub fn dialog_window_fit_width(
    ctx: &egui::Context,
    window: &DialogWindow<'_>,
    open: &mut bool,
    content: impl FnOnce(&mut egui::Ui),
) {
    dialog_window_impl(
        ctx,
        egui::Id::NULL,
        window,
        open,
        false,
        false,
        true,
        content,
    );
}

/// Like [`dialog_window`], but modal (`docs/specs/m11-modal-window.md`): while `*open`, the
/// window that called it ignores clicks and keys until the dialog is answered. Real window:
/// the viewport title is marked with `egui_winit::mark_modal_title` before the viewport is
/// first shown, and an invisible layer over the calling viewport blocks its input. Embedded
/// (`ctx.embed_viewports()`): an `egui::Modal` with id `id` showing the title, then `content`.
/// Escape and the title bar's close clear `open`; so does the caller's own flag in `content`.
pub fn modal_dialog_window(
    ctx: &egui::Context,
    id: egui::Id,
    window: &DialogWindow<'_>,
    open: &mut bool,
    content: impl FnOnce(&mut egui::Ui),
) {
    dialog_window_impl(ctx, id, window, open, true, false, false, content);
}

/// A modal for the shared prompts: embedded, a click outside answers it too.
pub(crate) fn modal_prompt_window(
    ctx: &egui::Context,
    id: egui::Id,
    window: &DialogWindow<'_>,
    open: &mut bool,
    content: impl FnOnce(&mut egui::Ui),
) {
    dialog_window_impl(ctx, id, window, open, true, true, false, content);
}

/// The shared body of [`dialog_window`], [`dialog_window_fit_width`] and
/// [`modal_dialog_window`].
#[allow(clippy::too_many_arguments)]
fn dialog_window_impl(
    ctx: &egui::Context,
    id: egui::Id,
    window: &DialogWindow<'_>,
    open: &mut bool,
    modal: bool,
    close_on_outside: bool,
    width_fit: bool,
    content: impl FnOnce(&mut egui::Ui),
) {
    let viewport_id = dialog_viewport_id(window.title);
    let scroll_id = viewport_id.0.with("dialog-fit-scroll");
    if !*open {
        forget_opening_position(ctx, viewport_id);
        ctx.data_mut(|data| data.remove_temp::<bool>(scroll_id));
        return;
    }
    let mut content = Some(content);
    let mut close = false;

    if ctx.embed_viewports() {
        if modal {
            let response = egui::Modal::new(id).show(ctx, |ui| {
                ui.set_width(window.size.x);
                dialog_title(ui, window.title);
                if let Some(content) = content.take() {
                    content(ui);
                }
            });
            let should_close = if close_on_outside {
                response.should_close()
            } else {
                response.is_top_modal
                    && !response.any_popup_open
                    && ctx.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    })
            };
            if should_close {
                close = true;
            }
        } else {
            egui::Window::new(window.title)
                .collapsible(false)
                .resizable(false)
                .default_size(window.size)
                .open(open)
                .show(ctx, |ui| {
                    if let Some(content) = content.take() {
                        content(ui);
                    }
                });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        }
    } else {
        if !ctx.fonts(|fonts| fonts.families().contains(&crate::look::medium())) {
            ctx.set_fonts(crate::look::font_definitions());
        }
        let shown_id = viewport_id.0.with("dialog-shown");
        if !ctx.data_mut(|data| *data.get_temp_mut_or(shown_id, false)) {
            ctx.data_mut(|data| data.insert_temp(shown_id, true));
            ctx.request_repaint();
            return;
        }
        if modal {
            egui_winit::mark_modal_title(ctx, window.title);
            let rect = ctx.content_rect();
            let area = egui::Area::new(id.with("modal-blocker"))
                .order(egui::Order::Foreground)
                .fixed_pos(rect.min)
                .interactable(true);
            ctx.memory_mut(|memory| memory.set_modal_layer(area.layer()));
            area.show(ctx, |ui| {
                ui.allocate_rect(rect, egui::Sense::click_and_drag());
            });
        }

        // A new opening starts fresh: the dialog closed in between, however it closed, even
        // when the caller stopped calling it while it was closed. A call that does not follow
        // the last one (or the same frame) is a new opening.
        let last_frame_id = viewport_id.0.with("dialog-last-frame");
        let frame_nr = ctx.cumulative_frame_nr();
        let last_frame = ctx.data_mut(|data| *data.get_temp_mut_or(last_frame_id, 0u64));
        if last_frame != frame_nr && last_frame + 1 != frame_nr {
            ctx.data_mut(|data| data.remove_temp::<bool>(scroll_id));
            forget_opening_position(ctx, viewport_id);
        }
        ctx.data_mut(|data| data.insert_temp(last_frame_id, frame_nr));

        let root_outer = ctx.input(|i| i.viewport().outer_rect);
        let mut builder = crate::window_icon::with_app_identity(
            egui::ViewportBuilder::default()
                .with_title(window.title)
                .with_inner_size(window.size)
                .with_resizable(false)
                .with_minimize_button(false)
                .with_maximize_button(false),
        );
        if let Some(position) = opening_position(ctx, viewport_id, root_outer, window.size) {
            builder = builder.with_position(position);
        }
        let mut scroll = ctx.data_mut(|data| *data.get_temp_mut_or(scroll_id, false));
        let mut drew_content = false;
        ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
            crate::native_menu::viewport_pass(ui.ctx());
            let monitor = ui.input(|input| input.viewport().monitor_size);
            let monitor_height = monitor.map(|size| size.y);
            let monitor_width = monitor.map(|size| size.x);
            let frame = egui::Frame::central_panel(ui.style());
            let margin = frame.total_margin();
            let margin_height = margin.sum().y;
            let margin_width = margin.sum().x;
            let panel = egui::CentralPanel::default().frame(frame).show(ui, |ui| {
                if scroll {
                    egui::ScrollArea::vertical()
                        .auto_shrink([width_fit, true])
                        .show(ui, |ui| {
                            if let Some(content) = content.take() {
                                content(ui);
                                drew_content = true;
                            }
                        })
                        .content_size
                } else {
                    let width = if width_fit {
                        FIT_CONTENT_WIDTH
                    } else {
                        ui.available_width()
                    };
                    let max_rect = egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(width, FIT_CONTENT_HEIGHT),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(max_rect), |ui| {
                        if let Some(content) = content.take() {
                            content(ui);
                            drew_content = true;
                        }
                    })
                    .response
                    .rect
                    .size()
                }
            });
            // egui can run a second pass in the same frame, which draws nothing; such a
            // pass sends no resize and asks for a repaint, so the content is drawn next.
            let fit = pass_fit(
                drew_content.then_some(panel.inner.y + margin_height),
                scroll,
                monitor_height,
            );
            if let Some(fit) = fit {
                if fit.scroll && !scroll {
                    scroll = true;
                    ctx.data_mut(|data| data.insert_temp(scroll_id, true));
                    ctx.request_repaint();
                }
                let target_width = if width_fit {
                    fit_width(panel.inner.x + margin_width, window.size.x, monitor_width)
                } else {
                    window.size.x
                };
                let current = ui
                    .input(|input| input.viewport().inner_rect)
                    .map_or(window.size, |rect| rect.size());
                if needs_resize(current.y, fit.height) || needs_resize(current.x, target_width) {
                    let new_size = egui::vec2(target_width, fit.height);
                    // A dialog that grows taller than the height it first centred for is
                    // centred again over the main window for the new size, unless the user
                    // moved it; the viewport builder carries it from the next frame.
                    if fit.height > window.size.y {
                        let at = ui
                            .input(|input| input.viewport().outer_rect)
                            .map(|rect| rect.min);
                        let opening_id = viewport_id.0.with("dialog-opening-position");
                        let placed = ctx
                            .data(|data| data.get_temp::<egui::Pos2>(opening_id))
                            .or(at)
                            .unwrap_or(egui::Pos2::NAN);
                        if let Some(position) = refit_position(
                            ctx.input(|i| i.viewport().outer_rect),
                            placed,
                            at,
                            new_size,
                        ) {
                            ctx.data_mut(|data| data.insert_temp(opening_id, position));
                        }
                    }
                    ctx.send_viewport_cmd_to(
                        viewport_id,
                        egui::ViewportCommand::InnerSize(new_size),
                    );
                    ctx.request_repaint();
                }
            } else {
                ctx.request_repaint();
            }
            if ui.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        });

        if modal {
            ctx.memory_mut(|memory| memory.stop_text_input());
        }
    }

    if close {
        forget_opening_position(ctx, viewport_id);
        ctx.data_mut(|data| data.remove_temp::<bool>(scroll_id));
        *open = false;
    }
}
