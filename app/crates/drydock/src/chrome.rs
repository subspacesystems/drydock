// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Toolbar and menu bar of the window, kept apart from `App` so tests can drive them
//! with `egui_kittest`. Each function draws into the given `Ui` and returns the action the
//! user chose this frame, if any.
//!
//! Behaviour: `docs/specs/m3-app-ui.md`.

use crate::dialog::{
    DialogButton, DialogWindow, button_row, dialog_window, field_label, focus_when_window_active,
    modal_dialog_window,
};
use crate::document::Stats;
use crate::input::{Action, Tool};
pub use crate::menu_popup::{
    FOCUS_GRACE, MenuSwitch, RootClose, RootInput, STEP_FOCUS_WINDOW, close_menus_from_root,
    menu_popup_position, menu_popup_title, menu_switch_step, menu_title_rect, open_menu,
    open_submenu, request_menu, request_menu_step, request_submenu, root_close,
    root_close_repaint_after, shown_menu, submenu_button, submenu_popup_position,
    submenu_popup_title, submenu_row_rect,
};
pub(crate) use crate::menu_popup::{popup_max_height, popup_rows};
pub use crate::menubar::{
    ItemLayout, MenuOutcome, MenuState, menu_bar, menu_bar_with_toolbars, menu_check_item,
    menu_item, menu_item_layout, recent_labels,
};
use drydock_kernel::units::{LengthFormat, format_with};
use eframe::egui::{Label, Rect, UiBuilder, pos2, vec2};

/// The name prompt shown before Make Component / Make Group.
#[derive(Clone, Debug, PartialEq)]
pub struct NamePrompt {
    /// Making a group (else a component).
    pub group: bool,
    /// The text in the name field.
    pub name: String,
}

impl NamePrompt {
    /// A prompt with an empty name field.
    pub fn new(group: bool) -> NamePrompt {
        NamePrompt {
            group,
            name: String::new(),
        }
    }
}

/// How the name prompt was answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptOutcome {
    /// OK or Enter, with the name as typed (trimmed).
    Ok(String),
    /// Cancel, Escape or the window's close button.
    Cancel,
}

/// The clearance field: "Clearance", a one-line text box holding `text` (millimeters), "mm".
/// When the box loses focus or Enter is pressed: a `text` that `fit_check::parse_clearance_mm`
/// accepts is rewritten with `format_mm` and returned (meters); any other text is replaced
/// by `format_mm(current_m)` and `None` is returned. Otherwise `None`.
/// Behaviour: `docs/specs/m7-clearance-ui.md`.
pub fn clearance_field(
    ui: &mut eframe::egui::Ui,
    text: &mut String,
    current_m: f64,
) -> Option<f64> {
    use eframe::egui;

    let edited_id = ui.make_persistent_id("clearance_field_edited");
    let mut edited = ui
        .data(|data| data.get_temp::<bool>(edited_id))
        .unwrap_or(false);
    let mut committed = None;
    ui.horizontal(|ui| {
        ui.label("Clearance");
        let response = ui.add(egui::TextEdit::singleline(text).desired_width(48.0));
        ui.label("mm");
        edited |= response.changed();
        if edited && response.lost_focus() {
            edited = false;
            if let Some(meters) = crate::fit_check::parse_clearance_mm(text) {
                *text = crate::fit_check::format_mm(meters);
                committed = Some(meters);
            } else {
                *text = crate::fit_check::format_mm(current_m);
            }
        }
    });
    ui.data_mut(|data| data.insert_temp(edited_id, edited));
    committed
}

