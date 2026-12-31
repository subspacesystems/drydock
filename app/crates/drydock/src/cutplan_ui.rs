// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut Layout window: the kernel's cut plan as diagrams of each board and sheet, what to
//! buy, waste and the parts with no place; the saw kerf and edge trim, kept in the app's
//! settings (`docs/specs/m20-cutplan-ui.md`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use drydock_kernel::cutlist::{Scope, cut_list};
use drydock_kernel::cutplan::{self, Reason, Settings};
use drydock_kernel::model::Model;
use drydock_kernel::stock_items::StockKind;
use drydock_kernel::units::{LengthFormat, format_with, parse_length};
use eframe::egui;
use glam::DVec2;

use crate::dialog::{self, DialogWindow};

/// The widest a diagram is drawn, in points.
pub const DIAGRAM_WIDTH: f32 = 560.0;
/// The tallest a diagram is drawn, in points.
pub const DIAGRAM_HEIGHT: f32 = 400.0;
/// The least height, in points, a board's diagram is drawn: room for one line of a part's name.
pub const MIN_BOARD_HEIGHT: f32 = 20.0;

/// The allowances before the user sets any: a 1/8 in kerf, no trim.
pub fn default_settings() -> Settings {
    Settings {
        kerf: 0.003175,
        trim: 0.0,
    }
}

/// The settings in the file's text: `kerf METERS` and `trim METERS` lines.
pub fn parse_settings(text: &str) -> Settings {
    let mut settings = default_settings();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["kerf", value] => {
                if let Ok(meters) = value.parse::<f64>()
                    && meters >= 0.0
                    && meters.is_finite()
                {
                    settings.kerf = meters;
                }
            }
            ["trim", value] => {
                if let Ok(meters) = value.parse::<f64>()
                    && meters >= 0.0
                    && meters.is_finite()
                {
                    settings.trim = meters;
                }
            }
            _ => {}
        }
    }
    settings
}

/// The file's text for `settings`.
pub fn settings_text(settings: Settings) -> String {
    format!("kerf {}\ntrim {}\n", settings.kerf, settings.trim)
}

/// The settings in `file`; the defaults when it can't be read.
pub fn load_settings(file: &Path) -> Settings {
    std::fs::read_to_string(file)
        .map(|text| parse_settings(&text))
        .unwrap_or_else(|_| default_settings())
}

/// Write `settings` to `file`, creating its folder.
pub fn save_settings(file: &Path, settings: Settings) -> std::io::Result<()> {
    let folder = file.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(folder)?;
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cut-layout".to_owned());
    let temp = folder.join(format!(".{name}.tmp"));
    std::fs::write(&temp, settings_text(settings))?;
    std::fs::rename(&temp, file)
}

/// The file the allowances are kept in: `cut-layout` in `recent::config_dir`.
pub fn settings_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::recent::config_dir(var).map(|dir| dir.join("cut-layout"))
}

/// The text of the "Saw kerf" and "Edge trim" boxes for a length.
pub fn field_text(meters: f64, format: LengthFormat) -> String {
    let format = match format {
        LengthFormat::Decimal { unit, decimals } => LengthFormat::Decimal {
            unit,
            decimals: decimals.max(3),
        },
        architectural => architectural,
    };
    format_with(meters, format)
}

/// What the window shows, as text and rectangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutView {
    /// One per stock item with parts on it, in the plan's order.
    pub groups: Vec<GroupView>,
    /// One line per cut list row with no place.
    pub unplaced: Vec<String>,
}

/// One stock item's part of the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupView {
    /// Whether the stock item is a board; its diagrams are at least [`MIN_BOARD_HEIGHT`] tall.
    pub board: bool,
    /// The stock item's name.
    pub name: String,
    /// The lines of what to buy.
    pub buy: Vec<String>,
    /// `Waste: N%`.
    pub waste: String,
    /// The boards or sheets, in the plan's order.
    pub pieces: Vec<PieceView>,
}

/// One board or sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceView {
    pub title: String,
    /// The whole piece in meters (`cutplan::Piece::size`).
    pub size: DVec2,
    pub parts: Vec<PartView>,
}

