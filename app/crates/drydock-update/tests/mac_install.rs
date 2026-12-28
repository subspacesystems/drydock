// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `m18-mac-update-install`: replacing the running `Drydock.app` with the
//! one in a downloaded `.dmg`. `Fake` stands in for `hdiutil` and `codesign`: "mounting" moves a
//! prepared folder's content to the mount point, and an app's team is the text of its
//! `Contents/team` file. The real tools' command lines are checked with stub scripts.
#![cfg(unix)]

use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use drydock_update::{
    FileCheckError, InstallError, MacSystemTools, MacTools, Manifest, Version, check_location,
    install_image, parse_team_id,
};
use sha2::{Digest, Sha256};

const TEAM: &str = "AB12CD34EF";
const OTHER_TEAM: &str = "ZZ99YY88XX";
const IMAGE: &[u8] = b"pretend disk image";

/// A folder of its own for each test, removed at the end.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mac install {}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // The temporary folder is behind a link on macOS.
        Temp(fs::canonicalize(dir).unwrap())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str, mode: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// An app bundle whose files say `version`. `team` empty: signed without a team.
fn make_app(app: &Path, version: &str, team: &str) {
    write(&app.join("Contents/MacOS/drydock"), version, 0o755);
    write(&app.join("Contents/Info.plist"), version, 0o644);
    write(&app.join("Contents/team"), team, 0o644);
    write(
        &app.join(format!("Contents/Resources/only-in-{version}.txt")),
        version,
        0o644,
    );
}

/// An installed app, a downloaded image and what the image holds.
struct Rig {
    temp: Temp,
    app: PathBuf,
    image: PathBuf,
    manifest: Manifest,
}

impl Rig {
    fn new() -> Rig {
        Rig::named("Drydock.app")
    }

    fn named(name: &str) -> Rig {
        let temp = Temp::new();
        let app = temp.0.join("Applications").join(name);
        make_app(&app, "old", TEAM);
        make_app(&temp.0.join("image/Drydock.app"), "new", TEAM);
        symlink("/Applications", temp.0.join("image/Applications")).unwrap();
        let image = temp.0.join("downloads/new version.dmg");
        write(&image, std::str::from_utf8(IMAGE).unwrap(), 0o644);
        let manifest = Manifest {
            version: Version::parse("2.0.0").unwrap(),
            notes_url: "https://example.invalid/notes".to_string(),
            installer_url: "https://example.invalid/drydock.dmg".to_string(),
            size: IMAGE.len() as u64,
            sha256: Sha256::digest(IMAGE).into(),
        };
        Rig {
            temp,
            app,
            image,
            manifest,
        }
    }

    fn folder(&self) -> &Path {
        self.app.parent().unwrap()
    }

    fn exe(&self) -> PathBuf {
        self.app.join("Contents/MacOS/drydock")
    }

    /// The app inside the image.
    fn new_app(&self) -> PathBuf {
        self.temp.0.join("image/Drydock.app")
    }

    fn tools(&self) -> Fake {
        Fake {
            content: self.temp.0.join("image"),
            ..Fake::default()
        }
    }

    fn install(&self, tools: &Fake) -> Result<PathBuf, InstallError> {
        install_image(tools, &self.image, &self.manifest, &self.exe())
    }

    /// The installed app is the old one, complete, and nothing else is in its folder.
    #[track_caller]
    fn assert_untouched(&self) {
        self.assert_installed("old");
    }

    #[track_caller]
    fn assert_installed(&self, version: &str) {
        let name = self.app.file_name().unwrap().to_str().unwrap();
        assert_eq!(names(self.folder()), [name]);
        assert_eq!(fs::read_to_string(self.exe()).unwrap(), version);
        assert_eq!(mode(&self.exe()), 0o755);
        assert_eq!(
            names(&self.app.join("Contents")),
            ["Info.plist", "MacOS", "Resources", "team"]
        );
        assert!(
            self.app
                .join(format!("Contents/Resources/only-in-{version}.txt"))
                .is_file()
        );
    }

    /// Installs, expects `error`, the old app in place and the image unmounted.
    #[track_caller]
    fn refused(&self, tools: &Fake, error: InstallError) {
        assert_eq!(self.install(tools), Err(error));
        self.assert_untouched();
        tools.assert_unmounted();
    }
}

