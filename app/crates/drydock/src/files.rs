// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Loading, saving and file handling without a window
//! (`docs/specs/m17-split-app-files.md`). The window code keeps the dialogs, the title and
//! the redraw.

// The worker removes this line with the last `unimplemented!()`.
#![allow(unused_variables, dead_code)]

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use drydock_kernel::select::Entity;

use crate::document::Document;
use crate::editor::Editor;
use crate::mesh_export::ExportOptions;
use crate::mesh_import::MeshUnit;
use crate::picker::PickRequest;
use crate::recent::RecentFiles;

/// The file name of `path` for messages; the whole path when it has none.
pub fn file_name(path: &Path) -> String {
    unimplemented!()
}

/// A file being read on a background thread.
pub struct Loading {
    path: PathBuf,
    result: Receiver<Result<Document, String>>,
}

impl Loading {
    /// Read `path` on a new thread: with `Document::open`, or `Document::open_mesh` when
    /// `unit` is given. `done` runs on that thread after the result has been sent.
    pub fn start(
        path: PathBuf,
        unit: Option<MeshUnit>,
        done: impl FnOnce() + Send + 'static,
    ) -> Loading {
        unimplemented!()
    }

    /// The file being read.
    pub fn path(&self) -> &Path {
        unimplemented!()
    }

    /// `None` while the read runs; then the document or a message for the user.
    pub fn poll(&self) -> Option<Result<Document, String>> {
        unimplemented!()
    }
}

/// What a mesh file waiting for its unit is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitsPurpose {
    Open,
    Import,
}

/// The units choice waiting for a mesh file.
pub struct UnitsPrompt {
    pub path: PathBuf,
    pub purpose: UnitsPurpose,
    pub unit: MeshUnit,
}

impl UnitsPrompt {
    /// The prompt for `path` with `unit` preselected, when the file does not say its unit.
    pub fn needed(path: &Path, purpose: UnitsPurpose, unit: MeshUnit) -> Option<UnitsPrompt> {
        unimplemented!()
    }
}

/// The folder a picker starts in: the document's, if it exists, else the current one.
pub fn start_folder(document_path: Option<&Path>) -> PathBuf {
    unimplemented!()
}

/// The Save As request for the document at `path`.
pub fn save_model_request(path: &Path) -> PickRequest {
    unimplemented!()
}

/// The request naming an export of the document at `path`.
pub fn export_request(path: &Path, options: ExportOptions) -> PickRequest {
    unimplemented!()
}

/// The request naming the cut list CSV of the document at `path`.
pub fn csv_request(path: &Path) -> PickRequest {
    unimplemented!()
}

/// What Save did.
#[derive(Debug, PartialEq)]
pub enum Saved {
    NeedsName,
    Written(PathBuf),
}

/// Save a native document in place and mark undo `state` as saved; a new model or a DAE
/// is left alone and needs a name.
pub fn save(document: &mut Document, state: u64) -> Result<Saved, String> {
    unimplemented!()
}

/// Save under the native form of `path` and mark undo `state` as saved.
pub fn save_as(document: &mut Document, path: &Path, state: u64) -> Result<PathBuf, String> {
    unimplemented!()
}

/// Write an export; the status line, or why not.
pub fn export(
    document: &Document,
    selection: &[Entity],
    options: &ExportOptions,
    path: &Path,
) -> Result<String, String> {
    unimplemented!()
}

/// Write the cut list's CSV; the status line, or why not.
pub fn write_csv(path: &Path, csv: &str) -> Result<String, String> {
    unimplemented!()
}

/// Add the file at `path` to the open model as a component and start placing it.
pub fn import_component(
    editor: Option<&mut Editor>,
    document: Option<&mut Document>,
    path: &Path,
) -> Result<(), String> {
    unimplemented!()
}

/// Add the mesh file at `path`, read in `unit`, to the open model as groups.
pub fn import_meshes(
    editor: Option<&mut Editor>,
    document: Option<&mut Document>,
    path: &Path,
    unit: MeshUnit,
) -> Result<(), String> {
    unimplemented!()
}

/// Add `path` to the recent files and write them to `store`; a failed write is ignored.
pub fn remember_recent(recent: &mut RecentFiles, store: Option<&Path>, path: &Path) {
    unimplemented!()
}

/// The recent file at `index`, `None` past the end. A file that is gone is dropped from the
/// list and `store`, and gives the message.
pub fn pick_recent(
    recent: &mut RecentFiles,
    store: Option<&Path>,
    index: usize,
) -> Option<Result<PathBuf, String>> {
    unimplemented!()
}