/// One part on a piece.
#[derive(Clone, Debug, PartialEq)]
pub struct PartView {
    pub label: String,
    /// `cutplan::Placed::at`, meters.
    pub at: DVec2,
    /// `cutplan::Placed::size`, meters.
    pub size: DVec2,
}

fn reason_text(reason: Reason) -> &'static str {
    match reason {
        Reason::NoStock => "no stock item",
        Reason::TooThick => "thicker than its stock",
        Reason::AgainstGrain => "only fits across the grain",
        Reason::NoRoomAfterTrim => "no room after the edge trim",
        Reason::TooBig => "bigger than its stock",
    }
}

/// The layout of the cut list of `scope` with lengths written in `format`.
pub fn layout_view(
    model: &Model,
    scope: &Scope,
    format: LengthFormat,
    settings: Settings,
) -> LayoutView {
    let len = |meters: f64| format_with(meters, format);
    let rows = cut_list(model, scope);
    let stock: Vec<_> = model.stock_items().collect();
    let plan = cutplan::cut_plan(&rows, &stock, settings);

    let mut groups = Vec::new();
    for stock_plan in &plan.stock {
        let Some(item) = model.stock_item(stock_plan.stock) else {
            continue;
        };
        let buy = match &item.kind {
            StockKind::Sheet { .. } => stock_plan
                .to_buy()
                .into_iter()
                .map(|(size, count)| format!("Buy {count} of {} x {}", len(size.x), len(size.y)))
                .collect(),
            StockKind::Board { lengths, .. } if lengths.is_empty() => {
                vec![format!("Buy {} of board in total", len(stock_plan.bought))]
            }
            StockKind::Board { .. } => stock_plan
                .to_buy()
                .into_iter()
                .map(|(size, count)| format!("Buy {count} of {}", len(size.x)))
                .collect(),
        };
        let waste = format!("Waste: {}%", (stock_plan.waste() * 100.0).round());
        let no_lengths =
            matches!(&item.kind, StockKind::Board { lengths, .. } if lengths.is_empty());
        let pieces = stock_plan
            .pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| {
                let title = match &item.kind {
                    StockKind::Sheet { .. } => format!(
                        "Sheet {}: {} x {}",
                        index + 1,
                        len(piece.size.x),
                        len(piece.size.y)
                    ),
                    StockKind::Board { .. } if no_lengths => {
                        format!("Total length: {}", len(piece.size.x))
                    }
                    StockKind::Board { .. } => {
                        format!("Board {}: {}", index + 1, len(piece.size.x))
                    }
                };
                let parts = piece
                    .parts
                    .iter()
                    .map(|placed| PartView {
                        label: format!(
                            "{}: {} x {}",
                            rows[placed.row].name,
                            len(placed.size.x),
                            len(placed.size.y)
                        ),
                        at: placed.at,
                        size: placed.size,
                    })
                    .collect();
                PieceView {
                    title,
                    size: piece.size,
                    parts,
                }
            })
            .collect();
        groups.push(GroupView {
            board: matches!(item.kind, StockKind::Board { .. }),
            name: item.name.clone(),
            buy,
            waste,
            pieces,
        });
    }

    let unplaced = plan
        .unplaced
        .iter()
        .map(|entry| {
            let row = &rows[entry.row];
            format!(
                "{} x {} ({} x {} x {}): {}",
                entry.quantity,
                row.name,
                len(row.size.x),
                len(row.size.y),
                len(row.size.z),
                reason_text(entry.reason)
            )
        })
        .collect();

    LayoutView { groups, unplaced }
}

/// The last view built and what it was built from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutLayoutCache {
    view: Arc<LayoutView>,
    computed: u64,
    key: Option<((u64, u64), Scope, LengthFormat, Settings)>,
    text_format: Option<LengthFormat>,
    kerf_text: String,
    trim_text: String,
    kerf_edited: bool,
    trim_edited: bool,
}

