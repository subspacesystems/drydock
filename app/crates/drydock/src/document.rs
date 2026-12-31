// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! An opened model file: a DAE import or a native `.drydock` file (the older `.modeler`
//! extension still opens).
//!
//! Behaviour: `docs/specs/m0-document.md`, extended by `docs/specs/m1-app-native.md`.

use std::path::{Path, PathBuf};

use drydock_dae::{
    FlatScene, RestView, flatten, import_file, kernel_scene, kernel_scene_editing, to_kernel,
};
use drydock_kernel::editpath::EditPath;
use drydock_kernel::format::{self, FileError, ReadErrorKind};
use drydock_kernel::model as km;

/// Numbers for the status bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub triangles: usize,
    pub lines: usize,
    pub materials: usize,
    /// Model size along X, Y, Z in meters (zero for an empty model).
    pub size_m: [f64; 3],
    /// Kernel faces and edges over the root and every definition body (each definition
    /// counted once, however many instances it has). Zero without a kernel model.
    pub faces: usize,
    pub edges: usize,
}

/// What kind of file the document was read from or last saved to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Dae,
    Native,
}

pub struct Document {
    pub path: PathBuf,
    pub kind: FileKind,
    /// The kernel model: the native file's model, or `to_kernel` of the DAE import.
    /// `None` only when a DAE couldn't be converted; `kernel_error` then says why.
    pub kernel: Option<km::Model>,
    pub kernel_error: Option<String>,
    /// What the viewport draws.
    pub scene: FlatScene,
    pub stats: Stats,
    /// True for a new model that has no file yet (`Document::new_empty`) until it is saved.
    pub untitled: bool,
    /// True after `refresh` until the next successful save.
    pub modified: bool,
    /// `UndoStack::state` of the editor's stack when the file was last opened or saved.
    pub saved_state: u64,
}

impl Document {
    /// Open a `.dae`, `.drydock` or `.modeler` file. Safe to call from a background thread.
    /// The error is a one-line message for the user that names the file.
    ///
    /// `.stl` and `.3mf` files go to [`Document::open_mesh`] with millimeters
    /// (`docs/specs/m7-import-ui.md`).
    pub fn open(path: &Path) -> Result<Document, String> {
        if crate::mesh_import::mesh_format(path).is_some() {
            return Document::open_mesh(path, crate::mesh_import::MeshUnit::default());
        }
        if is_native_file(path) {
            let mut model = format::load(path).map_err(|err| file_format_error(path, err))?;
            let folder = path.parent().unwrap_or(Path::new(""));
            map_texture_paths(&mut model, |texture| resolve_texture_path(texture, folder));
            let scene = kernel_scene(&model);
            let stats = stats_from_scene(&scene, Some(&model));
            return Ok(Document {
                path: path.to_path_buf(),
                kind: FileKind::Native,
                kernel: Some(model),
                kernel_error: None,
                scene,
                stats,
                untitled: false,
                modified: false,
                saved_state: 0,
            });
        }

        let model = import_file(path).map_err(|err| file_error(path, err.to_string()))?;
        let mut kernel = match to_kernel(&model) {
            Ok(kernel) => kernel,
            Err(err) => {
                let scene = flatten(&model);
                let message = file_error(path, format!("{err:?}"));
                return Ok(Document {
                    path: path.to_path_buf(),
                    kind: FileKind::Dae,
                    kernel: None,
                    kernel_error: Some(message),
                    stats: stats_from_scene(&scene, None),
                    scene,
                    untitled: false,
                    modified: false,
                    saved_state: 0,
                });
            }
        };
        map_texture_paths(&mut kernel, |texture| {
            resolve_texture_path(texture, Path::new(""))
        });
        let scene = kernel_scene(&kernel);
        let stats = stats_from_scene(&scene, Some(&kernel));
        Ok(Document {
            path: path.to_path_buf(),
            kind: FileKind::Dae,
            kernel: Some(kernel),
            kernel_error: None,
            scene,
            stats,
            untitled: false,
            modified: false,
            saved_state: 0,
        })
    }

