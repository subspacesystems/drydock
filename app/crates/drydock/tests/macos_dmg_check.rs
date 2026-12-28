// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-ci-dmg: `packaging/macos/check-dmg.sh` mounts a built `.dmg`, checks what is in it and
//! runs `drydock --version` from the mounted bundle. Runs on Linux and macOS: `hdiutil` and
//! `lipo` are stand-ins at the front of `PATH`, and the bundle's program is a shell script.
//! See docs/specs/m18-mac-ci-dmg.md.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const APP_BIN: &str = "Drydock.app/Contents/MacOS/drydock";

/// `attach ... -mountpoint MNT IMAGE` copies `$FIXTURE` into MNT; `detach [-force] MNT` empties
/// it again.
const HDIUTIL: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' "hdiutil $*" >> "$LOG"
case $1 in
  attach)
    [ "${STUB_ATTACH_FAIL:-}" = 1 ] && exit 1
    mnt=
    prev=
    for a in "$@"; do
      [ "$prev" = -mountpoint ] && mnt=$a
      prev=$a
    done
    [ -d "$mnt" ] || exit 64
    cp -R -P "$FIXTURE"/. "$mnt"/
    ;;
  detach)
    force=0
    [ "${2:-}" = -force ] && force=1
    mnt=${@: -1}
    case ${STUB_DETACH_FAIL:-} in
      always) exit 16 ;;
      once) [ "$force" = 0 ] && exit 16 ;;
    esac
    find "$mnt" -mindepth 1 -delete
    ;;
  *) exit 64 ;;
esac
"#;

const LIPO: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' "lipo $*" >> "$LOG"
[ "${STUB_VERIFY_FAIL:-}" = 1 ] && exit 1
exit 0
"#;

/// The bundled program: logs how it was run and prints `$PRINTS`.
const PROGRAM: &str = r#"#!/usr/bin/env bash
printf '%s\n' "program $0 $*" >> "$LOG"
[ "$*" = --version ] || exit 64
printf '%s\n' "$PRINTS"
exit "${PROGRAM_STATUS:-0}"
"#;

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/macos/check-dmg.sh")
}

