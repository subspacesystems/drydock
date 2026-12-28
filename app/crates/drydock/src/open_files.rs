// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Files the system asks the running program to open (`docs/specs/m18-mac-open-files.md`).
//!
//! macOS hands a double-clicked file to the program as an event, before the window exists or at
//! any time after. This is the queue between that event and the app: it keeps the file until no
//! question is open, and says when to bring the window forward and when to open. Nothing here
//! depends on the platform.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the app has to do now for a waiting file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Bring the main window forward and un-minimize it.
    Raise,
    /// Open this file as File > Open does, unsaved-changes question included.
    Open(PathBuf),
}

#[derive(Clone, Copy, Debug, Default)]
enum Phase {
    #[default]
    Raise,
    Open,
}

#[derive(Debug, Default)]
struct Queue {
    waiting: Option<PathBuf>,
    phase: Phase,
}

/// The file waiting to be opened. Clones share the same queue: the system's event handler keeps
/// one and the app another.
#[derive(Clone, Debug, Default)]
pub struct OpenFiles {
    queue: Arc<Mutex<Queue>>,
}

impl OpenFiles {
    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Take one request from the system. Its first non-empty path waits, in place of any file
    /// still waiting; the others are not opened, as with dropped files. A request without a
    /// usable path changes nothing.
    pub fn add(&self, paths: Vec<PathBuf>) {
        let Some(path) = paths.into_iter().find(|path| !path.as_os_str().is_empty()) else {
            return;
        };
        let mut queue = self.lock();
        queue.waiting = Some(path);
        queue.phase = Phase::Raise;
    }

    /// True while a file is waiting.
    pub fn is_waiting(&self) -> bool {
        self.lock().waiting.is_some()
    }

    /// The next step, asked once per frame. `busy`: a question, dialog or load is in progress.
    /// `current`: the open document's file, `None` for a document without one.
    ///
    /// A waiting file gives [`Step::Raise`], then [`Step::Open`] on a later call. While `busy`
    /// it keeps waiting, and starts again with `Raise`. A file that is already open
    /// ([`same_file`]) gives only `Raise`.
    pub fn next(&self, busy: bool, current: Option<&Path>) -> Option<Step> {
        let mut queue = self.lock();
        let path = queue.waiting.as_ref()?;
        let already_open = current.is_some_and(|current| same_file(path, current));
        if busy {
            queue.phase = Phase::Raise;
            return None;
        }
        if already_open {
            queue.waiting = None;
            queue.phase = Phase::Raise;
            return Some(Step::Raise);
        }
        match queue.phase {
            Phase::Raise => {
                queue.phase = Phase::Open;
                Some(Step::Raise)
            }
            Phase::Open => {
                let path = queue.waiting.take()?;
                queue.phase = Phase::Raise;
                Some(Step::Open(path))
            }
        }
    }
}

/// Whether two paths name the same file: equal, or equal once links and `..` are resolved. A
/// path that can't be resolved only matches an equal one.
pub fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
