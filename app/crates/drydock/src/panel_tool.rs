// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Panel tool: pick a sheet stock item, draw a rectangle on a plane as the Rectangle tool
//! does (two corners, or one corner and typed sizes), and a panel of the sheet's thickness
//! stands on that rectangle (`docs/specs/m14-panel-tool.md`). `Editor` owns one `PanelTool`
//! and calls it from its pointer, click, key and preview code; the panel itself is
//! `Model::add_board` with `PartParams::Panel` (`drydock_kernel::board`).

use drydock_kernel::geom;
use drydock_kernel::model::Model;
use drydock_kernel::stock_items::{StockId, StockKind};
use drydock_kernel::tools::plane::DrawPlane;
use eframe::egui;
use glam::{DMat4, DVec3};

/// Shown in the options and as the status-bar hint while the model has no sheet stock item.
pub const NO_STOCK_TEXT: &str = "No sheet stock in this model. Add some with Tools > Stock.";
/// Status-bar hint before the first corner is placed.
pub const HINT_START: &str = "Click the panel's first corner.";
/// Status-bar hint once the first corner is placed.
pub const HINT_END: &str =
    "Click the opposite corner, or type two lengths and press Enter. Esc cancels.";
/// The message when the rectangle is bigger than the sheet. Nothing is placed.
pub const TOO_BIG_TEXT: &str = "That is bigger than the sheet.";
/// The undo step's label.
pub const LABEL: &str = "Add Panel";

/// What the tool remembers: the sheet picked, the plane being drawn on and the first corner.
#[derive(Clone, Debug)]
pub struct PanelTool {
    /// The sheet stock item picked in the options; it stays picked between panels.
    #[allow(dead_code)] // used by the implementation
    pub(crate) stock: Option<StockId>,
    /// The plane the rectangle lies in, chosen as the Rectangle tool chooses it (the face under
    /// the first click, else the ground; arrow-key plane locks).
    #[allow(dead_code)] // used by the implementation
    pub(crate) plane: DrawPlane,
    /// The first corner (editing context coordinates).
    #[allow(dead_code)] // used by the implementation
    pub(crate) start: Option<DVec3>,
    /// Where the pointer last was after the first corner (inference applied), for the preview,
    /// the measurement and the direction typed sizes go in.
    #[allow(dead_code)] // used by the implementation
    pub(crate) cursor: Option<DVec3>,
}

impl Default for PanelTool {
    fn default() -> PanelTool {
        PanelTool {
            stock: None,
            plane: DrawPlane {
                u: DVec3::X,
                v: DVec3::Y,
            },
            start: None,
            cursor: None,
        }
    }
}

impl PanelTool {
    pub fn new() -> PanelTool {
        PanelTool::default()
    }

    /// Forget the first corner and the pointer, not the sheet picked.
    pub fn reset(&mut self) {
        self.start = None;
        self.cursor = None;
    }
}

/// Where and how big a panel is: the frame of its definition's axes (length x, width y,
/// thickness z) in the editing context's coordinates, and its length and width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelPlacement {
    pub transform: DMat4,
    pub length: f64,
    pub width: f64,
}

/// The model's sheet stock items (`StockKind::Sheet`) as id and name, ascending id; boards are
/// left out.
pub fn panel_stock_items(model: &Model) -> Vec<(StockId, String)> {
    model
        .stock_items()
        .filter(|(_, item)| matches!(item.kind, StockKind::Sheet { .. }))
        .map(|(id, item)| (id, item.name.clone()))
        .collect()
}

/// The stock item the tool uses: `picked` when the model still has it and it is a sheet item,
/// else the lowest-id sheet item, else `None`.
pub fn effective_stock(picked: Option<StockId>, model: &Model) -> Option<StockId> {
    let mut sheet_items = panel_stock_items(model).into_iter().map(|(id, _)| id);
    if let Some(picked) = picked
        && model
            .stock_item(picked)
            .is_some_and(|item| matches!(item.kind, StockKind::Sheet { .. }))
    {
        return Some(picked);
    }
    sheet_items.next()
}

/// The panel a rectangle on `plane` makes, from its opposite corners `a` and `b` (any two
/// points; each is moved into the plane through `a` first). With `du` and `dv` the sides along
/// `plane.u` and `plane.v` (signed, `b - a`):
/// - the panel's length axis `x` is `plane.u` when `|du| >= |dv|`, else `plane.v` (the longer side
///   is the panel's length, which is the grain direction of a sheet); `length = max(|du|,|dv|)`
///   and `width = min(|du|,|dv|)`;
/// - the thickness axis `z` is the plane's normal (`plane.u × plane.v`), so the panel grows
///   *along the normal*: out of the face towards the viewer when drawn on a face, up when drawn
///   on the ground;
/// - the width axis is `y = z × x`;
/// - the origin is the rectangle's corner with the smallest coordinates along `x` and `y`, so
///   the panel's box covers the rectangle exactly (`0..length`, `0..width` in x and y).
///
/// `None` when either side is `<= geom::LINEAR_TOL`.
pub fn panel_placement(a: DVec3, b: DVec3, plane: DrawPlane) -> Option<PanelPlacement> {
    let b = plane.project(a, b);
    let du = (b - a).dot(plane.u);
    let dv = (b - a).dot(plane.v);
    if du.abs() <= geom::LINEAR_TOL || dv.abs() <= geom::LINEAR_TOL {
        return None;
    }
    let length_along_u = du.abs() >= dv.abs();
    let (x, length, width) = if length_along_u {
        (plane.u, du.abs(), dv.abs())
    } else {
        (plane.v, dv.abs(), du.abs())
    };
    let z = plane.u.cross(plane.v);
    let y = z.cross(x);
    let origin = if length_along_u {
        a + plane.u * du.min(0.0) + plane.v * dv.min(0.0)
    } else {
        a + plane.u * du.max(0.0) + plane.v * dv.min(0.0)
    };
    Some(PanelPlacement {
        transform: DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            z.extend(0.0),
            origin.extend(1.0),
        ),
        length,
        width,
    })
}

/// The tool's options, drawn by the app in a small window while the Panel tool is current: a
/// combo box labelled `Sheet:` (`widget_info` of type `ComboBox`, value = the shown name) with
/// the names from `panel_stock_items`, the effective stock item selected; or, when the model
/// has no sheet stock, the label `NO_STOCK_TEXT` and no combo box. Choosing another item sets
/// `*picked` to it and returns true; choosing the one already shown changes nothing.
pub fn panel_options_ui(ui: &mut egui::Ui, picked: &mut Option<StockId>, model: &Model) -> bool {
    let items = panel_stock_items(model);
    if items.is_empty() {
        ui.label(NO_STOCK_TEXT);
        return false;
    }
    let effective = effective_stock(*picked, model);
    let shown = effective
        .and_then(|id| items.iter().find(|(item, _)| *item == id))
        .map(|(_, name)| name.clone())
        .unwrap_or_default();
    let enabled = ui.is_enabled();
    let mut changed = false;
    let combo = egui::ComboBox::from_id_salt("panel_tool_stock")
        .selected_text(shown.clone())
        .show_ui(ui, |ui| {
            for (id, name) in &items {
                let current = effective == Some(*id);
                if ui.selectable_label(current, name).clicked() && !current {
                    *picked = Some(*id);
                    changed = true;
                }
            }
        });
    combo.response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, "Sheet:");
        info.current_text_value = Some(shown.clone());
        info
    });
    changed
}
