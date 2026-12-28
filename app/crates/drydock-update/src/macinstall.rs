// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Replaces the running `Drydock.app` with the one in a downloaded `.dmg`. Behaviour:
//! `docs/specs/m18-mac-update-install.md`. Only used on macOS, but built on every Unix so that
//! it can be tested there: everything that needs a Mac goes through [`MacTools`].

use std::io;
use std::path::{Path, PathBuf};

use crate::{FileCheckError, Manifest};

/// Why the app was not replaced. Except after `RestoreFailed`, the installed app is still in
/// its place, unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    /// The program does not run from an `.app` bundle (a development build).
    NotInBundle,
    /// The bundle is on a read-only volume: it runs from the `.dmg`, or macOS runs it from a
    /// temporary read-only copy (app translocation).
    ReadOnlyLocation,
    /// The user may not change this folder (or the app in it).
    NoWriteAccess(PathBuf),
    /// The `.dmg` is not the file the signed manifest describes.
    BadDownload(FileCheckError),
    /// The `.dmg` could not be mounted; the tool's message.
    Mount(String),
    /// The image has no `Drydock.app` folder at its top.
    NoAppInImage,
    /// The new app contains a link that leaves it, or something that is neither a file, a folder
    /// nor a link. The path is relative to the app.
    UnsafeEntry(PathBuf),
    /// The two apps are not signed by the same Apple team; `None` is an app without a team.
    TeamMismatch {
        installed: Option<String>,
        new: Option<String>,
    },
    /// The new app's signature is not valid; the tool's message.
    BadSignature(String),
    /// Any other failure while copying or replacing (disk full, ...).
    Io(io::ErrorKind),
    /// The new app could not be put in place and the old one could not be put back: the old one
    /// is at `kept`.
    RestoreFailed { kept: PathBuf },
}

/// What the installer needs from the system. Tests use a stand-in.
pub trait MacTools {
    /// Mounts `image` read-only on the existing, empty folder `mount_point`.
    fn attach(&self, image: &Path, mount_point: &Path) -> Result<(), String>;

    /// Unmounts what [`MacTools::attach`] mounted.
    fn detach(&self, mount_point: &Path, force: bool) -> Result<(), String>;

    /// The Apple Team ID in the app's signature, if it has one.
    fn team_id(&self, app: &Path) -> Option<String>;

    /// Checks the whole signature of `app`, and that it was made with a certificate Apple issued
    /// to `team`.
    fn verify_signature(&self, app: &Path, team: &str) -> Result<(), String>;

    /// Creates the work folder beside the installed app.
    fn create_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir(path)
    }

    /// Every move of the old and the new app goes through this.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }
}

/// The real tools, by absolute path so that `PATH` cannot redirect them.
#[derive(Clone, Debug)]
pub struct MacSystemTools {
    pub hdiutil: PathBuf,
    pub codesign: PathBuf,
}

impl Default for MacSystemTools {
    fn default() -> MacSystemTools {
        MacSystemTools {
            hdiutil: PathBuf::from("/usr/bin/hdiutil"),
            codesign: PathBuf::from("/usr/bin/codesign"),
        }
    }
}

impl MacTools for MacSystemTools {
    fn attach(&self, _image: &Path, _mount_point: &Path) -> Result<(), String> {
        unimplemented!()
    }

    fn detach(&self, _mount_point: &Path, _force: bool) -> Result<(), String> {
        unimplemented!()
    }

    fn team_id(&self, _app: &Path) -> Option<String> {
        unimplemented!()
    }

    fn verify_signature(&self, _app: &Path, _team: &str) -> Result<(), String> {
        unimplemented!()
    }
}

/// The value of the `TeamIdentifier=` line in what `codesign --display` prints. `None` without
/// such a line, or when the value is not one or more ASCII letters and digits ("not set").
pub fn parse_team_id(_text: &str) -> Option<String> {
    unimplemented!()
}

/// The `.app` bundle that the program `exe` runs from, if it can be replaced where it is.
/// Quick, and leaves nothing behind: ask before offering a download.
pub fn check_location(_tools: &dyn MacTools, _exe: &Path) -> Result<PathBuf, InstallError> {
    unimplemented!()
}

/// Replaces the bundle that `exe` runs from with the `Drydock.app` in the `.dmg` at `image`, and
/// returns the bundle's path. `manifest` must come from [`crate::verify`], which checked its
/// Ed25519 signature; the image is checked against it here. Takes a while: don't call it on the
/// UI thread. The running program goes on; starting the new one is the caller's part.
pub fn install_image(
    _tools: &dyn MacTools,
    _image: &Path,
    _manifest: &Manifest,
    _exe: &Path,
) -> Result<PathBuf, InstallError> {
    unimplemented!()
}
