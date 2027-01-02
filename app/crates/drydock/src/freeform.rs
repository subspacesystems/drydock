// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The "Make this board freeform?" question a geometry tool asks before it acts inside a
//! board or panel (`docs/specs/m14-board-entity-info.md`, "Freeform"). The editor holds the
//! held action (`Editor::freeform_question`, `Editor::answer_freeform`); the app shows
//! `freeform_dialog` while there is a question.

use drydock_kernel::model::DefinitionId;
use eframe::egui;
use glam::DVec2;

use crate::editor::Viewport;
use crate::input::Modifiers;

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
    /// What the question is about when it covers more than one selected part
    /// (`Editor::offset_instances`); `None` for one, which `panel` describes.
    pub several: Option<Several>,
}

/// The kinds of the parts one question covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Several {
    Boards,
    Panels,
    /// Boards and panels.
    Parts,
}

/// What the tool asked to do, held until the question is answered.
#[derive(Clone, Debug, PartialEq)]
pub enum HeldAction {
    Click {
        view: Viewport,
        cursor: DVec2,
        mods: Modifiers,
        count: u32,
    },
    Erase,
    /// Flip on this axis (`Editor::flip`).
    Flip(usize),
    /// Grow or shrink by this clearance (`Editor::offset_instances`).
    Offset {
        direction: crate::clearance_offset::Direction,
        clearance_m: f64,
    },
}

/// The question and the action waiting for its answer.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldFreeform {
    pub question: FreeformQuestion,
    pub action: HeldAction,
}

/// The dialog's text: "Make this board freeform? It keeps its stock but loses its
/// parameters." ("panel" for a panel).
pub fn freeform_message(question: &FreeformQuestion) -> String {
    if let Some(several) = question.several {
        let what = match several {
            Several::Boards => "boards",
            Several::Panels => "panels",
            Several::Parts => "parts",
        };
        return format!(
            "Make these {what} freeform? They keep their stock but lose their parameters."
        );
    }
    let what = if question.panel { "panel" } else { "board" };
    format!("Make this {what} freeform? It keeps its stock but loses its parameters.")
}

/// Show the question as a modal `dialog::confirm_dialog` (title `FREEFORM_TITLE`, message
/// `freeform_message`, action `FREEFORM_YES`, id "freeform"). `Some(true)` for Make
/// Freeform, `Some(false)` for Cancel, Enter or Escape, `None` while it waits.
pub fn freeform_dialog(ctx: &egui::Context, question: &FreeformQuestion) -> Option<bool> {
    crate::dialog::confirm_dialog(
        ctx,
        egui::Id::new("freeform"),
        FREEFORM_TITLE,
        &freeform_message(question),
        FREEFORM_YES,
    )
}
