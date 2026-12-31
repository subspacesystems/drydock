// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Stock window: the model's stock items in a table, with add, edit and remove
//! (`docs/specs/m14-stock-ui.md`). Kept apart from `App` so tests can drive it with
//! `egui_kittest`; the window returns what the user asked for and the app applies it
//! through the editor.

use drydock_kernel::meta::Source;
use drydock_kernel::model::{MaterialId, Model};
use drydock_kernel::stock_items::{
    Grain, MAX_STOCK_LENGTHS, StockId, StockItem, StockKind, profile_is_good, stock_item_is_good,
};
use drydock_kernel::units::{Unit, meters_per};
use eframe::egui;
use glam::DVec2;

use crate::cutlist_ui::{header_suffix, size_cell};
use crate::dialog::{self, DialogButton, DialogWindow, button_row, field_label};
use crate::units_ui::{length_drag, unit_abbrev};

/// What the window keeps between frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StockDialog {
    /// The window is showing.
    pub open: bool,
    /// The row selected in the table.
    pub selected: Option<StockId>,
    /// The Add / Edit form, while it is open.
    pub form: Option<StockForm>,
}

/// The data of the Add / Edit form. Sizes are in meters; the form shows them in the model's
/// input unit.
#[derive(Clone, Debug, PartialEq)]
pub struct StockForm {
    /// The item being edited; `None` when adding.
    pub editing: Option<StockId>,
    pub name: String,
    pub nominal: String,
    /// A sheet item (false: a board item). Fixed once the form is open.
    pub sheet: bool,
    pub thickness: f64,
    /// A board's width.
    pub width: f64,
    /// A sheet's length (its width is `width`).
    pub length: f64,
    /// A board's standard lengths, in the order given; empty means any length.
    pub lengths: Vec<f64>,
    pub grain: Grain,
    pub material: Option<MaterialId>,
    /// Kept from the item being edited, so an edit doesn't drop where it came from.
    pub source: Option<Source>,
    /// The edited item's cross-section, kept as it is (the form has no profile editor). While
    /// there is one, the thickness and width are read-only.
    pub profile: Option<Vec<DVec2>>,
}

/// The default board size of a metric model: 19 x 89 mm.
const METRIC_BOARD_SIZE: (f64, f64) = (0.019, 0.089);
/// The default stock thickness for an inch model: 3/4 in.
const IMPERIAL_STOCK_THICKNESS: f64 = 0.01905;
/// The default board width for an inch model: 3-1/2 in.
const IMPERIAL_BOARD_WIDTH: f64 = 0.0889;

impl StockForm {
    /// A new board item: no name, no lengths, grain along the length, no material. Sizes
    /// depend on `unit` (the model's input unit): `Inch` and `Foot` start at 3/4 x 3-1/2 in
    /// (0.01905 x 0.0889 m); the metric units at 0.019 x 0.089 m.
    pub fn new_board(unit: Unit) -> StockForm {
        let (thickness, width) = match unit {
            Unit::Inch | Unit::Foot => (IMPERIAL_STOCK_THICKNESS, IMPERIAL_BOARD_WIDTH),
            _ => METRIC_BOARD_SIZE,
        };
        StockForm {
            editing: None,
            name: String::new(),
            nominal: String::new(),
            sheet: false,
            thickness,
            width,
            length: drydock_kernel::model::DEFAULT_SHEET_SIZE.y,
            lengths: Vec::new(),
            grain: Grain::Length,
            material: None,
            source: None,
            profile: None,
        }
    }

    /// A new sheet item: no name, the default sheet size (`DEFAULT_SHEET_SIZE`, width x and
    /// length y), grain along the length, no material. Thickness: 3/4 in (0.01905 m) for
    /// `Inch` and `Foot`, 0.019 m for the metric units.
    pub fn new_sheet(unit: Unit) -> StockForm {
        StockForm {
            sheet: true,
            width: drydock_kernel::model::DEFAULT_SHEET_SIZE.x,
            ..StockForm::new_board(unit)
        }
    }

    /// The form for editing `item`: every field from it (a sheet's `width` and `length`, a
    /// board's `width` and `lengths`; the unused ones stay at the `new_board` defaults).
    pub fn edit(id: StockId, item: &StockItem) -> StockForm {
        let mut form = match item.kind {
            StockKind::Sheet { .. } => StockForm::new_sheet(Unit::Meter),
            StockKind::Board { .. } => StockForm::new_board(Unit::Meter),
        };
        form.editing = Some(id);
        form.name = item.name.clone();
        form.nominal = item.nominal.clone();
        form.thickness = item.thickness;
        match &item.kind {
            StockKind::Board { width, lengths } => {
                form.width = *width;
                form.lengths = lengths.clone();
            }
            StockKind::Sheet { length, width } => {
                form.length = *length;
                form.width = *width;
            }
        }
        form.grain = item.grain;
        form.material = item.material;
        form.source = item.source.clone();
        form.profile = item.profile.clone();
        form
    }

