// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Replaces the running `Drydock.app` with the one in a downloaded `.dmg`. Behaviour:
//! `docs/specs/m18-mac-update-install.md`. Only used on macOS, but built on every Unix so that
//! it can be tested there: everything that needs a Mac goes through [`MacTools`].

use std::ffi::OsStr;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::{FileCheckError, Manifest, verify_file_sha256};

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
    fn attach(&self, image: &Path, mount_point: &Path) -> Result<(), String> {
        run(
            &self.hdiutil,
            &[
                OsStr::new("attach"),
                OsStr::new("-readonly"),
                OsStr::new("-nobrowse"),
                OsStr::new("-noautoopen"),
                OsStr::new("-mountpoint"),
                mount_point.as_os_str(),
                image.as_os_str(),
            ],
        )
        .map(|_| ())
    }

    fn detach(&self, mount_point: &Path, force: bool) -> Result<(), String> {
        let mut args = vec![OsStr::new("detach"), mount_point.as_os_str()];
        if force {
            args.push(OsStr::new("-force"));
        }
        run(&self.hdiutil, &args).map(|_| ())
    }

    fn team_id(&self, app: &Path) -> Option<String> {
        let output = run(
            &self.codesign,
            &[
                OsStr::new("--display"),
                OsStr::new("--verbose=4"),
                app.as_os_str(),
            ],
        )
        .ok()?;
        parse_team_id(&String::from_utf8_lossy(&output.stderr))
    }

    fn verify_signature(&self, app: &Path, team: &str) -> Result<(), String> {
        let requirement =
            format!("=anchor apple generic and certificate leaf[subject.OU] = \"{team}\"");
        run(
            &self.codesign,
            &[
                OsStr::new("--verify"),
                OsStr::new("--deep"),
                OsStr::new("--strict"),
                OsStr::new("-R"),
                OsStr::new(&requirement),
                app.as_os_str(),
            ],
        )
        .map(|_| ())
    }
}

fn run(program: &Path, args: &[&OsStr]) -> Result<Output, String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{}: {error}", program.display()))?;
    if output.status.success() {
        return Ok(output);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stderr.trim();
    if message.is_empty() {
        Err(format!("{} failed: {}", program.display(), output.status))
    } else {
        Err(message.to_string())
    }
}

/// The value of the `TeamIdentifier=` line in what `codesign --display` prints. `None` without
/// such a line, or when the value is not one or more ASCII letters and digits ("not set").
pub fn parse_team_id(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("TeamIdentifier="))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .map(str::to_string)
}

/// The `.app` bundle that the program `exe` runs from, if it can be replaced where it is.
/// Quick, and leaves nothing behind: ask before offering a download.
pub fn check_location(tools: &dyn MacTools, exe: &Path) -> Result<PathBuf, InstallError> {
    let exe = fs::canonicalize(exe).map_err(|error| InstallError::Io(error.kind()))?;
    let app = bundle_path(&exe).ok_or(InstallError::NotInBundle)?;
    if exe
        .components()
        .any(|component| component.as_os_str() == "AppTranslocation")
    {
        return Err(InstallError::ReadOnlyLocation);
    }
    let folder = app.parent().ok_or(InstallError::NotInBundle)?;
    let work = create_work_folder(tools, folder)?;
    let _ = fs::remove_dir(&work);
    Ok(app)
}

fn bundle_path(exe: &Path) -> Option<PathBuf> {
    exe.file_name()?;
    let macos = exe.parent()?;
    if macos.file_name()? != "MacOS" {
        return None;
    }
    let contents = macos.parent()?;
    if contents.file_name()? != "Contents" {
        return None;
    }
    let app = contents.parent()?;
    if app.extension() != Some(OsStr::new("app")) {
        return None;
    }
    Some(app.to_path_buf())
}

fn map_write_error(error: io::Error, folder: &Path) -> InstallError {
    match error.kind() {
        io::ErrorKind::ReadOnlyFilesystem => InstallError::ReadOnlyLocation,
        io::ErrorKind::PermissionDenied => InstallError::NoWriteAccess(folder.to_path_buf()),
        kind => InstallError::Io(kind),
    }
}

fn create_work_folder(tools: &dyn MacTools, folder: &Path) -> Result<PathBuf, InstallError> {
    let mut number = 0u64;
    loop {
        let path = folder.join(format!(".drydock-update-{}-{}", std::process::id(), number));
        match tools.create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(map_write_error(error, folder)),
        }
    }
}