#[derive(Default)]
struct Fake {
    /// What the image holds.
    content: PathBuf,
    /// The tools' calls in order: "attach", "detach", "detach force", "team", "verify".
    calls: Mutex<Vec<String>>,
    /// The mount points and the apps whose signature was verified.
    mounts: Mutex<Vec<PathBuf>>,
    verified: Mutex<Vec<PathBuf>>,
    renames: AtomicUsize,
    attach_error: Option<&'static str>,
    /// How many `detach` calls fail.
    detach_failures: usize,
    detaches: AtomicUsize,
    signature_error: Option<&'static str>,
    create_dir_error: Option<io::ErrorKind>,
    /// (number of the `rename` call counted from 1, its error)
    rename_errors: Vec<(usize, io::ErrorKind)>,
}

impl Fake {
    fn log(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_string());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    #[track_caller]
    fn assert_unmounted(&self) {
        for mount in self.mounts.lock().unwrap().iter() {
            assert!(!mount.exists(), "{} is left", mount.display());
        }
    }
}

impl MacTools for Fake {
    fn attach(&self, _image: &Path, mount_point: &Path) -> Result<(), String> {
        self.log("attach");
        self.mounts.lock().unwrap().push(mount_point.to_path_buf());
        assert!(names(mount_point).is_empty(), "the mount point is empty");
        if let Some(message) = self.attach_error {
            return Err(message.to_string());
        }
        for name in names(&self.content) {
            fs::rename(self.content.join(&name), mount_point.join(&name)).unwrap();
        }
        Ok(())
    }

    fn detach(&self, mount_point: &Path, force: bool) -> Result<(), String> {
        self.log(if force { "detach force" } else { "detach" });
        assert_eq!(self.mounts.lock().unwrap().last().unwrap(), mount_point);
        if self.detaches.fetch_add(1, Ordering::Relaxed) < self.detach_failures {
            return Err("Resource busy".to_string());
        }
        for name in names(mount_point) {
            fs::rename(mount_point.join(&name), self.content.join(&name)).unwrap();
        }
        Ok(())
    }

    fn team_id(&self, app: &Path) -> Option<String> {
        self.log("team");
        let team = fs::read_to_string(app.join("Contents/team")).unwrap();
        (!team.is_empty()).then_some(team)
    }

    fn verify_signature(&self, app: &Path, team: &str) -> Result<(), String> {
        self.log("verify");
        assert_eq!(team, TEAM);
        self.verified.lock().unwrap().push(app.to_path_buf());
        self.signature_error.map_or(Ok(()), |m| Err(m.to_string()))
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        match self.create_dir_error {
            Some(kind) => Err(kind.into()),
            None => fs::create_dir(path),
        }
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let number = self.renames.fetch_add(1, Ordering::Relaxed) + 1;
        match self.rename_errors.iter().find(|(n, _)| *n == number) {
            Some((_, kind)) => Err((*kind).into()),
            None => fs::rename(from, to),
        }
    }
}

// Replacing the app

#[test]
fn the_new_app_replaces_the_old_one() {
    let rig = Rig::new();
    let tools = rig.tools();
    assert_eq!(rig.install(&tools), Ok(rig.app.clone()));
    rig.assert_installed("new");
    assert_eq!(
        names(&rig.app.join("Contents/Resources")),
        ["only-in-new.txt"]
    );
    tools.assert_unmounted();
    assert_eq!(
        tools.calls(),
        ["team", "attach", "detach", "team", "verify"]
    );
}

#[test]
fn a_renamed_app_keeps_its_name() {
    let rig = Rig::named("My Drydock 2.app");
    assert_eq!(rig.install(&rig.tools()), Ok(rig.app.clone()));
    rig.assert_installed("new");
}

#[test]
fn a_link_to_the_program_leads_to_its_app() {
    let rig = Rig::new();
    let link = rig.temp.0.join("drydock");
    symlink(rig.exe(), &link).unwrap();
    let result = install_image(&rig.tools(), &rig.image, &rig.manifest, &link);
    assert_eq!(result, Ok(rig.app.clone()));
    rig.assert_installed("new");
}

#[test]
fn the_copy_that_gets_installed_is_the_one_verified() {
    let rig = Rig::new();
    let tools = rig.tools();
    rig.install(&tools).unwrap();
    let verified = tools.verified.lock().unwrap();
    assert_eq!(verified.len(), 1);
    // Beside the installed app (same volume, so a rename puts it in place), in a hidden folder.
    let inside = verified[0].strip_prefix(rig.folder()).unwrap();
    let work = inside.iter().next().unwrap().to_str().unwrap();
    assert!(work.starts_with(".drydock-update-"), "{work}");
    assert_eq!(verified[0].extension().unwrap(), "app");
}