    /// Open the STL or 3MF file at `path` (`mesh_import::read_mesh` with `unit`) as a
    /// document of kind `FileKind::Dae` (it is saved under a new `.drydock` name), with the
    /// same fields as an opened DAE file: unmodified, not untitled, scene and stats from the
    /// kernel model. The error is a one-line message that names the file. Safe to call from
    /// a background thread. Behaviour: `docs/specs/m7-import-ui.md`.
    pub fn open_mesh(path: &Path, unit: crate::mesh_import::MeshUnit) -> Result<Document, String> {
        let kernel = crate::mesh_import::read_mesh(path, unit)?;
        let scene = kernel_scene(&kernel);
        let stats = stats_from_scene(&scene, Some(&kernel));
        Ok(Document {
            path: path.to_path_buf(),
            kind: FileKind::Dae,
            kernel: Some(kernel),
            kernel_error: None,
            scene,
            stats,
            untitled: false,
            modified: false,
            saved_state: 0,
        })
    }

    /// A new, empty native model named `untitled.drydock` (not on disk).
    pub fn new_empty() -> Document {
        let mut model = km::Model::new();
        let settings = drydock_kernel::sun::ShadowSettings {
            shadows: true,
            ..Default::default()
        };
        let mut edit = km::ModelEdit::new();
        model
            .set_shadow_settings(settings, &mut edit)
            .expect("default shadow settings are valid");
        Document {
            path: PathBuf::from("untitled.drydock"),
            kind: FileKind::Native,
            kernel: Some(model),
            kernel_error: None,
            scene: FlatScene::default(),
            stats: Stats {
                triangles: 0,
                lines: 0,
                materials: 0,
                size_m: [0.0; 3],
                faces: 0,
                edges: 0,
            },
            untitled: true,
            modified: false,
            saved_state: 0,
        }
    }

    /// Rebuild `scene` and `stats` from `kernel` after an edit and set `modified`.
    /// Does nothing without a kernel model.
    pub fn refresh(&mut self) {
        let Some(kernel) = &self.kernel else {
            return;
        };
        self.scene = kernel_scene(kernel);
        self.stats = stats_from_scene(&self.scene, Some(kernel));
        self.modified = true;
    }

    /// Like `refresh`, but draws the scene for editing inside `path`: the rest of the model
    /// as `rest` says (`drydock_dae::kernel_scene_editing`). At the root path it equals
    /// `refresh`. Behaviour: `docs/specs/m4-app-edit-view.md`.
    pub fn refresh_editing(&mut self, path: &EditPath, rest: RestView) {
        let Some(kernel) = &self.kernel else {
            return;
        };
        let scene = kernel_scene_editing(kernel, path, rest);
        // At the root the editing scene is the whole model, so its stats can come from
        // the scene already built. Inside an instance the drawn scene is partial.
        self.stats = if path.is_root() {
            stats_from_scene(&scene, Some(kernel))
        } else {
            stats_from_scene(&kernel_scene(kernel), Some(kernel))
        };
        self.scene = scene;
        self.modified = true;
    }

    /// Redraw `scene` for editing inside `path` after the open path changed without a
    /// model edit: `stats` and `modified` stay as they are. Behaviour:
    /// `docs/specs/m4-fix-refresh-speed.md`.
    pub fn show_path(&mut self, path: &EditPath, rest: RestView) {
        let Some(kernel) = &self.kernel else {
            return;
        };
        self.scene = kernel_scene_editing(kernel, path, rest);
    }

    /// Record that the file on disk matches the model at undo-stack state `state`
    /// (`UndoStack::state`): sets `saved_state` and clears `modified`.
    pub fn mark_saved_at(&mut self, state: u64) {
        self.saved_state = state;
        self.modified = false;
    }

    /// Set `modified` to whether `state` differs from `saved_state`. The app calls this
    /// after an undo or redo instead of `refresh` setting it blindly.
    pub fn sync_modified(&mut self, state: u64) {
        self.modified = state != self.saved_state;
    }

    /// The window title: "<file name> - Drydock", with a `*` after the name while
    /// the document is modified.
    pub fn title(&self) -> String {
        let star = if self.modified { "*" } else { "" };
        format!("{}{star} - Drydock", file_name(&self.path))
    }

    /// Write the kernel model to `native_path(path)`; on success the document is that
    /// native file. Returns the path written.
    pub fn save_as(&mut self, path: &Path) -> Result<PathBuf, String> {
        let target = native_path(path);
        let Some(kernel) = &self.kernel else {
            return Err(file_error(&self.path, "nothing to save".to_owned()));
        };
        let folder = target.parent().unwrap_or(Path::new(""));
        let model = model_for_file(kernel, folder);
        format::save(&model, &target).map_err(|err| file_format_error(&target, err))?;
        self.path = target.clone();
        self.kind = FileKind::Native;
        self.untitled = false;
        self.modified = false;
        Ok(target)
    }