/// Replaces the bundle that `exe` runs from with the `Drydock.app` in the `.dmg` at `image`, and
/// returns the bundle's path. `manifest` must come from [`crate::verify`], which checked its
/// Ed25519 signature; the image is checked against it here. Takes a while: don't call it on the
/// UI thread. The running program goes on; starting the new one is the caller's part.
pub fn install_image(
    tools: &dyn MacTools,
    image: &Path,
    manifest: &Manifest,
    exe: &Path,
) -> Result<PathBuf, InstallError> {
    let app = check_location(tools, exe)?;
    let folder = app.parent().ok_or(InstallError::NotInBundle)?;
    verify_file_sha256(image, &manifest.sha256, manifest.size)
        .map_err(InstallError::BadDownload)?;

    let Some(installed_team) = tools.team_id(&app) else {
        return Err(InstallError::TeamMismatch {
            installed: None,
            new: None,
        });
    };

    let work_path = create_work_folder(tools, folder)?;
    let mut work = WorkFolder::new(work_path);
    let name = app.file_name().ok_or(InstallError::NotInBundle)?;
    let copy = work.path.join(name);

    {
        let mount = MountGuard::mount(tools, image)?;
        let image_app = mount.mount_point.join("Drydock.app");
        let metadata = match fs::symlink_metadata(&image_app) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(InstallError::NoAppInImage);
            }
            Err(error) => return Err(InstallError::Io(error.kind())),
        };
        if !metadata.file_type().is_dir() {
            return Err(InstallError::NoAppInImage);
        }
        copy_app(&image_app, &copy)?;
    }

    let new_team = tools.team_id(&copy);
    if new_team.as_deref() != Some(installed_team.as_str()) {
        return Err(InstallError::TeamMismatch {
            installed: Some(installed_team),
            new: new_team,
        });
    }
    tools
        .verify_signature(&copy, &installed_team)
        .map_err(InstallError::BadSignature)?;

    let old_dir = work.path.join("old");
    fs::create_dir(&old_dir).map_err(|error| InstallError::Io(error.kind()))?;
    let old = old_dir.join(name);
    tools
        .rename(&app, &old)
        .map_err(|error| map_write_error(error, folder))?;
    if let Err(error) = tools.rename(&copy, &app) {
        let mapped = map_write_error(error, folder);
        if tools.rename(&old, &app).is_err() {
            work.keep = true;
            return Err(InstallError::RestoreFailed { kept: old });
        }
        return Err(mapped);
    }
    Ok(app)
}

struct WorkFolder {
    path: PathBuf,
    keep: bool,
}

impl WorkFolder {
    fn new(path: PathBuf) -> WorkFolder {
        WorkFolder { path, keep: false }
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

struct MountGuard<'a> {
    tools: &'a dyn MacTools,
    mount_point: PathBuf,
    attached: bool,
}

impl<'a> MountGuard<'a> {
    fn mount(tools: &'a dyn MacTools, image: &Path) -> Result<MountGuard<'a>, InstallError> {
        let mount_point = create_mount_point()?;
        let mut guard = MountGuard {
            tools,
            mount_point,
            attached: false,
        };
        match tools.attach(image, &guard.mount_point) {
            Ok(()) => {
                guard.attached = true;
                Ok(guard)
            }
            Err(message) => Err(InstallError::Mount(message)),
        }
    }
}

impl Drop for MountGuard<'_> {
    fn drop(&mut self) {
        if self.attached && self.tools.detach(&self.mount_point, false).is_err() {
            let _ = self.tools.detach(&self.mount_point, true);
        }
        let _ = fs::remove_dir(&self.mount_point);
    }
}

fn create_mount_point() -> Result<PathBuf, InstallError> {
    let mut number = 0u64;
    loop {
        let path = std::env::temp_dir().join(format!(
            ".drydock-update-mount-{}-{}",
            std::process::id(),
            number
        ));
        let mut builder = DirBuilder::new();
        builder.mode(0o700);
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(InstallError::Io(error.kind())),
        }
    }
}

fn copy_app(src_root: &Path, dst_root: &Path) -> Result<(), InstallError> {
    let canonical_root =
        fs::canonicalize(src_root).map_err(|error| InstallError::Io(error.kind()))?;
    copy_folder(src_root, dst_root, Path::new(""), &canonical_root)
}

fn copy_folder(
    src: &Path,
    dst: &Path,
    relative: &Path,
    canonical_root: &Path,
) -> Result<(), InstallError> {
    let metadata = fs::symlink_metadata(src).map_err(|error| InstallError::Io(error.kind()))?;
    fs::create_dir(dst).map_err(|error| InstallError::Io(error.kind()))?;
    let entries = fs::read_dir(src).map_err(|error| InstallError::Io(error.kind()))?;
    for entry in entries {
        let entry = entry.map_err(|error| InstallError::Io(error.kind()))?;
        let name = entry.file_name();
        let rel = relative.join(&name);
        copy_entry(&entry.path(), &dst.join(&name), &rel, canonical_root)?;
    }
    let mode = metadata.permissions().mode() & 0o777 | 0o700;
    fs::set_permissions(dst, fs::Permissions::from_mode(mode))
        .map_err(|error| InstallError::Io(error.kind()))?;
    Ok(())
}

fn copy_entry(
    src: &Path,
    dst: &Path,
    relative: &Path,
    canonical_root: &Path,
) -> Result<(), InstallError> {
    let metadata = fs::symlink_metadata(src).map_err(|error| InstallError::Io(error.kind()))?;
    let file_type = metadata.file_type();
    if file_type.is_dir() {
        copy_folder(src, dst, relative, canonical_root)
    } else if file_type.is_file() {
        fs::copy(src, dst).map_err(|error| InstallError::Io(error.kind()))?;
        Ok(())
    } else if file_type.is_symlink() {
        let target = fs::read_link(src).map_err(|error| InstallError::Io(error.kind()))?;
        if target.is_absolute() {
            return Err(InstallError::UnsafeEntry(relative.to_path_buf()));
        }
        match fs::canonicalize(src) {
            Ok(resolved) if resolved.starts_with(canonical_root) => {}
            _ => return Err(InstallError::UnsafeEntry(relative.to_path_buf())),
        }
        symlink(target, dst).map_err(|error| InstallError::Io(error.kind()))?;
        Ok(())
    } else {
        Err(InstallError::UnsafeEntry(relative.to_path_buf()))
    }
}