#[test]
fn links_inside_the_app_and_folder_modes_are_kept() {
    let rig = Rig::new();
    let lib = rig.new_app().join("Contents/Resources/lib");
    write(&lib.join("v1/data.txt"), "data", 0o640);
    symlink("v1", lib.join("current")).unwrap();
    symlink("../../Info.plist", lib.join("info")).unwrap();
    fs::set_permissions(lib.join("v1"), fs::Permissions::from_mode(0o775)).unwrap();
    rig.install(&rig.tools()).unwrap();
    rig.assert_installed("new");
    let lib = rig.app.join("Contents/Resources/lib");
    assert_eq!(fs::read_link(lib.join("current")).unwrap(), Path::new("v1"));
    assert_eq!(
        fs::read_link(lib.join("info")).unwrap(),
        Path::new("../../Info.plist")
    );
    assert_eq!(
        fs::read_to_string(lib.join("current/data.txt")).unwrap(),
        "data"
    );
    assert_eq!(mode(&lib.join("v1")), 0o775);
    assert_eq!(mode(&lib.join("v1/data.txt")), 0o640);
}

#[test]
fn read_only_folders_in_the_app_can_be_replaced_again() {
    let rig = Rig::new();
    let docs = rig.new_app().join("Contents/Resources/docs");
    write(&docs.join("a.txt"), "a", 0o444);
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o555)).unwrap();
    // A refused install must be able to clean up its copy too.
    let tools = Fake {
        signature_error: Some("bad"),
        ..rig.tools()
    };
    rig.refused(&tools, InstallError::BadSignature("bad".to_string()));
    rig.install(&rig.tools()).unwrap();
    rig.assert_installed("new");
    let docs = rig.app.join("Contents/Resources/docs");
    assert_eq!(mode(&docs), 0o755);
    assert_eq!(mode(&docs.join("a.txt")), 0o444);
}

// Where the app runs from

#[test]
fn a_program_outside_an_app_is_refused() {
    let temp = Temp::new();
    for path in [
        "target/release/drydock",
        "Drydock.app/drydock",
        "Drydock.app/MacOS/drydock",
        "Drydock.app/Contents/Resources/drydock",
        "Drydock/Contents/MacOS/drydock",
    ] {
        let exe = temp.0.join(path);
        write(&exe, "", 0o755);
        let tools = Fake::default();
        assert_eq!(
            check_location(&tools, &exe),
            Err(InstallError::NotInBundle),
            "{path}"
        );
    }
}

#[test]
fn check_location_finds_the_app_and_leaves_nothing() {
    let rig = Rig::new();
    let tools = rig.tools();
    assert_eq!(check_location(&tools, &rig.exe()), Ok(rig.app.clone()));
    rig.assert_untouched();
    assert!(tools.calls().is_empty());
}

#[test]
fn a_translocated_app_is_in_a_read_only_place() {
    let temp = Temp::new();
    let app = temp.0.join("AppTranslocation/0A1B-2C/d/Drydock.app");
    make_app(&app, "old", TEAM);
    let result = check_location(&Fake::default(), &app.join("Contents/MacOS/drydock"));
    assert_eq!(result, Err(InstallError::ReadOnlyLocation));
}

#[test]
fn a_folder_that_cannot_be_changed_is_named_before_anything_else() {
    let rig = Rig::new();
    for (kind, error) in [
        // Running from the mounted .dmg.
        (
            io::ErrorKind::ReadOnlyFilesystem,
            InstallError::ReadOnlyLocation,
        ),
        (
            io::ErrorKind::PermissionDenied,
            InstallError::NoWriteAccess(rig.folder().to_path_buf()),
        ),
        (
            io::ErrorKind::StorageFull,
            InstallError::Io(io::ErrorKind::StorageFull),
        ),
    ] {
        let tools = Fake {
            create_dir_error: Some(kind),
            ..rig.tools()
        };
        assert_eq!(check_location(&tools, &rig.exe()), Err(error.clone()));
        rig.refused(&tools, error);
        assert!(tools.calls().is_empty());
    }
}

// What is refused

