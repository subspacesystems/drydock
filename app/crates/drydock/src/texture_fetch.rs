// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Library textures a model refers to but this computer has no file for: find them in the
//! library cache or download them, off the UI thread (`docs/specs/m14-library-texture-fetch.md`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use drydock_kernel::meta::SourceTarget;
use drydock_kernel::model::{Model, ModelRecord};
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
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (id, material) in model.materials() {
        let Some(texture) = &material.texture else {
            continue;
        };
        let Some(blob) = &texture.blob else {
            continue;
        };
        if usable_file(&texture.path) {
            continue;
        }
        let library = model
            .source(SourceTarget::Material(id))
            .map(|source| source.library.clone())
            .unwrap_or_else(|| "unknown".to_string());
        if seen.insert((library.clone(), blob.sha256.clone())) {
            out.push(Missing {
                library,
                sha256: blob.sha256.clone(),
                file: blob.file.clone(),
            });
        }
    }
    out
}

fn usable_file(path: &str) -> bool {
    !path.is_empty() && Path::new(path).is_file()
}

/// Get every texture in `missing` (blocking; the body of the job's thread).
pub fn fetch_textures(libraries: &[Arc<LibrarySource>], missing: &[Missing]) -> Fetched {
    let mut found = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for item in missing {
        let result = match libraries
            .iter()
            .find(|source| source.library() == item.library)
        {
            Some(source) => source.fetch_texture(&item.sha256, &item.file),
            None => Err("Library: not known on this computer".to_string()),
        };
        match result {
            Ok(path) => found.push((item.sha256.clone(), path)),
            Err(_) => {
                if !failed.contains(&item.library) {
                    failed.push(item.library.clone());
                }
            }
        }
    }
    let note = (!failed.is_empty()).then(|| {
        let list: Vec<String> = failed
            .iter()
            .map(|library| format!("{library} not reachable"))
            .collect();
        format!(
            "Some library textures could not be loaded: {}",
            list.join(", ")
        )
    });
    Fetched {
        found,
        failed,
        note,
    }
}

/// Give every material whose texture has a library blob listed in `found` and no usable local
/// file that file as its `path` (no undo step; the model is not marked changed by the caller).
/// Returns how many materials changed.
pub fn set_texture_files(model: &mut Model, found: &[(String, PathBuf)]) -> usize {
    let updates: Vec<_> = model
        .materials()
        .filter_map(|(id, material)| {
            let texture = material.texture.as_ref()?;
            let blob = texture.blob.as_ref()?;
            if usable_file(&texture.path) {
                return None;
            }
            let (_, path) = found.iter().find(|(sha, _)| *sha == blob.sha256)?;
            let mut to = material.clone();
            to.texture.as_mut()?.path = path.to_string_lossy().into_owned();
            Some((id, material.clone(), to))
        })
        .collect();
    let count = updates.len();
    for (id, from, to) in updates {
        let _ = model.apply(&ModelRecord::SetMaterial { id, from, to });
    }
    count
}

impl TextureJob {
    /// Run `fetch_textures` on a new thread, then ask for a repaint with
    /// `library_panel::request_library_repaint`.
    pub fn start(
        ctx: &egui::Context,
        libraries: Vec<Arc<LibrarySource>>,
        missing: Vec<Missing>,
    ) -> TextureJob {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let fetched = fetch_textures(&libraries, &missing);
            let _ = sender.send(fetched);
            crate::library_panel::request_library_repaint(&ctx);
        });
        TextureJob { receiver }
    }

    /// `Some` once, when the thread has finished.
    pub fn poll(&mut self) -> Option<Fetched> {
        self.receiver.try_recv().ok()
    }
}