    /// Why the form can't be saved, in words for the user, or `None`: "Enter a name.",
    /// "Thickness must be more than zero.", "Width must be more than zero.", "Length must be
    /// more than zero." (a sheet's length), "Each length must be more than zero.", "A board
    /// can list at most 64 lengths." (`MAX_STOCK_LENGTHS`). Checked in that order; the
    /// sizes also fail when not finite. Exactly when this is `None`, `item` is `Some`.
    pub fn problem(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("Enter a name.");
        }
        let positive = |value: f64| value.is_finite() && value > 0.0;
        if !positive(self.thickness) {
            return Some("Thickness must be more than zero.");
        }
        if !positive(self.width) {
            return Some("Width must be more than zero.");
        }
        if self.sheet {
            if !positive(self.length) {
                return Some("Length must be more than zero.");
            }
        } else {
            if self.lengths.iter().any(|length| !positive(*length)) {
                return Some("Each length must be more than zero.");
            }
            if self.lengths.len() > MAX_STOCK_LENGTHS {
                return Some("A board can list at most 64 lengths.");
            }
        }
        if !self.sheet
            && let Some(profile) = &self.profile
            && !profile_is_good(profile, self.width, self.thickness)
        {
            return Some("The profile doesn't fit the width and thickness.");
        }
        None
    }

    /// The item the form describes, or `None` when `problem` says why not. The name is
    /// trimmed; the nominal is kept as typed; a sheet gets `StockKind::Sheet { length, width }`
    /// and a board `StockKind::Board { width, lengths }`.
    pub fn item(&self) -> Option<StockItem> {
        if self.problem().is_some() {
            return None;
        }
        let kind = if self.sheet {
            StockKind::Sheet {
                length: self.length,
                width: self.width,
            }
        } else {
            StockKind::Board {
                width: self.width,
                lengths: self.lengths.clone(),
            }
        };
        let item = StockItem {
            name: self.name.trim().to_string(),
            nominal: self.nominal.clone(),
            thickness: self.thickness,
            kind,
            grain: self.grain,
            material: self.material,
            source: self.source.clone(),
            profile: if self.sheet {
                None
            } else {
                self.profile.clone()
            },
        };
        stock_item_is_good(&item).then_some(item)
    }
}

/// One row of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockRow {
    pub id: StockId,
    /// Name, Type, Thickness, Width, Length, Grain, Material, Parts.
    pub cells: Vec<String>,
}

/// The table as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StockTable {
    /// Name, Type, Thickness (u), Width (u), Length (u), Grain, Material, Parts; the three
    /// sizes carry the unit like the cut list's (`Thickness (in)`; `Thickness` for
    /// architectural lengths).
    pub header: Vec<String>,
    pub rows: Vec<StockRow>,
}

/// What the user asked for in the window this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum StockEvent {
    None,
    /// OK on a new item.
    Add(StockItem),
    /// OK on an edited item.
    Set(StockId, StockItem),
    /// Remove on the selected item.
    Remove(StockId),
    /// The "Browse the Library..." button.
    BrowseLibrary,
}

