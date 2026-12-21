// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The one-time hint that the Library exists: its seen/unseen state, the marker file that
//! remembers it between runs, and the small non-modal notice.
//!
//! Behaviour: `docs/specs/m15-library-hint.md`.

use std::ffi::OsString;
use std::path::PathBuf;

use eframe::egui;

/// The notice's text.
pub const HINT_TEXT: &str =
    "The Drydock Library has components, materials and stock you can add to your model.";
/// The button that opens the Library.
pub const OPEN_LABEL: &str = "Open Library";
/// The button that closes the notice.
pub const DISMISS_LABEL: &str = "Dismiss";

/// What the user chose in the notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintChoice {
    Open,
    Dismiss,
}

/// Whether the hint has been seen, and the marker file that keeps that between runs.
#[derive(Clone, Debug)]
pub struct LibraryHint {
    seen: bool,
    file: Option<PathBuf>,
}

impl LibraryHint {
    /// Unseen when `file` is `Some` and does not exist; seen when it exists, and seen (for
    /// this session) when `file` is `None`, because nothing could be remembered.
    pub fn load(file: Option<PathBuf>) -> Self {
        let seen = file.as_ref().is_none_or(|file| file.exists());
        Self { seen, file }
    }

    /// Already seen, with no file: the screenshot harness starts here.
    pub fn seen_state() -> Self {
        Self {
            seen: true,
            file: None,
        }
    }

    /// True when the notice should be drawn: unseen and a model is shown.
    pub fn visible(&self, model_shown: bool) -> bool {
        !self.seen && model_shown
    }

    /// Mark seen for good: set the flag, then write the marker file (creating its folder).
    /// A failed write is ignored; the flag stays set for the session.
    pub fn mark_seen(&mut self) {
        self.seen = true;
        if let Some(file) = &self.file {
            let _ = write_marker(file);
        }
    }
}

/// `library-hint-seen` in the config folder, from environment variables read through `var`
/// (same lookup as `recent::recent_file`).
pub fn hint_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::recent::config_dir(var).map(|dir| dir.join("library-hint-seen"))
}

/// Write the empty marker file, creating its folder and writing through a temporary file.
fn write_marker(file: &std::path::Path) -> std::io::Result<()> {
    let folder = file.parent().unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(folder)?;
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "library-hint-seen".to_owned());
    let temp = folder.join(format!(".{name}.tmp"));
    std::fs::write(&temp, "")?;
    std::fs::rename(&temp, file)
}

/// Draw the notice as a small non-modal `egui::Area` anchored at the top centre of `rect`
/// (the viewport). Returns the button pressed this frame, if any.
pub fn hint_ui(ctx: &eframe::egui::Context, rect: eframe::egui::Rect) -> Option<HintChoice> {
    let mut choice = None;
    egui::Area::new(egui::Id::new("library-hint"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(egui::pos2(rect.center().x, rect.top() + 8.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(HINT_TEXT);
                    if ui.button(OPEN_LABEL).clicked() {
                        choice = Some(HintChoice::Open);
                    }
                    if ui.button(DISMISS_LABEL).clicked() {
                        choice = Some(HintChoice::Dismiss);
                    }
                });
            });
        });
    choice
}