#[test]
fn an_image_the_manifest_does_not_describe_is_not_mounted() {
    let rig = Rig::new();
    let changed = b"pretend disk imagE";
    assert_eq!(changed.len(), IMAGE.len());
    for (content, error) in [
        (&changed[..], FileCheckError::HashMismatch),
        (
            &IMAGE[1..],
            FileCheckError::SizeMismatch {
                expected: IMAGE.len() as u64,
                actual: IMAGE.len() as u64 - 1,
            },
        ),
    ] {
        fs::write(&rig.image, content).unwrap();
        let tools = rig.tools();
        rig.refused(&tools, InstallError::BadDownload(error));
        assert!(!tools.calls().contains(&"attach".to_string()));
    }
    fs::remove_file(&rig.image).unwrap();
    rig.refused(
        &rig.tools(),
        InstallError::BadDownload(FileCheckError::Io(io::ErrorKind::NotFound)),
    );
}

#[test]
fn an_installed_app_without_a_team_is_not_updated() {
    let rig = Rig::new();
    // Not even by an app that has none either.
    write(&rig.app.join("Contents/team"), "", 0o644);
    write(&rig.new_app().join("Contents/team"), "", 0o644);
    let tools = rig.tools();
    rig.refused(
        &tools,
        InstallError::TeamMismatch {
            installed: None,
            new: None,
        },
    );
    assert_eq!(tools.calls(), ["team"]);
}

#[test]
fn a_new_app_from_another_team_is_refused() {
    let rig = Rig::new();
    for (text, new) in [(OTHER_TEAM, Some(OTHER_TEAM.to_string())), ("", None)] {
        write(&rig.new_app().join("Contents/team"), text, 0o644);
        rig.refused(
            &rig.tools(),
            InstallError::TeamMismatch {
                installed: Some(TEAM.to_string()),
                new,
            },
        );
    }
}

#[test]
fn a_bad_signature_is_refused() {
    let rig = Rig::new();
    let tools = Fake {
        signature_error: Some("a sealed resource is missing or invalid"),
        ..rig.tools()
    };
    rig.refused(
        &tools,
        InstallError::BadSignature("a sealed resource is missing or invalid".to_string()),
    );
    assert_eq!(tools.renames.load(Ordering::Relaxed), 0);
}

#[test]
fn a_failed_mount_is_reported() {
    let rig = Rig::new();
    let tools = Fake {
        attach_error: Some("image not recognized"),
        ..rig.tools()
    };
    rig.refused(
        &tools,
        InstallError::Mount("image not recognized".to_string()),
    );
}

#[test]
fn an_image_without_the_app_is_refused() {
    let rig = Rig::new();
    let app = rig.new_app();
    let elsewhere = rig.temp.0.join("elsewhere.app");
    fs::rename(&app, &elsewhere).unwrap();
    rig.refused(&rig.tools(), InstallError::NoAppInImage);
    fs::write(&app, "a file").unwrap();
    rig.refused(&rig.tools(), InstallError::NoAppInImage);
    fs::remove_file(&app).unwrap();
    // A link out of the image to a complete app.
    symlink(&elsewhere, &app).unwrap();
    rig.refused(&rig.tools(), InstallError::NoAppInImage);
}

#[test]
fn links_that_leave_the_app_are_refused() {
    let rig = Rig::new();
    let outside = rig.temp.0.join("secret");
    write(&outside, "secret", 0o644);
    write(&rig.temp.0.join("image/beside.txt"), "beside", 0o644);
    fs::create_dir_all(rig.new_app().join("Contents/a/b/c")).unwrap();
    // `up` stays inside; `Contents/up/../..` looks as if it did, but is the image's top.
    let up = rig.new_app().join("Contents/a/b/c/up");
    symlink("../../..", &up).unwrap();
    let relative = Path::new("Contents/Resources/link");
    let link = rig.new_app().join(relative);
    for target in [
        outside.to_str().unwrap(),
        // Absolute links are refused wherever they lead.
        "/",
        "../../../beside.txt",
        "../../..",
        "../a/b/c/up/../../beside.txt",
        "missing",
    ] {
        symlink(target, &link).unwrap();
        let tools = rig.tools();
        assert_eq!(
            rig.install(&tools),
            Err(InstallError::UnsafeEntry(relative.to_path_buf())),
            "{target}"
        );
        rig.assert_untouched();
        tools.assert_unmounted();
        fs::remove_file(&link).unwrap();
    }
    fs::remove_dir_all(rig.new_app().join("Contents/a")).unwrap();
    rig.install(&rig.tools()).unwrap();
    rig.assert_installed("new");
}