/// The name prompt window; `Some` on the frame it is answered.
/// Behaviour: `docs/specs/m4-app-components-ui.md`.
pub fn name_prompt(ctx: &eframe::egui::Context, prompt: &mut NamePrompt) -> Option<PromptOutcome> {
    use eframe::egui::{self, Vec2};

    let title = if prompt.group {
        "Make Group"
    } else {
        "Make Component"
    };
    let mut open = true;
    let mut outcome = None;
    let window = DialogWindow {
        title,
        size: Vec2::new(340.0, 130.0),
    };
    modal_dialog_window(
        ctx,
        egui::Id::new("name_prompt"),
        &window,
        &mut open,
        |ui| {
            let field_id = egui::Id::new("name_prompt_field");
            focus_when_window_active(ui, field_id);
            ui.label(field_label("Name"));
            ui.add(egui::TextEdit::singleline(&mut prompt.name).id(field_id));
            match button_row(
                ui,
                &[
                    DialogButton {
                        label: "OK",
                        default: true,
                        enabled: true,
                    },
                    DialogButton {
                        label: "Cancel",
                        default: false,
                        enabled: true,
                    },
                ],
            ) {
                Some(0) => {
                    outcome = Some(PromptOutcome::Ok(prompt.name.trim().to_owned()));
                }
                Some(1) => outcome = Some(PromptOutcome::Cancel),
                _ => {}
            }
        },
    );

    if outcome.is_none() && !open {
        outcome = Some(PromptOutcome::Cancel);
    }
    outcome
}

/// The toolbar's buttons, top to bottom: tool and button label.
pub const TOOL_BUTTONS: [(Tool, &str); 21] = [
    (Tool::Select, "Select"),
    (Tool::Line, "Line"),
    (Tool::Rectangle, "Rectangle"),
    (Tool::Circle, "Circle"),
    (Tool::Arc, "Arc"),
    (Tool::Arc3, "3-Point Arc"),
    (Tool::Board, "Board"),
    (Tool::Panel, "Panel"),
    (Tool::PushPull, "Extrude"),
    (Tool::Offset, "Offset"),
    (Tool::FollowMe, "Follow Me"),
    (Tool::Move, "Move"),
    (Tool::Rotate, "Rotate"),
    (Tool::Scale, "Scale"),
    (Tool::Tape, "Tape Measure"),
    (Tool::Erase, "Erase"),
    (Tool::Paint, "Paint Bucket"),
    (Tool::Orbit, "Orbit"),
    (Tool::Pan, "Pan"),
    (Tool::Zoom, "Zoom"),
    (Tool::Library, "Library"),
];

/// The tools by kind, in toolbar order: select, drawing, modifying, measuring and
/// painting, camera. The Tools menu puts a separator between groups.
pub const TOOL_GROUPS: [&[Tool]; 5] = [
    &[Tool::Select],
    &[
        Tool::Line,
        Tool::Rectangle,
        Tool::Circle,
        Tool::Arc,
        Tool::Arc3,
        Tool::Board,
        Tool::Panel,
    ],
    &[
        Tool::PushPull,
        Tool::Offset,
        Tool::FollowMe,
        Tool::Move,
        Tool::Rotate,
        Tool::Scale,
    ],
    &[Tool::Tape, Tool::Erase, Tool::Paint],
    &[Tool::Orbit, Tool::Pan, Tool::Zoom, Tool::Library],
];

/// Cut, Copy and Paste requested by this frame's events, in order. egui turns Ctrl+X/C/V
/// (Cmd on macOS) into `Event::Cut`/`Copy`/`Paste` and sends no key event for them.
/// Behaviour: `docs/specs/m4-fix-clipboard-keys.md`.
pub fn clipboard_actions(events: &[eframe::egui::Event]) -> Vec<Action> {
    use eframe::egui::{Event, Key};

    let mut actions = Vec::new();
    for event in events {
        let action = match event {
            Event::Copy => Some(Action::Copy),
            Event::Cut => Some(Action::Cut),
            Event::Paste(_) => Some(Action::Paste),
            Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if shortcut_modifiers(modifiers) => match key {
                Key::C => Some(Action::Copy),
                Key::X => Some(Action::Cut),
                Key::V => Some(Action::Paste),
                _ => None,
            },
            _ => None,
        };
        if let Some(action) = action {
            actions.push(action);
        }
    }
    actions
}

