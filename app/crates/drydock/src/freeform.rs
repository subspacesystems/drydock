// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The "Make this board freeform?" question a geometry tool asks before it acts inside a
//! board or panel (`docs/specs/m14-board-entity-info.md`, "Freeform"). The editor holds the
//! held action (`Editor::freeform_question`, `Editor::answer_freeform`); the app shows
//! `freeform_dialog` while there is a question.

use drydock_kernel::model::DefinitionId;
use eframe::egui;

/// The dialog's title.
pub const FREEFORM_TITLE: &str = "Make Freeform";
/// The confirming button's label (the other is "Cancel", the default).
pub const FREEFORM_YES: &str = "Make Freeform";
/// The undo step's label when the answer is yes.
pub const FREEFORM_LABEL: &str = "Make Freeform";

/// What the editor is waiting to have answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreeformQuestion {
    /// The board or panel definition the tool wants to change.
    pub definition: DefinitionId,
    /// A panel (its definition holds `PartParams::Panel`) rather than a board.
    pub panel: bool,
}

/// The dialog's text: "Make this board freeform? It keeps its stock but loses its
/// parameters." ("panel" for a panel).
pub fn freeform_message(question: &FreeformQuestion) -> String {
    let _ = question;
    unimplemented!("m14-board-entity-info")
}

/// Show the question as a modal `dialog::confirm_dialog` (title `FREEFORM_TITLE`, message
/// `freeform_message`, action `FREEFORM_YES`, id "freeform"). `Some(true)` for Make
/// Freeform, `Some(false)` for Cancel, Enter or Escape, `None` while it waits.
pub fn freeform_dialog(ctx: &egui::Context, question: &FreeformQuestion) -> Option<bool> {
    let _ = (ctx, question);
    unimplemented!("m14-board-entity-info")
}
