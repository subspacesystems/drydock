// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The real [`Replacer`] for macOS and the texts for what can go wrong. Behaviour:
//! `docs/specs/m18-mac-update.md`. Built on every Unix so that it can be tested there.

use std::io;
use std::path::{Path, PathBuf};

use drydock_update::{InstallError, MacSystemTools, Manifest};

use crate::update_ui::Replacer;

/// What the user reads when the app cannot be replaced.
pub fn message(_error: &InstallError) -> String {
    unimplemented!()
}

/// The running `Drydock.app`, replaced with `drydock-update`'s installer.
pub struct SystemBundle {
    pub tools: MacSystemTools,
    /// The running program (inside the bundle).
    pub exe: PathBuf,
    /// The system's `open` program.
    pub open: PathBuf,
    /// The process that the relaunch waits for (this one).
    pub pid: u32,
}

impl SystemBundle {
    /// The running program with the system's tools.
    pub fn current() -> io::Result<SystemBundle> {
        unimplemented!()
    }
}

impl Replacer for SystemBundle {
    fn check(&self) -> Result<(), String> {
        unimplemented!()
    }

    fn install(&self, _package: &Path, _manifest: &Manifest) -> Result<PathBuf, String> {
        unimplemented!()
    }

    fn relaunch(&self, _app: &Path) -> Result<(), String> {
        unimplemented!()
    }
}
