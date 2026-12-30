// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut List window: the parts table and the materials list in the model's units, the
//! "Selection only" box and "Save as CSV..." (`docs/specs/m14-cutlist-ui.md`).

use drydock_kernel::board::end_cut_text;
use drydock_kernel::cutlist::{CutRow, MaterialLine, Scope, cut_list, materials_list};
use drydock_kernel::model::{MaterialId, Model};
use std::collections::HashMap;
use std::sync::Arc;

use drydock_kernel::units::{LengthFormat, format_with};
use eframe::egui;

use crate::dialog::{self, DialogWindow};
use crate::units_ui::unit_abbrev;

/// What the window keeps between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutListDialog {
    /// The window is showing.
    pub open: bool,
    /// The "Selection only" box is ticked.
    pub selection_only: bool,
    /// The tables the window last showed.
    pub cache: CutListCache,
}

/// The last tables built and what they were built from (`docs/specs/m17-cutlist-cache.md`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutListCache {
    key: Option<((u64, u64), Scope, LengthFormat)>,
    table: Arc<CutListTable>,
    computed: u64,
}

impl CutListCache {
    /// What `cut_list_table(model, scope, format)` returns, built only when the model (its
    /// `cache_key`), `scope` or `format` differ from the last call.
    pub fn get(&mut self, model: &Model, scope: &Scope, format: LengthFormat) -> Arc<CutListTable> {
        let key = (model.cache_key(), scope.clone(), format);
        if !self.key.as_ref().is_some_and(|current| *current == key) {
            self.table = Arc::new(cut_list_table(model, scope, format));
            self.key = Some(key);
            self.computed += 1;
        }
        Arc::clone(&self.table)
    }

    /// How many times the tables have been built.
    pub fn computed(&self) -> u64 {
        self.computed
    }
}

/// One line of the materials list as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialsRow {
    /// Material, Stock, Thickness, Sheet size, Amount, Unit
    /// (`docs/specs/m14-material-no-stock-type.md`).
    pub cells: [String; 6],
    /// An oversize-parts warning row (drawn as a warning).
    pub warning: bool,
}

/// The window's two tables as text, ready to show or write.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CutListTable {
    /// Qty, Name, Stock, Length, Width, Thickness, Material, Ends; the three sizes carry the
    /// unit, such as `Length (in)`.
    pub parts_header: Vec<String>,
    /// One `Vec` of eight cells per cut list row.
    pub parts: Vec<Vec<String>>,
    /// One flag per row of `parts`: the row is bigger than its stock (`CutRow::oversize`).
    pub parts_oversize: Vec<bool>,
    /// `Bigger than its stock: <row names>` when any row is oversize, else `None`.
    pub parts_warning: Option<String>,
    /// Material, Stock, Thickness, Sheet size, Amount, Unit; Thickness and Sheet size carry the
    /// unit like the parts header.
    pub materials_header: Vec<String>,
    pub materials: Vec<MaterialsRow>,
}

/// What the user did in the window this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CutListEvent {
    None,
    /// "Save as CSV..." was pressed.
    SaveCsv,
    /// "Cut layout..." was pressed.
    CutLayout,
}

/// Strip the unit suffix from a decimal length, leaving the number through its last digit.
fn strip_unit(text: &str) -> &str {
    match text.rfind(|c: char| c.is_ascii_digit()) {
        Some(end) => &text[..=end],
        None => text,
    }
}

/// A size as a table cell: decimal text without its unit suffix, architectural text as is.
pub(crate) fn size_cell(meters: f64, format: LengthFormat) -> String {
    let text = format_with(meters, format);
    match format {
        LengthFormat::Decimal { .. } => strip_unit(&text).to_string(),
        LengthFormat::Architectural { .. } => text,
    }
}

/// The unit suffix the headers carry, empty for architectural lengths.
pub(crate) fn header_suffix(format: LengthFormat) -> String {
    match format {
        LengthFormat::Decimal { unit, .. } => format!(" ({})", unit_abbrev(unit)),
        LengthFormat::Architectural { .. } => String::new(),
    }
}

fn material_name(model: &Model, id: Option<MaterialId>) -> Option<&str> {
    id.and_then(|id| model.material(id))
        .map(|material| material.name.as_str())
}

