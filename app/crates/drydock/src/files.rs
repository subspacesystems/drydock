// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Loading, saving and file handling without a window
//! (`docs/specs/m17-split-app-files.md`). The window code keeps the dialogs, the title and
//! the redraw.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use drydock_kernel::select::Entity;

use crate::document::{Document, FileKind, native_path};
use crate::editor::Editor;
use crate::file_dialogs::SaveMode;
use crate::mesh_export::{self, ExportFormat, ExportOptions, StlLayout};
use crate::mesh_import::{self, MeshUnit};
use crate::model_source::{
    entry_for_path, import_component_from, import_meshes_from, local_source_for,
};
use crate::picker::PickRequest;
use crate::recent::RecentFiles;

/// The file name of `path` for messages; the whole path when it has none.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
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
        let (sender, receiver) = mpsc::channel();
        let thread_path = path.clone();
        std::thread::spawn(move || {
            let result = match unit {
                Some(unit) => Document::open_mesh(&thread_path, unit),
                None => Document::open(&thread_path),
            };
            // The receiver is gone if another file was opened meanwhile.
            let _ = sender.send(result);
            done();
        });
        Loading {
            path,
            result: receiver,
        }
    }

    /// The file being read.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `None` while the read runs; then the document or a message for the user.
    pub fn poll(&self) -> Option<Result<Document, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err(format!("{}: loading failed", file_name(&self.path))))
            }
        }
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
        mesh_import::needs_units(path).then(|| UnitsPrompt {
            path: path.to_path_buf(),
            purpose,
            unit,
        })
    }
}

/// The folder a picker starts in: the document's, if it exists, else the current one.
pub fn start_folder(document_path: Option<&Path>) -> PathBuf {
    document_path
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .filter(|dir| dir.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The Save As request for the document at `path`.
pub fn save_model_request(path: &Path) -> PickRequest {
    let dir = start_folder(Some(path));
    let name = native_path(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model.drydock".to_owned());
    PickRequest::save(SaveMode::Model, dir, name)
}

/// The request naming an export of the document at `path`.
pub fn export_request(path: &Path, options: ExportOptions) -> PickRequest {
    let dir = start_folder(Some(path));
    let name = mesh_export::default_export_name(path, options.format, options.layout);
    let mode =
        if options.format == ExportFormat::Stl && options.layout == StlLayout::OneFilePerObject {
            SaveMode::ExportFolder(options)
        } else {
            SaveMode::Export(options)
        };
    PickRequest::save(mode, dir, name)
}

/// The request naming the cut list CSV of the document at `path`.
pub fn csv_request(path: &Path) -> PickRequest {
    let dir = start_folder(Some(path));
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".to_owned());
    PickRequest::save(SaveMode::Csv, dir, format!("{stem}-cut-list.csv"))
}

/// The request naming the cut layout page of the document at `path`.
pub fn cut_layout_request(path: &Path) -> PickRequest {
    let dir = start_folder(Some(path));
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".to_owned());
    PickRequest::save(SaveMode::CutLayout, dir, format!("{stem}-cut-layout.html"))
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
    if document.untitled || document.kind == FileKind::Dae {
        return Ok(Saved::NeedsName);
    }
    let path = document.save()?;
    document.mark_saved_at(state);
    Ok(Saved::Written(path))
}

/// Save under the native form of `path` and mark undo `state` as saved.
pub fn save_as(document: &mut Document, path: &Path, state: u64) -> Result<PathBuf, String> {
    let written = document.save_as(path)?;
    document.mark_saved_at(state);
    Ok(written)
}

/// Write an export; the status line, or why not.
pub fn export(
    document: &Document,
    selection: &[Entity],
    options: &ExportOptions,
    path: &Path,
) -> Result<String, String> {
    let Some(model) = document.kernel.as_ref() else {
        return Err(format!("{}: no model", file_name(&document.path)));
    };
    let report = mesh_export::export(model, selection, options, path)?;
    Ok(mesh_export::status_message(&report, options))
}

/// Write the cut list's CSV; the status line, or why not.
pub fn write_csv(path: &Path, csv: &str) -> Result<String, String> {
    match std::fs::write(path, csv) {
        Ok(()) => Ok(format!("Saved {}", file_name(path))),
        Err(err) => Err(format!("{}: {err}", path.display())),
    }
}

/// Add the file at `path` to the open model as a component and start placing it.
pub fn import_component(
    editor: Option<&mut Editor>,
    document: Option<&mut Document>,
    path: &Path,
) -> Result<(), String> {
    let source = local_source_for(path);
    let entry = entry_for_path(path);
    let (Some(editor), Some(document)) = (editor, document) else {
        return Err(format!("{}: no open model", file_name(path)));
    };
    match document.kernel.as_mut() {
        Some(model) => import_component_from(editor, model, &source, &entry).map(|_| ()),
        None => Err(document
            .kernel_error
            .clone()
            .unwrap_or_else(|| format!("{}: no model", file_name(path)))),
    }
}

/// Add the mesh file at `path`, read in `unit`, to the open model as groups.
pub fn import_meshes(
    editor: Option<&mut Editor>,
    document: Option<&mut Document>,
    path: &Path,
    unit: MeshUnit,
) -> Result<(), String> {
    let source = local_source_for(path);
    let entry = entry_for_path(path);
    let (Some(editor), Some(document)) = (editor, document) else {
        return Err(format!("{}: no open model", file_name(path)));
    };
    match document.kernel.as_mut() {
        Some(model) => import_meshes_from(editor, model, &source, &entry, unit).map(|_| ()),
        None => Err(document
            .kernel_error
            .clone()
            .unwrap_or_else(|| format!("{}: no model", file_name(path)))),
    }
}

/// Add `path` to the recent files and write them to `store`; a failed write is ignored.
pub fn remember_recent(recent: &mut RecentFiles, store: Option<&Path>, path: &Path) {
    recent.add(path);
    if let Some(store) = store {
        let _ = recent.save(store);
    }
}

/// The recent file at `index`, `None` past the end. A file that is gone is dropped from the
/// list and `store`, and gives the message.
pub fn pick_recent(
    recent: &mut RecentFiles,
    store: Option<&Path>,
    index: usize,
) -> Option<Result<PathBuf, String>> {
    let path = recent.paths().get(index)?.clone();
    if path.exists() {
        Some(Ok(path))
    } else {
        recent.remove(&path);
        if let Some(store) = store {
            let _ = recent.save(store);
        }
        Some(Err(format!("Can't find {}", file_name(&path))))
    }
}
