// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Library textures a model refers to but this computer has no file for: find them in the
//! library cache or download them, off the UI thread (`docs/specs/m14-library-texture-fetch.md`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use drydock_kernel::model::Model;
use eframe::egui;

use crate::library_source::LibrarySource;

/// A library texture to get: the library named by the material's `source` record (`"unknown"`
/// when the material has none), the image's SHA-256 and its file name in the library item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub library: String,
    pub sha256: String,
    pub file: String,
}

/// What a fetch got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fetched {
    /// `(sha256, file)` for every texture now on this computer.
    pub found: Vec<(String, PathBuf)>,
    /// The ids of the libraries that could not be used (not known here, not reachable, or they
    /// sent bytes that were refused), in the order they were first needed.
    pub failed: Vec<String>,
    /// The status-bar note, `None` when `failed` is empty.
    pub note: Option<String>,
}

/// A fetch running on its own thread.
pub struct TextureJob {
    pub receiver: Receiver<Fetched>,
}

/// Every distinct `(library, sha256)` the model needs: materials whose texture has a library
/// blob and no usable local file (empty `path`, or a `path` that is not an existing file), in
/// ascending material id, each once.
pub fn missing_textures(model: &Model) -> Vec<Missing> {
    let _ = model;
    unimplemented!("m14-library-texture-fetch")
}

/// Get every texture in `missing` (blocking; the body of the job's thread).
pub fn fetch_textures(libraries: &[Arc<LibrarySource>], missing: &[Missing]) -> Fetched {
    let _ = (libraries, missing);
    unimplemented!("m14-library-texture-fetch")
}

/// Give every material whose texture has a library blob listed in `found` and no usable local
/// file that file as its `path` (no undo step; the model is not marked changed by the caller).
/// Returns how many materials changed.
pub fn set_texture_files(model: &mut Model, found: &[(String, PathBuf)]) -> usize {
    let _ = (model, found);
    unimplemented!("m14-library-texture-fetch")
}

impl TextureJob {
    /// Run `fetch_textures` on a new thread, then ask for a repaint with
    /// `library_panel::request_library_repaint`.
    pub fn start(
        ctx: &egui::Context,
        libraries: Vec<Arc<LibrarySource>>,
        missing: Vec<Missing>,
    ) -> TextureJob {
        let _ = (ctx, libraries, missing);
        unimplemented!("m14-library-texture-fetch")
    }

    /// `Some` once, when the thread has finished.
    pub fn poll(&mut self) -> Option<Fetched> {
        unimplemented!("m14-library-texture-fetch")
    }
}
