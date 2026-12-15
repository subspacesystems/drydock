// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Board tool: pick a board stock item, click a start point and an end point (or click the
//! start and type a length), and a board of that length is placed along the line
//! (`docs/specs/m14-board-tool.md`). `Editor` owns one `BoardTool` and calls it from its
//! pointer, click, key and preview code; the board itself is `Model::add_board`
//! (`drydock_kernel::board`).

use drydock_kernel::geom;
use drydock_kernel::model::Model;
use drydock_kernel::stock_items::{StockId, StockKind};
use eframe::egui;
use glam::{DMat4, DVec3};

/// Shown in the options and as the status-bar hint while the model has no board stock item.
pub const NO_STOCK_TEXT: &str = "No board stock in this model. Add some with Tools > Stock.";
/// Status-bar hint before the start point is placed.
pub const HINT_START: &str = "Click the board's start point.";
/// Status-bar hint once the start point is placed.
pub const HINT_END: &str = "Click the end point, or type a length and press Enter. Esc cancels.";
/// The undo step's label.
pub const LABEL: &str = "Add Board";

/// How a board lies: `Flat` has its thickness along the reference direction (the start face's
/// normal, or blue), as `board_transform` does; `OnEdge` has its width along it instead.
/// `docs/specs/m14-board-axis-inference.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoardOrientation {
    #[default]
    Flat,
    OnEdge,
}

/// What the tool remembers: the stock item picked and the start point once clicked.
#[derive(Clone, Debug, Default)]
pub struct BoardTool {
    /// The stock item picked in the options; it stays picked between boards.
    #[allow(dead_code)] // used by the implementation
    pub(crate) stock: Option<StockId>,
    /// The start point (in the editing context's coordinates) and the normal of the face under
    /// it, when there was one, turned to face the viewer.
    #[allow(dead_code)] // used by the implementation
    pub(crate) start: Option<(DVec3, Option<DVec3>)>,
    /// Where the pointer last was after the start (inference applied): the direction a typed
    /// length goes in.
    #[allow(dead_code)] // used by the implementation
    pub(crate) toward: Option<DVec3>,
    /// The box of the board the pointer's position would make (length, width, thickness;
    /// `Model::board_size`), worked out when the pointer moves, for the preview. `None` without
    /// a start point, a length or a stock item.
    #[allow(dead_code)] // used by the implementation
    pub(crate) size: Option<DVec3>,
    /// Flat or On edge; stays between boards (`reset` leaves it alone).
    pub(crate) orientation: BoardOrientation,
}

impl BoardTool {
    pub fn new() -> BoardTool {
        BoardTool::default()
    }

    /// Forget the start point and the pointer, not the stock item picked.
    pub fn reset(&mut self) {
        self.start = None;
        self.toward = None;
        self.size = None;
    }
}

/// The model's board stock items (`StockKind::Board`) as id and name, ascending id; sheets are
/// left out.
pub fn board_stock_items(model: &Model) -> Vec<(StockId, String)> {
    model
        .stock_items()
        .filter(|(_, item)| matches!(item.kind, StockKind::Board { .. }))
        .map(|(id, item)| (id, item.name.clone()))
        .collect()
}

/// The stock item the tool uses: `picked` when the model still has it and it is a board item,
/// else the lowest-id board item, else `None`.
pub fn effective_stock(picked: Option<StockId>, model: &Model) -> Option<StockId> {
    let mut board_items = board_stock_items(model).into_iter().map(|(id, _)| id);
    if let Some(picked) = picked
        && model
            .stock_item(picked)
            .is_some_and(|item| matches!(item.kind, StockKind::Board { .. }))
    {
        return Some(picked);
    }
    board_items.next()
}

/// The frame placing a board: definition coordinates (x along the length, y across the width,
/// z through the thickness; `drydock_kernel::board`) into the editing context's, as in
/// "The orientation rule" of the spec. `face_normal` is the unit normal of the face under the
/// start point, already turned to face the viewer, or `None` when the start is on no face.
/// `None` when `start` and `end` are closer than `drydock_kernel::geom::LINEAR_TOL`.
pub fn board_transform(start: DVec3, end: DVec3, face_normal: Option<DVec3>) -> Option<DMat4> {
    let delta = end - start;
    if delta.length() <= geom::LINEAR_TOL {
        return None;
    }
    let x = delta.normalize();
    let r = face_normal
        .filter(|r| r.cross(x).length() > 1e-6)
        .or_else(|| (DVec3::Z.cross(x).length() > 1e-6).then_some(DVec3::Z))
        .unwrap_or(DVec3::X);
    let z = (r - x * x.dot(r)).normalize();
    let y = z.cross(x);
    Some(DMat4::from_cols(
        x.extend(0.0),
        y.extend(0.0),
        z.extend(0.0),
        start.extend(1.0),
    ))
}

/// `board_transform` for either orientation. `Flat` gives exactly `board_transform`'s frame.
/// `OnEdge` keeps its x axis and its reference direction `z` (the thickness axis of the flat
/// frame) but makes that direction the width: the frame is x, y = z_flat, z = x cross y (so the
/// thickness extends to the right of the line, the width up from it). Right-handed, rotation
/// only, origin at `start`. `None` as in `board_transform`.
pub fn board_transform_oriented(
    start: DVec3,
    end: DVec3,
    face_normal: Option<DVec3>,
    orientation: BoardOrientation,
) -> Option<DMat4> {
    let flat = board_transform(start, end, face_normal)?;
    match orientation {
        BoardOrientation::Flat => Some(flat),
        BoardOrientation::OnEdge => {
            let x = flat.x_axis.truncate();
            let y = flat.z_axis.truncate();
            let z = x.cross(y);
            Some(DMat4::from_cols(
                x.extend(0.0),
                y.extend(0.0),
                z.extend(0.0),
                start.extend(1.0),
            ))
        }
    }
}

/// The orientation choice, drawn under the stock combo box in the Board window: two radio
/// buttons (`widget_info` type `RadioButton`) labelled `Flat` and `On edge`, the current one
/// checked. Clicking the other sets `*orientation` and returns true.
pub fn board_orientation_ui(ui: &mut egui::Ui, orientation: &mut BoardOrientation) -> bool {
    let before = *orientation;
    ui.horizontal(|ui| {
        ui.radio_value(orientation, BoardOrientation::Flat, "Flat");
        ui.radio_value(orientation, BoardOrientation::OnEdge, "On edge");
    });
    *orientation != before
}

/// The tool's options, drawn by the app in a small window while the Board tool is current: a
/// combo box labelled `Stock:` (`widget_info` of type `ComboBox`, value = the shown name) with
/// the names from `board_stock_items`, the effective stock item selected; or, when the model
/// has no board stock, the label `NO_STOCK_TEXT` and no combo box. Choosing another item sets
/// `*picked` to it and returns true; choosing the one already shown changes nothing.
pub fn board_options_ui(ui: &mut egui::Ui, picked: &mut Option<StockId>, model: &Model) -> bool {
    let items = board_stock_items(model);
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
    let combo = egui::ComboBox::from_id_salt("board_tool_stock")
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
        let mut info = egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, "Stock:");
        info.current_text_value = Some(shown.clone());
        info
    });
    changed
}