// A socket's path has a short length limit, which macOS's temporary folder nearly fills.
#[cfg(target_os = "linux")]
#[test]
fn anything_but_files_folders_and_links_is_refused() {
    let rig = Rig::new();
    let socket = rig.new_app().join("Contents/s");
    let _listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
    rig.refused(
        &rig.tools(),
        InstallError::UnsafeEntry(PathBuf::from("Contents/s")),
    );
}

// Failures while replacing

#[test]
fn an_old_app_that_cannot_be_moved_stays() {
    let rig = Rig::new();
    for (kind, error) in [
        (
            io::ErrorKind::PermissionDenied,
            InstallError::NoWriteAccess(rig.folder().to_path_buf()),
        ),
        (
            io::ErrorKind::ResourceBusy,
            InstallError::Io(io::ErrorKind::ResourceBusy),
        ),
    ] {
        let tools = Fake {
            rename_errors: vec![(1, kind)],
            ..rig.tools()
        };
        rig.refused(&tools, error);
    }
}

#[test]
fn the_old_app_comes_back_when_the_new_one_cannot_be_put_in_place() {
    let rig = Rig::new();
    for (kind, error) in [
        (
            io::ErrorKind::PermissionDenied,
            InstallError::NoWriteAccess(rig.folder().to_path_buf()),
        ),
        (
            io::ErrorKind::StorageFull,
            InstallError::Io(io::ErrorKind::StorageFull),
        ),
    ] {
        let tools = Fake {
            rename_errors: vec![(2, kind)],
            ..rig.tools()
        };
        rig.refused(&tools, error);
        assert_eq!(tools.renames.load(Ordering::Relaxed), 3);
    }
}

#[test]
fn an_old_app_that_cannot_be_put_back_is_kept_and_named() {
    let rig = Rig::new();
    let tools = Fake {
        rename_errors: vec![
            (2, io::ErrorKind::PermissionDenied),
            (3, io::ErrorKind::PermissionDenied),
        ],
        ..rig.tools()
    };
    let Err(InstallError::RestoreFailed { kept }) = rig.install(&tools) else {
        panic!("not RestoreFailed");
    };
    assert!(kept.starts_with(rig.folder()));
    assert_eq!(kept.file_name(), rig.app.file_name());
    assert_eq!(
        fs::read_to_string(kept.join("Contents/MacOS/drydock")).unwrap(),
        "old"
    );
    tools.assert_unmounted();
}

#[test]
fn a_busy_image_is_detached_by_force() {
    let rig = Rig::new();
    let tools = Fake {
        detach_failures: 1,
        ..rig.tools()
    };
    assert_eq!(rig.install(&tools), Ok(rig.app.clone()));
    rig.assert_installed("new");
    tools.assert_unmounted();
    assert_eq!(
        tools.calls(),
        ["team", "attach", "detach", "detach force", "team", "verify"]
    );
}

#[test]
fn an_image_that_stays_mounted_does_not_stop_the_update() {
    let rig = Rig::new();
    let tools = Fake {
        detach_failures: 2,
        ..rig.tools()
    };
    assert_eq!(rig.install(&tools), Ok(rig.app.clone()));
    rig.assert_installed("new");
    // Still mounted: its content must not be deleted.
    let mount = tools.mounts.lock().unwrap()[0].clone();
    assert!(mount.join("Drydock.app/Contents/MacOS/drydock").is_file());
    fs::remove_dir_all(mount).unwrap();
}

// The real tools

/// One stub test at a time: a program can't be started while another thread's new child still
/// holds it open for writing.
fn stubs() -> MutexGuard<'static, ()> {
    static STUBS: Mutex<()> = Mutex::new(());
    STUBS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Stub tools that log their arguments, one per line, print `stderr` and exit with `status`.
fn stub_tools(dir: &Path, stderr: &str, status: i32) -> MacSystemTools {
    let stub = |name: &str| {
        let path = dir.join(name);
        write(&dir.join("stderr.txt"), stderr, 0o644);
        let script = format!(
            "#!/bin/sh\nfor arg in {name} \"$@\"; do printf '%s\\n' \"$arg\" >>\"${{0%/*}}/log\"; done\ncat \"${{0%/*}}/stderr.txt\" >&2\nexit {status}\n"
        );
        write(&path, &script, 0o755);
        path
    };
    MacSystemTools {
        hdiutil: stub("hdiutil"),
        codesign: stub("codesign"),
    }
}