/// The two tables for `scope`, with lengths in `format` (see the spec for the layout).
pub fn cut_list_table(model: &Model, scope: &Scope, format: LengthFormat) -> CutListTable {
    let rows = cut_list(model, scope);
    let suffix = header_suffix(format);

    let parts_header = vec![
        "Qty".to_string(),
        "Name".to_string(),
        "Stock".to_string(),
        format!("Length{suffix}"),
        format!("Width{suffix}"),
        format!("Thickness{suffix}"),
        "Material".to_string(),
        "Ends".to_string(),
    ];
    let parts = rows
        .iter()
        .map(|row| {
            vec![
                row.quantity.to_string(),
                row.name.clone(),
                row.stock
                    .and_then(|id| model.stock_item(id))
                    .map(|item| item.name.clone())
                    .unwrap_or_default(),
                size_cell(row.size.x, format),
                size_cell(row.size.y, format),
                size_cell(row.size.z, format),
                material_name(model, row.material).unwrap_or("").to_string(),
                end_cut_text(&row.ends),
            ]
        })
        .collect();
    let parts_oversize: Vec<bool> = rows.iter().map(|row| row.oversize).collect();
    let flagged: Vec<&str> = rows
        .iter()
        .zip(&parts_oversize)
        .filter(|(_, flag)| **flag)
        .map(|(row, _)| row.name.as_str())
        .collect();
    let parts_warning =
        (!flagged.is_empty()).then(|| format!("Bigger than its stock: {}", flagged.join(", ")));

    let materials_header = vec![
        "Material".to_string(),
        "Stock".to_string(),
        format!("Thickness{suffix}"),
        format!("Sheet size{suffix}"),
        "Amount".to_string(),
        "Unit".to_string(),
    ];

    let materials = materials_rows(model, &rows, format);

    CutListTable {
        parts_header,
        parts,
        parts_oversize,
        parts_warning,
        materials_header,
        materials,
    }
}

/// The materials list of `rows` as table rows (`docs/specs/m14-material-no-stock-type.md`).
fn materials_rows(model: &Model, rows: &[CutRow], format: LengthFormat) -> Vec<MaterialsRow> {
    let mut out = Vec::new();
    for line in materials_list(model, rows) {
        match line {
            MaterialLine::Boards {
                material,
                board_feet,
                ..
            } => {
                let name = material_name(model, material).unwrap_or("No material");
                out.push(MaterialsRow {
                    cells: [
                        name.to_string(),
                        String::new(),
                        String::new(),
                        String::new(),
                        format!("{board_feet:.2}"),
                        "board feet".to_string(),
                    ],
                    warning: false,
                });
            }
            MaterialLine::Sheets {
                stock,
                sheet_size,
                thickness,
                sheets,
                oversize_parts,
                ..
            } => {
                let item = model.stock_item(stock);
                let material = material_name(model, item.and_then(|item| item.material))
                    .unwrap_or("")
                    .to_string();
                let stock_name = item.map(|item| item.name.clone()).unwrap_or_default();
                let first = [
                    material,
                    stock_name,
                    size_cell(thickness, format),
                    format!(
                        "{} x {}",
                        size_cell(sheet_size.x, format),
                        size_cell(sheet_size.y, format)
                    ),
                ];
                out.push(MaterialsRow {
                    cells: [
                        first[0].clone(),
                        first[1].clone(),
                        first[2].clone(),
                        first[3].clone(),
                        sheets.to_string(),
                        "sheets".to_string(),
                    ],
                    warning: false,
                });
                if !oversize_parts.is_empty() {
                    out.push(MaterialsRow {
                        cells: [
                            first[0].clone(),
                            first[1].clone(),
                            first[2].clone(),
                            first[3].clone(),
                            String::new(),
                            format!("Too large for the sheet: {}", oversize_parts.join(", ")),
                        ],
                        warning: true,
                    });
                }
            }
        }
    }
    out
}

/// A field quoted per RFC 4180 when it holds a comma, quote or line break.
fn csv_field(field: &str) -> String {
    if field.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// One record with its trailing `\r\n`.
fn csv_record(fields: &[String]) -> String {
    let mut record = fields
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",");
    record.push_str("\r\n");
    record
}