    /// Write the kernel model back to the open native file. Returns the path written.
    pub fn save(&mut self) -> Result<PathBuf, String> {
        if self.untitled {
            return Err(file_error(
                &self.path,
                "is a new model with no file; use Save As".to_owned(),
            ));
        }
        if self.kind == FileKind::Dae {
            return Err(file_error(
                &self.path,
                "not a native file; use Save As".to_owned(),
            ));
        }
        let Some(kernel) = &self.kernel else {
            return Err(file_error(&self.path, "nothing to save".to_owned()));
        };
        let path = self.path.clone();
        let folder = path.parent().unwrap_or(Path::new(""));
        let model = model_for_file(kernel, folder);
        format::save(&model, &path).map_err(|err| file_format_error(&path, err))?;
        self.untitled = false;
        self.modified = false;
        Ok(path)
    }
}

fn model_for_file(kernel: &km::Model, dir: &Path) -> km::Model {
    let mut model = kernel.clone();
    map_texture_paths(&mut model, |texture| texture_path_for_file(texture, dir));
    model
}

fn map_texture_paths(model: &mut km::Model, map: impl Fn(&str) -> String) {
    let updates: Vec<_> = model
        .materials()
        .filter_map(|(id, material)| {
            let texture = material.texture.as_ref()?;
            let path = texture.local_file()?;
            let mut to = material.clone();
            to.texture.as_mut().unwrap().path = map(path);
            Some((id, material.clone(), to))
        })
        .collect();
    for (id, from, to) in updates {
        let _ = model.apply(&km::ModelRecord::SetMaterial { id, from, to });
    }
}

fn stats_from_scene(scene: &FlatScene, kernel: Option<&km::Model>) -> Stats {
    let size_m = match scene.bounds {
        Some(bounds) => [
            (bounds.max[0] - bounds.min[0]) as f64,
            (bounds.max[1] - bounds.min[1]) as f64,
            (bounds.max[2] - bounds.min[2]) as f64,
        ],
        None => [0.0, 0.0, 0.0],
    };
    let (faces, edges) = match kernel {
        Some(model) => {
            let mut faces = model.root().geometry().face_count();
            let mut edges = model.root().geometry().edge_count();
            let mut seen = std::collections::BTreeSet::new();
            let mut pending: Vec<_> = model
                .visible_instances(km::BodyId::Root)
                .map(|(_, instance)| instance.definition)
                .collect();
            while let Some(id) = pending.pop() {
                if !seen.insert(id) {
                    continue;
                }
                let Some(body) = model.body(km::BodyId::Definition(id)) else {
                    continue;
                };
                faces += body.geometry().face_count();
                edges += body.geometry().edge_count();
                pending.extend(
                    model
                        .visible_instances(km::BodyId::Definition(id))
                        .map(|(_, instance)| instance.definition),
                );
            }
            (faces, edges)
        }
        None => (0, 0),
    };
    Stats {
        triangles: scene.triangle_count(),
        lines: scene.line_count(),
        materials: scene.materials.len(),
        size_m,
        faces,
        edges,
    }
}

/// The extension of native files Drydock writes (`docs/specs/m8-rename-extension.md`).
pub const NATIVE_EXTENSION: &str = "drydock";

/// Extensions the Open dialog lists, in this order: the native `drydock`, the older native
/// `modeler` (still read), then the import formats.
pub const OPEN_EXTENSIONS: [&str; 5] = ["dae", "drydock", "modeler", "stl", "3mf"];

/// True when `path` has a native extension (`drydock` or `modeler`, any case).
pub fn is_native_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("drydock") || ext.eq_ignore_ascii_case("modeler")
    })
}

/// True when the Open dialog should list `path`: its extension is one of
/// [`OPEN_EXTENSIONS`], any case.
pub fn is_openable_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        OPEN_EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

