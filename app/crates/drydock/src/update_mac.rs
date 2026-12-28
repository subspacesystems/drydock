// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The real [`Replacer`] for macOS and the texts for what can go wrong. Behaviour:
//! `docs/specs/m18-mac-update.md`. Built on every Unix so that it can be tested there.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use drydock_update::{InstallError, MacSystemTools, Manifest, check_location, install_image};

use crate::update_ui::Replacer;

/// What the user reads when the app cannot be replaced.
pub fn message(error: &InstallError) -> String {
    match error {
        InstallError::NotInBundle => {
            "This copy of Drydock is not running from Drydock.app, so it can't update itself."
                .to_owned()
        }
        InstallError::ReadOnlyLocation => {
            "Drydock can't update itself here. Drag it to the Applications folder and open it from there."
                .to_owned()
        }
        InstallError::NoWriteAccess(dir) => format!(
            "You don't have permission to change {}, so Drydock can't update itself. Download the new version and install it by hand.",
            dir.display()
        ),
        InstallError::BadDownload(_) => {
            "The downloaded update is damaged. It was not installed.".to_owned()
        }
        InstallError::Mount(text) => {
            format!("The downloaded update could not be opened: {text}")
        }
        InstallError::NoAppInImage | InstallError::UnsafeEntry(_) => {
            "The downloaded file is not a Drydock update. It was not installed.".to_owned()
        }
        InstallError::TeamMismatch {
            installed: None, ..
        } => {
            "This copy of Drydock is not signed, so it can't update itself. Download the new version and install it by hand."
                .to_owned()
        }
        InstallError::TeamMismatch { .. } => {
            "The update is not signed by the same developer as this copy of Drydock. It was not installed."
                .to_owned()
        }
        InstallError::BadSignature(_) => {
            "The update's signature is not valid. It was not installed.".to_owned()
        }
        InstallError::Io(kind) => {
            format!("The update could not be installed: {}", io::Error::from(*kind))
        }
        InstallError::RestoreFailed { kept } => format!(
            "The update failed and Drydock could not be put back. Your previous version is at {}: move it back before you quit.",
            kept.display()
        ),
    }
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
        Ok(SystemBundle {
            tools: MacSystemTools::default(),
            exe: std::env::current_exe()?,
            open: PathBuf::from("/usr/bin/open"),
            pid: std::process::id(),
        })
    }
}

impl Replacer for SystemBundle {
    fn check(&self) -> Result<(), String> {
        check_location(&self.tools, &self.exe)
            .map(|_| ())
            .map_err(|error| message(&error))
    }

    fn install(&self, package: &Path, manifest: &Manifest) -> Result<PathBuf, String> {
        install_image(&self.tools, package, manifest, &self.exe).map_err(|error| message(&error))
    }

    fn relaunch(&self, app: &Path) -> Result<(), String> {
        let script = "while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done\n\"$2\" -n \"$3\"\n";
        Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .arg("drydock-relaunch")
            .arg(self.pid.to_string())
            .arg(&self.open)
            .arg(app)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}
