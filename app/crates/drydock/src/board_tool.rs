// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Board tool: pick a board stock item, click a start point and an end point (or click the
//! start and type a length), and a board of that length is placed along the line
//! (`docs/specs/m14-board-tool.md`). `Editor` owns one `BoardTool` and calls it from its
//! pointer, click, key and preview code; the board itself is `Model::add_board`
//! (`drydock_kernel::board`).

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
    let _ = (picked, model);
    unimplemented!("m14-board-tool")
}

/// The frame placing a board: definition coordinates (x along the length, y across the width,
/// z through the thickness; `drydock_kernel::board`) into the editing context's, as in
/// "The orientation rule" of the spec. `face_normal` is the unit normal of the face under the
/// start point, already turned to face the viewer, or `None` when the start is on no face.
/// `None` when `start` and `end` are closer than `drydock_kernel::geom::LINEAR_TOL`.
pub fn board_transform(start: DVec3, end: DVec3, face_normal: Option<DVec3>) -> Option<DMat4> {
    let _ = (start, end, face_normal);
    unimplemented!("m14-board-tool")
}

/// The tool's options, drawn by the app in a small window while the Board tool is current: a
/// combo box labelled `Stock:` (`widget_info` of type `ComboBox`, value = the shown name) with
/// the names from `board_stock_items`, the effective stock item selected; or, when the model
/// has no board stock, the label `NO_STOCK_TEXT` and no combo box. Choosing another item sets
/// `*picked` to it and returns true; choosing the one already shown changes nothing.
pub fn board_options_ui(ui: &mut egui::Ui, picked: &mut Option<StockId>, model: &Model) -> bool {
    let _ = (ui, picked, model);
    unimplemented!("m14-board-tool")
}