impl CutLayoutCache {
    /// What `layout_view` returns for these arguments, built only when the model (its
    /// `cache_key`), `scope`, `format` or `settings` differ from the last call.
    pub fn get(
        &mut self,
        model: &Model,
        scope: &Scope,
        format: LengthFormat,
        settings: Settings,
    ) -> Arc<LayoutView> {
        let key = (model.cache_key(), scope.clone(), format, settings);
        if !self.key.as_ref().is_some_and(|current| *current == key) {
            self.view = Arc::new(layout_view(model, scope, format, settings));
            self.key = Some(key);
            self.computed += 1;
        }
        Arc::clone(&self.view)
    }

    /// How many times the view has been built.
    pub fn computed(&self) -> u64 {
        self.computed
    }
}

/// What the Cut Layout window keeps between frames.
#[derive(Debug, Default)]
pub struct CutLayoutDialog {
    /// "Save as HTML..." was clicked; the app takes it and asks for the file.
    pub save_clicked: bool,
    /// The window is showing.
    pub open: bool,
    /// The allowances in use.
    pub settings: Settings,
    /// Where `settings` is kept.
    pub file: Option<PathBuf>,
    pub cache: CutLayoutCache,
}

impl CutLayoutDialog {
    /// A closed window with the allowances saved in `file`, else the defaults.
    pub fn new(file: Option<PathBuf>) -> CutLayoutDialog {
        let settings = file
            .as_deref()
            .map(load_settings)
            .unwrap_or_else(default_settings);
        CutLayoutDialog {
            settings,
            file,
            ..CutLayoutDialog::default()
        }
    }
}

/// One "Saw kerf" or "Edge trim" box; true when its value changed.
fn length_field(
    ui: &mut egui::Ui,
    label: &str,
    text: &mut String,
    edited: &mut bool,
    value: &mut f64,
    format: LengthFormat,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let text_label = ui.label(label);
        let response = ui
            .add(egui::TextEdit::singleline(text).desired_width(96.0))
            .labelled_by(text_label.id);
        *edited |= response.changed();
        if *edited && response.lost_focus() {
            *edited = false;
            match parse_length(text, format.input_unit()) {
                Ok(meters) if meters >= 0.0 && meters.is_finite() => {
                    *value = meters;
                    *text = field_text(meters, format);
                    changed = true;
                }
                _ => *text = field_text(*value, format),
            }
        }
    });
    changed
}

fn paint_fitted_text(painter: &egui::Painter, rect: egui::Rect, label: &str, color: egui::Color32) {
    let inner = rect.shrink(2.0);
    if inner.width() <= 0.0 || inner.height() <= 0.0 {
        return;
    }
    let name = label.split_once(':').map_or(label, |(name, _)| name);
    let font = egui::FontId::proportional(11.0);
    for text in [label, name] {
        let galley = painter.layout_no_wrap(text.to_string(), font.clone(), color);
        let size = galley.size();
        if size.x <= inner.width() && size.y <= inner.height() {
            let pos = inner.min + (inner.size() - size) * 0.5;
            painter.galley(pos, galley, color);
            return;
        }
    }
}

fn draw_diagram(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    piece: &PieceView,
    scale: f64,
    scale_y: f64,
    group_index: usize,
    piece_index: usize,
) {
    let fill = ui.visuals().selection.bg_fill;
    let outline = ui.visuals().text_color();
    let text_color = ui.visuals().text_color();
    let clip = ui.clip_rect().intersect(rect);

    for (part_index, part) in piece.parts.iter().enumerate() {
        let at = egui::vec2((part.at.x * scale) as f32, (part.at.y * scale_y) as f32);
        let size = egui::vec2((part.size.x * scale) as f32, (part.size.y * scale_y) as f32);
        let part_rect = egui::Rect::from_min_size(rect.min + at, size);
        let id = ui.make_persistent_id(("cut_layout_part", group_index, piece_index, part_index));
        let response = ui.interact(part_rect, id, egui::Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, part.label.clone())
        });
        response.on_hover_text(&part.label);

        let painter = ui.painter().with_clip_rect(clip.intersect(part_rect));
        painter.rect_filled(part_rect, 0.0, fill);
        painter.rect_stroke(
            part_rect,
            0.0,
            egui::Stroke::new(1.0, outline),
            egui::StrokeKind::Inside,
        );
        paint_fitted_text(&painter, part_rect, &part.label, text_color);
    }

    let painter = ui.painter().with_clip_rect(clip);
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, outline),
        egui::StrokeKind::Inside,
    );
}