fn write(path: &Path, text: &str, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A folder with the stubs, a good image's contents, an image file and a temp folder. The folder
/// name has a space, so every path must be quoted.
struct Rig(PathBuf);

impl Rig {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("drydock dmg check {} {test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir.join("bin/hdiutil"), HDIUTIL, 0o755);
        write(&dir.join("bin/lipo"), LIPO, 0o755);
        let image = dir.join("image");
        write(&image.join(APP_BIN), PROGRAM, 0o755);
        write(
            &image.join("Drydock.app/Contents/Info.plist"),
            "<plist version=\"1.0\">\n<dict>\n\t<key>CFBundleShortVersionString</key>\n\t\
             <string>1.2.3</string>\n\t<key>CFBundleVersion</key>\n\t<string>1.2.3</string>\n\
             </dict>\n</plist>\n",
            0o644,
        );
        for file in ["guide/index.html", "drydock.icns", "LICENSE"] {
            write(
                &image.join("Drydock.app/Contents/Resources").join(file),
                "x",
                0o644,
            );
        }
        std::os::unix::fs::symlink("/Applications", image.join("Applications")).unwrap();
        write(&dir.join("drydock.dmg"), "image", 0o644);
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        Rig(dir)
    }

    fn image(&self, rel: &str) -> PathBuf {
        self.0.join("image").join(rel)
    }

    fn run_args(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut command = Command::new("bash");
        command
            .arg(script())
            .args(args)
            .current_dir(&self.0)
            .env("PATH", path)
            .env("TMPDIR", self.0.join("tmp"))
            .env("LOG", self.0.join("log"))
            .env("FIXTURE", self.0.join("image"))
            .env("PRINTS", "Drydock 1.2.3");
        for (key, value) in env {
            command.env(key, value);
        }
        command.output().expect("bash runs")
    }

    fn run(&self, env: &[(&str, &str)]) -> Output {
        self.run_args(env, &["drydock.dmg"])
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.join("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn mount_dirs(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.0.join("tmp"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect()
    }

    /// Detached, and nothing left behind in the temp folder.
    fn assert_cleaned_up(&self) {
        let log = self.log();
        assert!(
            log.iter().any(|l| l.starts_with("hdiutil detach")),
            "the image is detached: {log:?}"
        );
        assert!(self.mount_dirs().is_empty(), "{:?}", self.mount_dirs());
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The check fails with exit 1, names the problem and cleans up.
fn fails_naming(rig: &Rig, env: &[(&str, &str)], word: &str) {
    let out = rig.run(env);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(word),
        "stderr names {word:?}: {}",
        text(&out)
    );
    rig.assert_cleaned_up();
}

#[test]
fn the_check_script_is_licensed_strict_and_executable() {
    let body = std::fs::read_to_string(script()).unwrap();
    let head: Vec<&str> = body.lines().take(3).collect();
    assert_eq!(
        head,
        [
            "#!/usr/bin/env bash",
            "# SPDX-License-Identifier: GPL-3.0-or-later",
            "# Copyright (C) 2026 Subspace Systems"
        ]
    );
    assert!(body.contains("set -euo pipefail"));
    let mode = std::fs::metadata(script()).unwrap().permissions().mode();
    assert_ne!(mode & 0o111, 0, "check-dmg.sh is executable");
    for line in body.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(
            !line.contains("rm -rf") && !line.contains("rm -r "),
            "a mount point is never removed with its contents: {line}"
        );
        for gnu in ["readlink -f", "mapfile", "readarray", "declare -A"] {
            assert!(!line.contains(gnu), "not on a Mac ({gnu}): {line}");
        }
    }
}

#[test]
fn a_good_image_passes_and_the_program_runs_from_the_mounted_bundle() {
    let rig = Rig::new("good");
    let out = rig.run(&[]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("Drydock 1.2.3"),
        "the version is in the log: {}",
        text(&out)
    );

    let log = rig.log();
    let attach = &log[0];
    assert!(attach.starts_with("hdiutil attach "), "{log:?}");
    for flag in [" -nobrowse", " -readonly", " -mountpoint "] {
        assert!(attach.contains(flag), "{flag}: {attach}");
    }
    assert!(attach.ends_with("drydock.dmg"), "{attach}");

    let program = log
        .iter()
        .find(|l| l.starts_with("program "))
        .unwrap_or_else(|| panic!("the bundled program runs: {log:?}"));
    let tmp = rig.0.join("tmp");
    assert!(
        program.contains(&tmp.display().to_string())
            && program.ends_with(&format!("/{APP_BIN} --version")),
        "run from the mounted bundle: {program}"
    );
    assert!(
        log.iter().any(|l| l.starts_with("lipo ")
            && l.ends_with(&format!("/{APP_BIN} -verify_arch arm64 x86_64"))),
        "both architectures are verified on the mounted program: {log:?}"
    );
    assert!(
        log.last().unwrap().starts_with("hdiutil detach "),
        "{log:?}"
    );
    rig.assert_cleaned_up();
}

#[test]
fn each_missing_piece_fails_and_is_named() {
    for (rel, word) in [
        ("Drydock.app/Contents/MacOS/drydock", "MacOS/drydock"),
        ("Drydock.app/Contents/Info.plist", "Info.plist"),
        (
            "Drydock.app/Contents/Resources/guide/index.html",
            "guide/index.html",
        ),
        (
            "Drydock.app/Contents/Resources/drydock.icns",
            "drydock.icns",
        ),
        ("Drydock.app/Contents/Resources/LICENSE", "LICENSE"),
        ("Applications", "Applications"),
    ] {
        let rig = Rig::new(&format!("missing-{}", word.replace('/', "-")));
        std::fs::remove_file(rig.image(rel)).unwrap();
        fails_naming(&rig, &[], word);
    }
}

#[test]
fn an_applications_entry_that_is_not_the_link_fails() {
    let rig = Rig::new("folder");
    std::fs::remove_file(rig.image("Applications")).unwrap();
    std::fs::create_dir(rig.image("Applications")).unwrap();
    fails_naming(&rig, &[], "Applications");

    let rig = Rig::new("elsewhere");
    std::fs::remove_file(rig.image("Applications")).unwrap();
    std::os::unix::fs::symlink("/tmp", rig.image("Applications")).unwrap();
    fails_naming(&rig, &[], "Applications");
}

#[test]
fn a_program_that_is_not_executable_fails() {
    let rig = Rig::new("mode");
    std::fs::set_permissions(rig.image(APP_BIN), std::fs::Permissions::from_mode(0o644)).unwrap();
    fails_naming(&rig, &[], "MacOS/drydock");
}

#[test]
fn a_single_architecture_program_fails() {
    fails_naming(&Rig::new("arch"), &[("STUB_VERIFY_FAIL", "1")], "arm64");
}

#[test]
fn a_wrong_version_or_a_failing_program_fails() {
    let rig = Rig::new("version");
    fails_naming(&rig, &[("PRINTS", "Drydock 1.2.30")], "1.2.30");
    let rig = Rig::new("status");
    fails_naming(&rig, &[("PROGRAM_STATUS", "3")], "--version");
}

#[test]
fn an_image_that_will_not_mount_fails_and_leaves_no_folder() {
    let rig = Rig::new("attach");
    let out = rig.run(&[("STUB_ATTACH_FAIL", "1")]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(rig.mount_dirs().is_empty(), "{:?}", rig.mount_dirs());
}

#[test]
fn a_busy_volume_is_detached_by_force() {
    let rig = Rig::new("busy");
    let out = rig.run(&[("STUB_DETACH_FAIL", "once")]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        rig.log()
            .iter()
            .any(|l| l.starts_with("hdiutil detach -force ")),
        "{:?}",
        rig.log()
    );
    assert!(rig.mount_dirs().is_empty());
}

#[test]
fn a_volume_that_cannot_be_detached_is_left_alone() {
    let rig = Rig::new("stuck");
    let out = rig.run(&[("STUB_DETACH_FAIL", "always")]);
    assert!(out.status.success(), "a warning only: {}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("detach"),
        "{}",
        text(&out)
    );
    let mounts = rig.mount_dirs();
    assert_eq!(mounts.len(), 1, "{mounts:?}");
    assert!(
        mounts[0].join(APP_BIN).exists(),
        "nothing on the volume is deleted"
    );
}

#[test]
fn argument_errors_and_help() {
    let rig = Rig::new("args");
    for args in [&[][..], &["drydock.dmg", "other.dmg"], &["--nope"], &[""]] {
        let out = rig.run_args(&[], args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", text(&out));
    }
    for flag in ["-h", "--help"] {
        let out = rig.run_args(&[], &[flag]);
        assert!(out.status.success(), "{}", text(&out));
        assert!(
            text(&out).contains("Usage: check-dmg.sh DMG"),
            "{}",
            text(&out)
        );
    }
    let out = rig.run_args(&[], &["no-such.dmg"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("no-such.dmg"), "{}", text(&out));
    assert!(rig.log().is_empty(), "nothing was mounted: {:?}", rig.log());
}