/// The arguments logged since the last call.
fn logged(dir: &Path) -> Vec<String> {
    let log = fs::read_to_string(dir.join("log")).unwrap();
    fs::remove_file(dir.join("log")).unwrap();
    log.lines().map(str::to_string).collect()
}

#[test]
fn the_real_tools_are_the_systems() {
    let tools = MacSystemTools::default();
    assert_eq!(tools.hdiutil, Path::new("/usr/bin/hdiutil"));
    assert_eq!(tools.codesign, Path::new("/usr/bin/codesign"));
}

#[test]
fn the_command_lines() {
    let _guard = stubs();
    let temp = Temp::new();
    let dir = &temp.0;
    let display = "Executable=/A B.app/Contents/MacOS/drydock\nTeamIdentifier=AB12CD34EF\n";
    let tools = stub_tools(dir, display, 0);
    let app = Path::new("/A B.app");

    tools
        .attach(Path::new("/new version.dmg"), Path::new("/mount point"))
        .unwrap();
    let args = logged(dir);
    assert_eq!(args[..2], ["hdiutil", "attach"]);
    for flag in ["-readonly", "-nobrowse", "-noautoopen"] {
        assert!(args.contains(&flag.to_string()), "{flag}: {args:?}");
    }
    let at = args.iter().position(|a| a == "-mountpoint").unwrap();
    assert_eq!(args[at + 1], "/mount point");
    assert!(args.contains(&"/new version.dmg".to_string()));

    tools.detach(Path::new("/mount point"), false).unwrap();
    assert_eq!(logged(dir), ["hdiutil", "detach", "/mount point"]);
    tools.detach(Path::new("/mount point"), true).unwrap();
    let args = logged(dir);
    assert_eq!(args[..2], ["hdiutil", "detach"]);
    assert!(args.contains(&"-force".to_string()));
    assert!(args.contains(&"/mount point".to_string()));

    assert_eq!(tools.team_id(app), Some(TEAM.to_string()));
    assert_eq!(
        logged(dir),
        ["codesign", "--display", "--verbose=4", "/A B.app"]
    );

    tools.verify_signature(app, TEAM).unwrap();
    assert_eq!(
        logged(dir),
        [
            "codesign",
            "--verify",
            "--deep",
            "--strict",
            "-R",
            "=anchor apple generic and certificate leaf[subject.OU] = \"AB12CD34EF\"",
            "/A B.app"
        ]
    );
}

#[test]
fn a_failing_tool_gives_its_message() {
    let _guard = stubs();
    let temp = Temp::new();
    let path = Path::new("/x");
    let tools = stub_tools(&temp.0, "TeamIdentifier=AB12CD34EF\nit went wrong\n", 1);
    for error in [
        tools.attach(path, path),
        tools.detach(path, false),
        tools.verify_signature(path, TEAM),
    ] {
        assert!(error.unwrap_err().contains("it went wrong"));
    }
    // An app whose signature can't be read has no team, whatever was printed.
    assert_eq!(tools.team_id(path), None);

    let tools = stub_tools(&temp.0, "", 1);
    assert!(!tools.attach(path, path).unwrap_err().is_empty());

    let missing = MacSystemTools {
        hdiutil: temp.0.join("missing"),
        codesign: temp.0.join("missing"),
    };
    assert!(!missing.attach(path, path).unwrap_err().is_empty());
    assert_eq!(missing.team_id(path), None);
}

#[test]
fn the_team_is_read_from_codesigns_output() {
    let output = |team: &str| {
        format!(
            "Identifier=com.subspacesystems.Drydock\nAuthority=Developer ID Application: X (NOTTHISONE)\nTeamIdentifier={team}\nSealed Resources version=2\n"
        )
    };
    assert_eq!(parse_team_id(&output(TEAM)), Some(TEAM.to_string()));
    // What codesign prints for an ad hoc signature.
    assert_eq!(parse_team_id(&output("not set")), None);
    assert_eq!(parse_team_id(&output("")), None);
    // Never anything that could change the requirement it is put in.
    assert_eq!(parse_team_id(&output("A\" or anchor apple")), None);
    assert_eq!(
        parse_team_id("Identifier=TeamIdentifier=AB12CD34EF\n"),
        None
    );
    assert_eq!(parse_team_id(""), None);
}