/// The tables as CSV text (RFC 4180; see the spec).
pub fn to_csv(table: &CutListTable) -> String {
    let mut out = String::new();
    let mut header = table.parts_header.clone();
    header.push("Warning".to_string());
    out.push_str(&csv_record(&header));
    for (row, flag) in table.parts.iter().zip(table.parts_oversize.iter()) {
        let mut record = row.clone();
        record.push(if *flag {
            "Bigger than its stock".to_string()
        } else {
            String::new()
        });
        out.push_str(&csv_record(&record));
    }
    out.push_str("\r\n");
    out.push_str(&csv_record(&table.materials_header));
    for row in &table.materials {
        out.push_str(&csv_record(&row.cells));
    }
    out
}

fn material_cell(
    ui: &mut egui::Ui,
    text: &str,
    strong: bool,
    warning: bool,
    warning_color: egui::Color32,
    used: &mut HashMap<String, usize>,
) {
    let count = used.entry(text.to_string()).or_insert(0);
    let accessible = if *count == 0 {
        text.to_string()
    } else {
        format!("{text}{}", "\u{200b}".repeat(*count))
    };
    *count += 1;

    let rich = if strong {
        egui::RichText::new(text).strong()
    } else if warning {
        egui::RichText::new(text).color(warning_color)
    } else {
        egui::RichText::new(text)
    };
    let response = ui.label(rich);
    if accessible != text {
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, accessible.clone())
        });
    }
}

/// The window's contents: the "Selection only" box (disabled unless `can_select`), "Save as
/// CSV...", the parts table and the materials list.
pub fn cut_list_ui(
    ui: &mut egui::Ui,
    selection_only: &mut bool,
    can_select: bool,
    table: &CutListTable,
) -> CutListEvent {
    let mut event = CutListEvent::None;

    ui.horizontal(|ui| {
        ui.add_enabled(
            can_select,
            egui::Checkbox::new(selection_only, "Selection only"),
        );
        if ui.button("Save as CSV...").clicked() {
            event = CutListEvent::SaveCsv;
        }
        if ui.button("Cut layout...").clicked() {
            event = CutListEvent::CutLayout;
        }
    });

    let mut used: HashMap<String, usize> = HashMap::new();

    let window = ui.ctx().content_rect();
    let measuring =
        ui.max_rect().height() > window.height() || ui.max_rect().width() > window.width();
    let scroll = egui::ScrollArea::both().auto_shrink([true, measuring]);
    scroll.show(ui, |ui| {
        ui.heading("Parts");
        if table.parts.is_empty() {
            ui.label("No parts");
        } else {
            let warning_color = ui.visuals().warn_fg_color;
            egui::Grid::new("cut_list_parts")
                .striped(true)
                .show(ui, |ui| {
                    for cell in &table.parts_header {
                        material_cell(ui, cell, true, false, warning_color, &mut used);
                    }
                    ui.end_row();
                    for (index, row) in table.parts.iter().enumerate() {
                        let flag = table.parts_oversize.get(index).copied().unwrap_or(false);
                        for cell in row {
                            material_cell(ui, cell, false, flag, warning_color, &mut used);
                        }
                        ui.end_row();
                    }
                });
            if let Some(warning) = &table.parts_warning {
                ui.label(egui::RichText::new(warning).color(warning_color));
            }
        }

        if !table.materials.is_empty() {
            ui.heading("Materials");
            let warning_color = ui.visuals().warn_fg_color;
            egui::Grid::new("cut_list_materials")
                .striped(true)
                .show(ui, |ui| {
                    for cell in &table.materials_header {
                        material_cell(ui, cell, true, false, warning_color, &mut used);
                    }
                    ui.end_row();
                    for row in &table.materials {
                        for cell in &row.cells {
                            material_cell(ui, cell, false, row.warning, warning_color, &mut used);
                        }
                        ui.end_row();
                    }
                });
        }
    });

    event
}

/// [`cut_list_ui`] in a dialog window titled "Cut List" while `dialog.open`.
pub fn cut_list_window(
    ctx: &egui::Context,
    dialog: &mut CutListDialog,
    can_select: bool,
    table: &CutListTable,
) -> CutListEvent {
    let mut event = CutListEvent::None;
    let mut selection_only = dialog.selection_only;
    dialog::dialog_window_fit_width(
        ctx,
        &DialogWindow {
            title: "Cut List",
            size: egui::vec2(640.0, 480.0),
        },
        &mut dialog.open,
        |ui| {
            event = cut_list_ui(ui, &mut selection_only, can_select, table);
        },
    );
    dialog.selection_only = selection_only;
    event
}
