// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool while the selection is one board or panel: handles at its ends that change
//! its stored length or width (`docs/specs/m21-stock-scale-tool.md`). The box is
//! `scale_tool`'s.

use super::*;
use drydock_kernel::board_ends::AlignedEnds;
use drydock_kernel::tools::resize::Resize;

/// The status-bar hint before a handle is grabbed.
pub const HINT_START: &str = "Drag a handle to resize the part.";
/// The status-bar hint during a drag.
pub const HINT_DRAG: &str = "Click the new end, or type how much and press Enter. Esc cancels.";

impl Editor {
    /// Scale: the handles offered instead of the box, in the open body's coordinates
    /// (`tools::resize::grips` of the selection). Empty for other tools.
    pub fn resize_grips(&self, model: &Model) -> Vec<AlignedEnds> {
        let _ = model;
        unimplemented!("m21-stock-scale-tool")
    }

    /// Whether the Scale tool works on ends of a stock part rather than on the box: there are
    /// `resize_grips`, or one of them is being dragged. Never during a drag of the box.
    pub fn resizes(&self, model: &Model) -> bool {
        let _ = model;
        unimplemented!("m21-stock-scale-tool")
    }

    /// Scale: the index in `resize_grips` of the handle under the cursor, while nothing is
    /// being dragged.
    pub fn resize_hover(&self) -> Option<usize> {
        self.resize_hover.filter(|_| self.tool == Tool::Scale)
    }

    /// Scale: the resize the drag of a stock part's end shows.
    pub fn resize_drag(&self) -> Option<&Resize> {
        self.resize.drag()
    }

    /// Scale: the status-bar hint for a stock part, `HINT_START` or `HINT_DRAG`; `None` when
    /// the box is offered, and for other tools.
    pub fn resize_hint(&self, model: &Model) -> Option<&'static str> {
        self.resizes(model).then(|| {
            if self.resize.drag().is_some() {
                HINT_DRAG
            } else {
                HINT_START
            }
        })
    }

    /// The measurement box's label and value for a stock part.
    pub(super) fn resize_measurement(&self, model: &Model) -> (&'static str, String) {
        let _ = model;
        unimplemented!("m21-stock-scale-tool")
    }

    /// `pointer_move` while `resizes`.
    pub(super) fn move_resize(
        &mut self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) {
        let _ = (model, view, cursor, mods);
        unimplemented!("m21-stock-scale-tool")
    }

    /// `click` while `resizes`: grab the handle under the cursor, or finish the drag. True when
    /// the model changed.
    pub(super) fn click_resize(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) -> bool {
        let _ = (model, view, cursor, mods);
        unimplemented!("m21-stock-scale-tool")
    }

    /// Enter with typed text while `resizes`. True when the model changed.
    pub(super) fn enter_resize(&mut self, text: &str, model: &mut Model) -> bool {
        let _ = (text, model);
        unimplemented!("m21-stock-scale-tool")
    }
}