/// The native file name for a save target: a native extension (either) kept, `.dae` replaced
/// by `.drydock`, anything else gets `.drydock` appended.
pub fn native_path(path: &Path) -> PathBuf {
    match path.extension() {
        Some(ext) if ext.eq_ignore_ascii_case("drydock") || ext.eq_ignore_ascii_case("modeler") => {
            path.to_path_buf()
        }
        Some(ext) if ext.eq_ignore_ascii_case("dae") => path.with_extension(NATIVE_EXTENSION),
        _ => match path.file_name() {
            Some(name) => {
                let mut name = name.to_os_string();
                name.push(".");
                name.push(NATIVE_EXTENSION);
                path.with_file_name(name)
            }
            None => path.to_path_buf(),
        },
    }
}

/// A texture path as the document keeps it in memory: `texture` as is when it is absolute,
/// else joined onto `dir` (the folder of the file it was read from), as one string.
pub fn resolve_texture_path(texture: &str, dir: &Path) -> String {
    let joined = if Path::new(texture).is_absolute() {
        PathBuf::from(texture)
    } else {
        dir.join(texture)
    };
    collapse_path(&joined).to_string_lossy().into_owned()
}

/// `path` with `.` removed and `a/..` pairs cancelled, textually (nothing touches the disk
/// and a relative path stays relative).
fn collapse_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                let normal = matches!(
                    out.components().next_back(),
                    Some(std::path::Component::Normal(_))
                );
                if normal {
                    out.pop();
                } else if !out.has_root() {
                    out.push(part.as_os_str());
                }
            }
            _ => out.push(part.as_os_str()),
        }
    }
    out
}

/// The text to write for an in-memory texture path in a model file saved into `dir`: the
/// path from `dir` to the image, with `/` separators and no `.` or `..` that cancel out,
/// or the absolute path when the two have no common root. Both are made absolute first
/// (relative ones against the current directory); nothing touches the disk.
pub fn texture_path_for_file(texture: &str, dir: &Path) -> String {
    let to = normalize_path(Path::new(texture));
    let from = normalize_path(dir);
    let from_parts: Vec<_> = from.components().collect();
    let to_parts: Vec<_> = to.components().collect();
    let common = from_parts
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count();
    if common == 0 {
        return to.to_string_lossy().replace('\\', "/");
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..from_parts.len() {
        parts.push("..".to_owned());
    }
    for part in &to_parts[common..] {
        match part {
            std::path::Component::Normal(value) => {
                parts.push(value.to_string_lossy().into_owned());
            }
            std::path::Component::ParentDir => parts.push("..".to_owned()),
            std::path::Component::CurDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}

fn normalize_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for part in absolute.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                let normal = matches!(
                    out.components().next_back(),
                    Some(std::path::Component::Normal(_))
                );
                if normal {
                    out.pop();
                } else if !out.has_root() {
                    out.push(part.as_os_str());
                }
            }
            _ => out.push(part.as_os_str()),
        }
    }
    out
}

/// Status bar text for a size, e.g. "4.115 x 6.706 x 2.438 m".
pub fn format_size(size_m: [f64; 3]) -> String {
    format!("{:.3} x {:.3} x {:.3} m", size_m[0], size_m[1], size_m[2])
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn file_error(path: &Path, reason: String) -> String {
    let reason = reason.replace(['\r', '\n'], " ");
    format!("{}: {reason}", file_name(path))
}

fn file_format_error(path: &Path, error: FileError) -> String {
    let reason = match error {
        FileError::Io { message, .. } => message,
        FileError::NotUtf8 => "not valid UTF-8 text".to_owned(),
        FileError::Read(read) => format!(
            "line {}: {}",
            read.line,
            match read.kind {
                ReadErrorKind::NotAModelFile => "not a Drydock model file".to_owned(),
                ReadErrorKind::UnsupportedVersion(version) => {
                    format!("unsupported format version {version}")
                }
                ReadErrorKind::UnknownRecord => "unknown record".to_owned(),
                ReadErrorKind::BadField => "bad field".to_owned(),
                ReadErrorKind::NoBody => "record outside a body".to_owned(),
                ReadErrorKind::DuplicateBody => "duplicate body".to_owned(),
                ReadErrorKind::Rejected(err) => format!("the model rejected the record ({err:?})"),
                ReadErrorKind::MissingEnd => "missing end record".to_owned(),
                ReadErrorKind::TrailingData => "data after end".to_owned(),
            }
        ),
        FileError::Write(_) => "the model cannot be written".to_owned(),
    };
    file_error(path, reason)
}
