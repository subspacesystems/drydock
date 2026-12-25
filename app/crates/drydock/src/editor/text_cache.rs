// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What the 3D text preview keeps between paints (`docs/specs/m17-textpreview-cache.md`).

use super::Editor;

/// The kept outline and preview, with how often each was made.
#[derive(Default)]
pub(super) struct TextCache {
    outlines_built: u64,
    previews_built: u64,
}

impl Editor {
    /// How often this editor has tessellated text into outlines.
    pub fn text_outlines_built(&self) -> u64 {
        self.text_cache.borrow().outlines_built
    }

    /// How often this editor has built the 3D text preview's segments.
    pub fn text_previews_built(&self) -> u64 {
        self.text_cache.borrow().previews_built
    }
}
