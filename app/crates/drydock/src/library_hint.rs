// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The one-time hint that the Library exists: its seen/unseen state, the marker file that
//! remembers it between runs, and the small non-modal notice.
//!
//! Behaviour: `docs/specs/m15-library-hint.md`.

use std::ffi::OsString;
use std::path::PathBuf;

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
        let _ = file;
        unimplemented!("m15-library-hint")
    }

    /// Already seen, with no file: the screenshot harness starts here.
    pub fn seen_state() -> Self {
        unimplemented!("m15-library-hint")
    }

    /// True when the notice should be drawn: unseen and a model is shown.
    pub fn visible(&self, model_shown: bool) -> bool {
        let _ = (model_shown, self.seen, &self.file);
        unimplemented!("m15-library-hint")
    }

    /// Mark seen for good: set the flag, then write the marker file (creating its folder).
    /// A failed write is ignored; the flag stays set for the session.
    pub fn mark_seen(&mut self) {
        unimplemented!("m15-library-hint")
    }
}

/// `library-hint-seen` in the config folder, from environment variables read through `var`
/// (same lookup as `recent::recent_file`).
pub fn hint_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let _ = var;
    unimplemented!("m15-library-hint")
}

/// Draw the notice as a small non-modal `egui::Area` anchored at the top centre of `rect`
/// (the viewport). Returns the button pressed this frame, if any.
pub fn hint_ui(ctx: &eframe::egui::Context, rect: eframe::egui::Rect) -> Option<HintChoice> {
    let _ = (ctx, rect);
    unimplemented!("m15-library-hint")
}