/// Ctrl (or the platform command key) alone: the clipboard shortcut modifier.
fn shortcut_modifiers(modifiers: &eframe::egui::Modifiers) -> bool {
    (modifiers.ctrl || modifiers.command) && !modifiers.shift && !modifiers.alt
}

/// The key that picks `tool` (`input::key`), as shown in the Tools menu.
pub fn tool_shortcut(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "Space",
        Tool::Line => "L",
        Tool::Rectangle => "R",
        Tool::Circle => "C",
        Tool::Arc => "A",
        Tool::Arc3 => "Shift+A",
        Tool::Board => "W",
        Tool::Panel => "Shift+W",
        Tool::PushPull => "P",
        Tool::Move => "M",
        Tool::Rotate => "Q",
        Tool::Scale => "S",
        Tool::Tape => "T",
        Tool::Erase => "E",
        Tool::Paint => "B",
        Tool::Offset => "I",
        Tool::FollowMe => "F",
        Tool::Orbit => "O",
        Tool::Pan => "H",
        Tool::Zoom => "Z",
        Tool::Library => "",
    }
}

/// The tool buttons; `current` is drawn selected. Clicking one returns
/// `Action::SelectTool`.
pub fn toolbar(ui: &mut eframe::egui::Ui, current: Tool) -> Option<Action> {
    let mut chosen = None;
    ui.vertical(|ui| {
        ui.set_width(92.0);
        for (tool, label) in TOOL_BUTTONS {
            if ui.selectable_label(current == tool, label).clicked() {
                chosen = Some(Action::SelectTool(tool));
            }
        }
    });
    chosen
}

/// The commit the binary was built from (short hash, or "unknown").
pub const GIT_HASH: &str = env!("DRYDOCK_GIT_HASH");

/// The release version of this build (`DRYDOCK_VERSION` when the build sets it).
pub const VERSION: &str = env!("DRYDOCK_VERSION");

/// One line for the About window: name, version and commit.
pub fn about_text() -> String {
    format!("Drydock {VERSION} ({GIT_HASH})")
}

/// The line under the version in the About window.
pub const PRODUCT_LINE: &str = "A Subspace Systems product.";

/// The About window's link to the project's GitHub Sponsors page, under the contributors.
pub const SPONSOR_LABEL: &str = "Support Drydock on GitHub Sponsors";
pub const SPONSOR_URL: &str = "https://github.com/sponsors/subspacesystems";

/// Width in points of the lockup image in the About window; the height follows the SVG's
/// aspect ratio (3410 x 748).
pub const LOCKUP_WIDTH: f32 = 341.0;

/// The brand lockup SVG for the dark theme (`dark`) or the light one.
pub fn lockup_svg(dark: bool) -> &'static [u8] {
    if dark {
        include_bytes!("../../../../design/brand/logo/drydock-lockup-h-dark.svg")
    } else {
        include_bytes!("../../../../design/brand/logo/drydock-lockup-h-light.svg")
    }
}

/// The image URI the lockup is registered under: distinct for the two themes, ending `.svg`.
pub fn lockup_uri(dark: bool) -> &'static str {
    if dark {
        "bytes://drydock-lockup-dark.svg"
    } else {
        "bytes://drydock-lockup-light.svg"
    }
}

/// Registers both lockups with `ctx` (and the SVG loader); safe to call repeatedly.
pub fn install_lockups(ctx: &eframe::egui::Context) {
    egui_extras::install_image_loaders(ctx);
    for dark in [false, true] {
        ctx.include_bytes(lockup_uri(dark), lockup_svg(dark));
    }
}

/// The names in the repository's `CONTRIBUTORS` file.
pub const CONTRIBUTORS: &str = include_str!("../../../../CONTRIBUTORS");

/// The About window's lines, top to bottom (`docs/specs/m4-ui-menus.md`).
pub fn about_lines() -> Vec<String> {
    let mut lines = vec![
        about_text(),
        PRODUCT_LINE.to_owned(),
        format!("License: {}", env!("CARGO_PKG_LICENSE")),
        "Copyright (c) 2026 Subspace Systems".to_owned(),
        "Contributors:".to_owned(),
    ];
    lines.extend(
        CONTRIBUTORS
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned),
    );
    lines
}

