// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What the 3D text preview keeps between paints (`docs/specs/m17-textpreview-cache.md`).

use super::Editor;
use drydock_dae::TextOutline;
use drydock_kernel::model::BodyId;
use drydock_kernel::topology::FaceId;
use glam::{DMat4, DVec3};

/// Everything the preview's segments are made from; the height and the mode are not inputs.
#[derive(PartialEq)]
pub(super) struct PreviewKey {
    /// The model's identity and revision.
    pub model: (u64, u64),
    /// The open body.
    pub body: BodyId,
    /// The open context's world transform.
    pub world: DMat4,
    /// The text, as handed to `text_outline`.
    pub text: String,
    /// The size, as handed to `text_outline`.
    pub size: f64,
    /// The hover face and the point on it, in open body coordinates.
    pub face: FaceId,
    pub point: DVec3,
}

/// The kept outline and preview, with how often each was made.
#[derive(Default)]
pub(super) struct TextCache {
    outlines_built: u64,
    previews_built: u64,
    /// The last outline, keyed on the text and the size handed to `text_outline`. It outlives
    /// the pending text: beginning the same text again reuses it.
    outline: Option<(String, f64, TextOutline)>,
    /// The last preview's segments, keyed on everything they are made from.
    preview: Option<(PreviewKey, Vec<(DVec3, DVec3)>)>,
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

    /// The outline of `text` at `size` (the tolerance stays `size / 200.0`), kept between
    /// calls: `text_outline` runs only when the text or the size changes. `None` when
    /// `text_outline` refuses.
    pub(super) fn kept_text_outline(&self, text: &str, size: f64) -> Option<TextOutline> {
        if let Some((kept_text, kept_size, kept)) = self.text_cache.borrow().outline.as_ref()
            && kept_text == text
            && *kept_size == size
        {
            return Some(kept.clone());
        }
        let outline =
            drydock_dae::text_outline(crate::look::ROBOTO, text, size, size / 200.0).ok()?;
        let mut cache = self.text_cache.borrow_mut();
        cache.outlines_built += 1;
        cache.outline = Some((text.to_string(), size, outline.clone()));
        Some(outline)
    }

    /// The kept preview's segments for `key`, when nothing they are made from has changed.
    pub(super) fn kept_text_preview(&self, key: &PreviewKey) -> Option<Vec<(DVec3, DVec3)>> {
        self.text_cache
            .borrow()
            .preview
            .as_ref()
            .filter(|(kept, _)| kept == key)
            .map(|(_, segments)| segments.clone())
    }

    /// Keeps `segments` as the preview for `key` and counts the build.
    pub(super) fn keep_text_preview(&self, key: PreviewKey, segments: Vec<(DVec3, DVec3)>) {
        let mut cache = self.text_cache.borrow_mut();
        cache.previews_built += 1;
        cache.preview = Some((key, segments));
    }
}