/// The table for the model's stock items, ascending id, lengths in the model's length format
/// (units stripped from the cells like `cutlist_ui::cut_list_table`; make its `size_cell` and
/// `header_suffix` `pub(crate)` to share them). Cells: the name; `Board` or `Sheet`; the
/// thickness; the width; the length (a sheet's length; a board's listed lengths in the order
/// given, joined with `, `, or `Any` when it lists none); the grain (`Length`, `Width`,
/// `None`); the material's name (empty for none or an id the model doesn't have); the number
/// of definitions made from the item (`Model::made_from_stock`).
pub fn stock_table(model: &Model) -> StockTable {
    let format = model.length_format();
    let suffix = header_suffix(format);
    let header = vec![
        "Name".to_string(),
        "Type".to_string(),
        format!("Thickness{suffix}"),
        format!("Width{suffix}"),
        format!("Length{suffix}"),
        "Grain".to_string(),
        "Material".to_string(),
        "Parts".to_string(),
    ];
    let rows = model
        .stock_items()
        .map(|(id, item)| {
            let (kind, width, length) = match &item.kind {
                StockKind::Board { width, lengths } => (
                    "Board",
                    *width,
                    if lengths.is_empty() {
                        "Any".to_string()
                    } else {
                        lengths
                            .iter()
                            .map(|length| size_cell(*length, format))
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                ),
                StockKind::Sheet { length, width } => ("Sheet", *width, size_cell(*length, format)),
            };
            let cells = vec![
                item.name.clone(),
                kind.to_string(),
                size_cell(item.thickness, format),
                size_cell(width, format),
                length,
                match item.grain {
                    Grain::Length => "Length",
                    Grain::Width => "Width",
                    Grain::None => "None",
                }
                .to_string(),
                item.material
                    .and_then(|id| model.material(id))
                    .map(|material| material.name.clone())
                    .unwrap_or_default(),
                model.made_from_stock(id).len().to_string(),
            ];
            StockRow { id, cells }
        })
        .collect();
    StockTable { header, rows }
}

/// The line under the table for an item added from a library:
/// `Source: <library> / <item> (<version>)`; `None` for an item without a source.
pub fn source_line(item: &StockItem) -> Option<String> {
    item.source.as_ref().map(|source| {
        format!(
            "Source: {} / {} ({})",
            source.library, source.item, source.version
        )
    })
}

/// Draw the window's content into `ui`. See the spec for the layout. `Some` event on the
/// frame the user presses OK in the form, Remove, or the "Browse the Library..." button.
pub fn stock_ui(ui: &mut egui::Ui, dialog: &mut StockDialog, model: &Model) -> StockEvent {
    let mut event = StockEvent::None;

    if let Some(id) = dialog.selected
        && model.stock_item(id).is_none()
    {
        dialog.selected = None;
    }

    let mut browse_library = false;
    if crate::look::primary_button_sized(
        ui,
        "Browse the Library...",
        egui::vec2(ui.available_width(), crate::icons::BUTTON_SIZE),
    )
    .on_hover_text("Open the Library to find ready-made stock")
    .clicked()
    {
        browse_library = true;
    }

    ui.horizontal(|ui| {
        if ui.button("Add Board...").clicked() {
            dialog.form = Some(StockForm::new_board(model.length_format().input_unit()));
        }
        if ui.button("Add Sheet...").clicked() {
            dialog.form = Some(StockForm::new_sheet(model.length_format().input_unit()));
        }
        let selected = dialog.selected;
        if ui
            .add_enabled(selected.is_some(), egui::Button::new("Edit..."))
            .clicked()
            && let Some(id) = selected
            && let Some(item) = model.stock_item(id)
        {
            dialog.form = Some(StockForm::edit(id, item));
        }
        if ui
            .add_enabled(selected.is_some(), egui::Button::new("Remove"))
            .clicked()
            && let Some(id) = selected
        {
            event = StockEvent::Remove(id);
        }
    });

    let table = stock_table(model);
    egui::ScrollArea::vertical()
        .max_height(240.0)
        .show(ui, |ui| {
            egui::Grid::new("stock_table").striped(true).show(ui, |ui| {
                for cell in &table.header {
                    ui.label(egui::RichText::new(cell).strong());
                }
                ui.end_row();
                for row in &table.rows {
                    let selected = dialog.selected == Some(row.id);
                    if ui.selectable_label(selected, &row.cells[0]).clicked() {
                        dialog.selected = Some(row.id);
                    }
                    for cell in &row.cells[1..] {
                        ui.label(cell);
                    }
                    ui.end_row();
                }
            });
        });

    if let Some(id) = dialog.selected
        && let Some(item) = model.stock_item(id)
    {
        if !item.nominal.is_empty() {
            ui.label(format!("Nominal: {}", item.nominal));
        }
        if let Some(line) = source_line(item) {
            ui.label(line);
        }
    }

    let unit = model.length_format().input_unit();
    let unit_name = unit_abbrev(unit);
    let mut close = false;
    if let Some(form) = &mut dialog.form {
        ui.separator();
        let heading = if form.editing.is_some() {
            "Edit stock"
        } else if form.sheet {
            "New sheet"
        } else {
            "New board"
        };
        ui.heading(heading);

        ui.horizontal(|ui| {
            let label = ui.label(field_label("Name"));
            ui.add(egui::TextEdit::singleline(&mut form.name))
                .labelled_by(label.id);
        });
        ui.horizontal(|ui| {
            let label = ui.label(field_label("Nominal"));
            ui.add(egui::TextEdit::singleline(&mut form.nominal))
                .labelled_by(label.id);
        });

        let mut remove_length = None;
        let sizes_enabled = form.profile.is_none();
        let length_row = |ui: &mut egui::Ui, text: String, value: &mut f64, enabled: bool| {
            let label = ui.label(&text);
            let response = ui
                .add_enabled(enabled, length_drag(value, unit))
                .labelled_by(label.id);
            let shown = *value / meters_per(unit);
            ui.ctx().accesskit_node_builder(response.id, |builder| {
                builder.set_label(format!("{text} {shown}"));
            });
        };
        ui.horizontal(|ui| {
            length_row(
                ui,
                field_label(&format!("Thickness ({unit_name})")),
                &mut form.thickness,
                sizes_enabled,
            );
        });
        ui.horizontal(|ui| {
            length_row(
                ui,
                field_label(&format!("Width ({unit_name})")),
                &mut form.width,
                sizes_enabled,
            );
        });
        if form.profile.is_some() {
            ui.label("The profile sets the thickness and width.");
        }
        if form.sheet {
            ui.horizontal(|ui| {
                length_row(
                    ui,
                    field_label(&format!("Length ({unit_name})")),
                    &mut form.length,
                    true,
                );
            });
        } else {
            for (index, length) in form.lengths.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let text = field_label(&format!("Length {} ({unit_name})", index + 1));
                    length_row(ui, text, length, true);
                    if ui.button("Remove length").clicked() {
                        remove_length = Some(index);
                    }
                });
            }
            if let Some(index) = remove_length {
                form.lengths.remove(index);
            }
            ui.horizontal(|ui| {
                if ui.button("Add length").clicked() {
                    let new = form.lengths.last().copied().unwrap_or(2.4384);
                    form.lengths.push(new);
                }
            });
        }

        ui.horizontal(|ui| {
            ui.label(field_label("Grain"));
            ui.radio_value(&mut form.grain, Grain::Length, "Length");
            ui.radio_value(&mut form.grain, Grain::Width, "Width");
            ui.radio_value(&mut form.grain, Grain::None, "None");
        });

        ui.horizontal(|ui| {
            ui.label(field_label("Material"));
            let shown = form
                .material
                .and_then(|id| model.material(id))
                .map(|material| material.name.clone())
                .unwrap_or_else(|| "None".to_string());
            let enabled = ui.is_enabled();
            let combo = egui::ComboBox::from_id_salt("stock_form_material")
                .selected_text(shown.clone())
                .show_ui(ui, |ui| {
                    let current = form.material.is_none();
                    if ui.selectable_label(current, "None").clicked() && !current {
                        form.material = None;
                    }
                    for (id, material) in model.materials() {
                        let current = form.material == Some(id);
                        if ui.selectable_label(current, &material.name).clicked() && !current {
                            form.material = Some(id);
                        }
                    }
                });
            combo.response.widget_info(|| {
                let mut info =
                    egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, "Material:");
                info.current_text_value = Some(shown.clone());
                info
            });
        });

        if let Some(problem) = form.problem() {
            ui.colored_label(ui.visuals().warn_fg_color, problem);
        }
        let item = form.item();
        let editing = form.editing;
        match button_row(
            ui,
            &[
                DialogButton {
                    label: "OK",
                    default: true,
                    enabled: item.is_some(),
                },
                DialogButton {
                    label: "Cancel",
                    default: false,
                    enabled: true,
                },
            ],
        ) {
            Some(0) => {
                if let Some(item) = item {
                    event = match editing {
                        Some(id) => StockEvent::Set(id, item),
                        None => StockEvent::Add(item),
                    };
                    close = true;
                }
            }
            Some(1) => close = true,
            _ => {}
        }
    }
    if close {
        dialog.form = None;
    }

    // The Library event wins if another control also fired in the same frame.
    if browse_library {
        StockEvent::BrowseLibrary
    } else {
        event
    }
}

/// The window around `stock_ui`: `dialog::dialog_window`, title `Stock`, about 640 x 480,
/// bound to `dialog.open`.
pub fn stock_window(ctx: &egui::Context, dialog: &mut StockDialog, model: &Model) -> StockEvent {
    let mut event = StockEvent::None;
    let mut open = dialog.open;
    dialog::dialog_window(
        ctx,
        &DialogWindow {
            title: "Stock",
            size: egui::vec2(640.0, 480.0),
        },
        &mut open,
        |ui| {
            event = stock_ui(ui, dialog, model);
        },
    );
    dialog.open = open;
    event
}