/// The About window while `open`; its Close button clears `open`.
pub fn about_window(ctx: &eframe::egui::Context, open: &mut bool) {
    if !*open {
        return;
    }
    if !ctx.fonts(|fonts| fonts.families().contains(&crate::look::medium())) {
        ctx.set_fonts(crate::look::font_definitions());
    }
    install_lockups(ctx);
    let mut close = false;
    let window = DialogWindow {
        title: "About Drydock",
        size: vec2(380.0, 470.0),
    };
    dialog_window(ctx, &window, open, |ui| {
        let dark = ui.visuals().dark_mode;
        ui.add(
            eframe::egui::Image::new(lockup_uri(dark))
                .fit_to_exact_size(vec2(LOCKUP_WIDTH, LOCKUP_WIDTH * 748.0 / 3410.0))
                .alt_text("Subspace Drydock"),
        );
        for line in about_lines() {
            ui.label(line);
        }
        ui.add_space(6.0);
        ui.hyperlink_to(SPONSOR_LABEL, SPONSOR_URL);
        if button_row(
            ui,
            &[DialogButton {
                label: "Close",
                default: false,
                enabled: true,
            }],
        ) == Some(0)
        {
            close = true;
        }
    });
    if close {
        *open = false;
    }
}

/// The Model Info window's lines, top to bottom (`docs/specs/m4-ui-status.md`); the size in
/// `format` (`docs/specs/m6-units-ui.md`).
pub fn model_info_lines(stats: &Stats, kernel: bool, format: LengthFormat) -> Vec<String> {
    let mut lines = vec![
        format!("Triangles: {}", stats.triangles),
        format!("Lines: {}", stats.lines),
        format!("Materials: {}", stats.materials),
        format!(
            "Size: {} x {} x {}",
            format_with(stats.size_m[0], format),
            format_with(stats.size_m[1], format),
            format_with(stats.size_m[2], format)
        ),
    ];
    if kernel {
        lines.push(format!("Faces: {}", stats.faces));
        lines.push(format!("Edges: {}", stats.edges));
    }
    lines
}

/// The Model Info line naming the graphics adapter (`docs/specs/m4-ui-gpu-info.md`).
pub fn adapter_line(name: &str, backend: &str, device_type: &str) -> String {
    let name = name.trim();
    let name = if name.is_empty() {
        "unknown adapter"
    } else {
        name
    };
    let backend = backend.trim();
    let device_type = device_type.trim();
    let details = match (backend.is_empty(), device_type.is_empty()) {
        (false, false) => format!(" ({backend}, {device_type})"),
        (false, true) => format!(" ({backend})"),
        (true, false) => format!(" ({device_type})"),
        (true, true) => String::new(),
    };
    format!("Graphics: {name}{details}")
}

/// The Model Info window while `open`, showing `lines`, with `extra` drawing more widgets under
/// the lines, above Close; its Close button clears `open`.
pub fn model_info_window_with(
    ctx: &eframe::egui::Context,
    open: &mut bool,
    lines: &[String],
    extra: impl FnOnce(&mut eframe::egui::Ui),
) {
    if !*open {
        return;
    }
    let mut close = false;
    let window = DialogWindow {
        title: "Model Info",
        size: vec2(360.0, 300.0),
    };
    dialog_window(ctx, &window, open, |ui| {
        for line in lines {
            ui.label(line);
        }
        extra(ui);
        if button_row(
            ui,
            &[DialogButton {
                label: "Close",
                default: false,
                enabled: true,
            }],
        ) == Some(0)
        {
            close = true;
        }
    });
    if close {
        *open = false;
    }
}

/// The corners of the Measurements box (the status bar's measurement and typed text):
/// 2 points on the left, 8 on the right (`docs/specs/m10-brand-numbers.md`).
pub fn measurements_corners() -> eframe::egui::CornerRadius {
    eframe::egui::CornerRadius {
        nw: 2,
        sw: 2,
        ne: 8,
        se: 8,
    }
}