fn layout_contents(ui: &mut egui::Ui, view: &LayoutView) {
    if view.groups.is_empty() && view.unplaced.is_empty() {
        ui.label("No parts");
        return;
    }
    for (group_index, group) in view.groups.iter().enumerate() {
        ui.push_id(("cut_layout_group", group_index), |ui| {
            ui.heading(&group.name);
            for line in &group.buy {
                ui.label(line);
            }
            ui.label(&group.waste);
            let longest = group
                .pieces
                .iter()
                .map(|piece| piece.size.x)
                .fold(0.0_f64, f64::max);
            let widest = group
                .pieces
                .iter()
                .map(|piece| piece.size.y)
                .fold(0.0_f64, f64::max);
            let scale = if longest > 0.0 && widest > 0.0 {
                (f64::from(DIAGRAM_WIDTH) / longest).min(f64::from(DIAGRAM_HEIGHT) / widest)
            } else {
                0.0
            };
            for (piece_index, piece) in group.pieces.iter().enumerate() {
                let scale_y = if group.board
                    && piece.size.y > 0.0
                    && piece.size.y * scale < f64::from(MIN_BOARD_HEIGHT)
                {
                    f64::from(MIN_BOARD_HEIGHT) / piece.size.y
                } else {
                    scale
                };
                ui.label(&piece.title);
                let size = egui::vec2(
                    (piece.size.x * scale) as f32,
                    (piece.size.y * scale_y) as f32,
                );
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                let diagram_label = format!("Diagram: {}, {}", group.name, piece.title);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Label, true, diagram_label.clone())
                });
                draw_diagram(ui, rect, piece, scale, scale_y, group_index, piece_index);
            }
        });
    }
    if !view.unplaced.is_empty() {
        ui.push_id("cut_layout_unplaced", |ui| {
            ui.heading("Not placed");
            for line in &view.unplaced {
                ui.label(line);
            }
        });
    }
}

/// The window titled "Cut Layout" while `dialog.open`: the two boxes and `view`. A box that
/// changes `dialog.settings` also saves them to `dialog.file`.
pub fn cut_layout_window(
    ctx: &egui::Context,
    dialog: &mut CutLayoutDialog,
    format: LengthFormat,
    view: &LayoutView,
) {
    egui_winit::mark_popup_parent(ctx, "Cut Layout", "Cut List");
    let CutLayoutDialog {
        save_clicked,
        open,
        settings,
        file,
        cache,
    } = dialog;
    dialog::dialog_window_fit_width(
        ctx,
        &DialogWindow {
            title: "Cut Layout",
            size: egui::vec2(640.0, 480.0),
        },
        open,
        |ui| {
            if cache.text_format != Some(format) {
                cache.text_format = Some(format);
                cache.kerf_text = field_text(settings.kerf, format);
                cache.trim_text = field_text(settings.trim, format);
                cache.kerf_edited = false;
                cache.trim_edited = false;
            }
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= length_field(
                    ui,
                    "Saw kerf",
                    &mut cache.kerf_text,
                    &mut cache.kerf_edited,
                    &mut settings.kerf,
                    format,
                );
                changed |= length_field(
                    ui,
                    "Edge trim",
                    &mut cache.trim_text,
                    &mut cache.trim_edited,
                    &mut settings.trim,
                    format,
                );
                let has_parts = !view.groups.is_empty() || !view.unplaced.is_empty();
                if ui
                    .add_enabled(has_parts, egui::Button::new("Save as HTML..."))
                    .clicked()
                {
                    *save_clicked = true;
                }
            });
            if changed && let Some(file) = file.as_deref() {
                let _ = save_settings(file, *settings);
            }

            let window = ui.ctx().content_rect();
            let measuring =
                ui.max_rect().height() > window.height() || ui.max_rect().width() > window.width();
            let scroll = egui::ScrollArea::both().auto_shrink([true, measuring]);
            scroll.show(ui, |ui| {
                layout_contents(ui, view);
            });
        },
    );
}