/// The status bar's label for the editor's measurement `label`: "Distance (copy)" for a
/// "Distance" of the Move tool while it is copying, otherwise `label`.
pub fn measurement_label(label: &'static str, tool: Tool, move_copy: bool) -> &'static str {
    if label == "Distance" && tool == Tool::Move && move_copy {
        "Distance (copy)"
    } else {
        label
    }
}

/// The status bar's count of texture warnings: "1 texture warning", "2 texture warnings".
pub fn texture_warnings_label(count: usize) -> String {
    let noun = if count == 1 { "warning" } else { "warnings" };
    format!("{count} texture {noun}")
}

/// The measurement in the status bar: the label and value of `measurement` (if any), then
/// the typed text (if any), drawn into `ui` (`docs/specs/m4-ui-status.md`). The value and
/// the typed text are monospace; what is shown goes inside a frame with
/// [`measurements_corners`], nothing shown no frame (`docs/specs/m10-brand-numbers.md`).
pub fn status_measurement(
    ui: &mut eframe::egui::Ui,
    measurement: Option<(&str, &str)>,
    typed: &str,
) {
    if measurement.is_none() && typed.is_empty() {
        return;
    }
    let widget = ui.style().visuals.widgets.noninteractive;
    let frame = eframe::egui::Frame::new()
        .inner_margin(eframe::egui::Margin::symmetric(8, 3))
        .corner_radius(measurements_corners())
        .fill(widget.bg_fill)
        .stroke(widget.bg_stroke);
    frame.show(ui, |ui| {
        if let Some((label, value)) = measurement {
            ui.label(label);
            if !value.is_empty() {
                ui.monospace(value);
            }
        }
        if !typed.is_empty() {
            ui.monospace(typed);
        }
    });
}

/// A tool hint in the status bar's right-hand group (`docs/specs/m14-status-bar-overlap.md`):
/// a label that is cut off with an ellipsis at the width left over in `ui` and never wraps,
/// so it cannot be drawn over what lies to its left; the full text shows on hover. Returns
/// the label's response.
pub fn status_hint(ui: &mut eframe::egui::Ui, text: &str) -> eframe::egui::Response {
    let ctx = ui.ctx();
    if !ctx.fonts(|fonts| fonts.families().contains(&crate::look::medium())) {
        ctx.set_fonts(crate::look::font_definitions());
    }
    let available = ui.available_width();
    let font = eframe::egui::FontSelection::Default.resolve(ui.style());
    let natural = ui
        .fonts_mut(|fonts| {
            fonts.layout_no_wrap(text.to_owned(), font, eframe::egui::Color32::WHITE)
        })
        .size()
        .x;
    if natural > available {
        // The separator before the hint is part of the hint's own slot, so its width
        // (and the spacing around it) is room the hint may use before it reaches the
        // tool name. Falling back to `available` alone would cut a hint that has this
        // much room to spare, e.g. "Ctrl: copy".
        let spacing = ui.spacing().item_spacing.x;
        let inset = 0.1;
        let left = ui.max_rect().min.x - spacing + inset;
        let right = ui.cursor().max.x + 2.0 * spacing + 6.0 - inset;
        // When the whole hint is no wider than that slot plus the width of the ellipsis
        // it would otherwise gain, keep it whole rather than drop a character.
        let width = if natural <= right - left + 1.0 {
            natural
        } else {
            (right - left).max(0.0)
        };
        let rect = Rect::from_min_size(
            pos2(left, ui.cursor().min.y),
            vec2(width, ui.cursor().height()),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(rect)
                .layout(eframe::egui::Layout::left_to_right(
                    eframe::egui::Align::Center,
                )),
            |ui| ui.add(Label::new(text).truncate()),
        )
        .inner
        .on_hover_text(text)
    } else {
        ui.add(Label::new(text).truncate()).on_hover_text(text)
    }
}
