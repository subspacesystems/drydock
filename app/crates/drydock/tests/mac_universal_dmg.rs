// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-dmg: `packaging/macos/dmg.sh` joins the two Mac programs, lays out `Drydock.app` with
//! `bundle.sh` and packs it with an Applications link into a `.dmg`. Runs on Linux and macOS:
//! `lipo` and `hdiutil` are stand-ins at the front of `PATH`.
//! See docs/specs/m18-mac-dmg.md.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ARM: &[u8] = b"arm64 program\n";
const INTEL: &[u8] = b"x86_64 program\n";

/// `lipo -create IN... -output OUT` concatenates; `lipo FILE -verify_arch A...` succeeds.
const LIPO: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' lipo "$@" >> "$LOG"
case " $* " in
  *" -verify_arch "*) [ "${STUB_VERIFY_FAIL:-}" = 1 ] && exit 1; exit 0 ;;
  *" -create "*) ;;
  *) exit 64 ;;
esac
[ "${STUB_LIPO_FAIL:-}" = 1 ] && exit 1
out=
inputs=()
while [ $# -gt 0 ]; do
  case $1 in
    -create) shift ;;
    -output) out=$2; shift 2 ;;
    *) inputs+=("$1"); shift ;;
  esac
done
cat "${inputs[@]}" > "$out"
"#;

/// `hdiutil create ... -srcfolder DIR ... OUT.dmg` keeps a copy of DIR in `$CAPTURE`.
const HDIUTIL: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' hdiutil "$@" >> "$LOG"
[ "$1" = create ] || exit 64
src=
out=
while [ $# -gt 0 ]; do
  [ "$1" = -srcfolder ] && src=$2
  out=$1
  shift
done
case $out in *.dmg) ;; *) exit 64 ;; esac
echo partial > "$out"
[ "${STUB_HDIUTIL_FAIL:-}" = 1 ] && exit 1
rm -rf "$CAPTURE"
cp -R -P "$src" "$CAPTURE"
echo "stand-in image" > "$out"
echo "created: $out"
"#;

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script() -> PathBuf {
    app_dir().join("packaging/macos/dmg.sh")
}

fn write(path: &Path, bytes: &[u8], mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A fresh folder (with a space in its name) holding the two programs, the stand-in tools in
/// `bin/` and an empty `scratch/` for `TMPDIR`.
fn rig(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock dmg-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scratch dir")).unwrap();
    write(&dir.join("arm drydock"), ARM, 0o755);
    write(&dir.join("intel drydock"), INTEL, 0o755);
    write(&dir.join("bin/lipo"), LIPO.as_bytes(), 0o755);
    write(&dir.join("bin/hdiutil"), HDIUTIL.as_bytes(), 0o755);
    dir
}

fn run(dir: &Path, env: &[(&str, &str)], args: &[&str]) -> Output {
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut command = Command::new("bash");
    command
        .arg(script())
        .args(args)
        .current_dir(dir)
        .env_remove("DRYDOCK_VERSION")
        .env("PATH", path)
        .env("TMPDIR", dir.join("scratch dir"))
        .env("LOG", dir.join("log"))
        .env("CAPTURE", dir.join("capture"));
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().unwrap()
}

const INPUTS: [&str; 4] = ["--arm64", "arm drydock", "--x86_64", "intel drydock"];

fn args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut all = vec!["out dir"];
    all.extend(INPUTS);
    all.extend_from_slice(extra);
    all
}

fn ok(out: &Output) {
    assert!(
        out.status.success(),
        "{}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn dmg_name(version: &str) -> String {
    format!("drydock-{version}-macos-universal.dmg")
}

/// The logged arguments of each call of `tool`, one `Vec` per call.
fn calls(dir: &Path, tool: &str) -> Vec<Vec<String>> {
    let mut calls: Vec<(String, Vec<String>)> = Vec::new();
    for line in std::fs::read_to_string(dir.join("log"))
        .unwrap_or_default()
        .lines()
    {
        if line == "lipo" || line == "hdiutil" {
            calls.push((line.to_string(), Vec::new()));
        } else {
            calls.last_mut().unwrap().1.push(line.to_string());
        }
    }
    calls
        .into_iter()
        .filter(|(name, _)| name == tool)
        .map(|(_, args)| args)
        .collect()
}

fn plist_has_version(app: &Path, version: &str) {
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
    assert!(
        plist.contains(&format!("<string>{version}</string>")),
        "version {version}: {plist}"
    );
}

#[test]
fn the_dmg_script_is_licensed_strict_executable_and_runs_on_a_mac() {
    let text = std::fs::read_to_string(script()).unwrap();
    let lines: Vec<&str> = text.lines().take(3).collect();
    assert_eq!(
        lines,
        [
            "#!/usr/bin/env bash",
            "# SPDX-License-Identifier: GPL-3.0-or-later",
            "# Copyright (C) 2026 Subspace Systems"
        ]
    );
    assert!(text.contains("set -euo pipefail"));
    let mode = std::fs::metadata(script()).unwrap().permissions().mode();
    assert_ne!(mode & 0o111, 0, "dmg.sh is executable");
    for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
        for gnu in [
            "readlink -f",
            "realpath -",
            "mapfile",
            "readarray",
            "declare -A",
            "ln -r",
            "cp -a --",
        ] {
            assert!(!line.contains(gnu), "not on a Mac ({gnu}): {line}");
        }
    }
}

#[test]
fn the_image_holds_the_universal_app_and_an_applications_link() {
    let dir = rig("image");
    let out = run(&dir, &[], &args(&["--version", "1.2.3"]));
    ok(&out);
    let image = dir.join("out dir").join(dmg_name("1.2.3"));
    assert_eq!(std::fs::read_to_string(&image).unwrap(), "stand-in image\n");
    assert_eq!(names(&dir.join("out dir")), [dmg_name("1.2.3")]);
    let last = String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()
        .unwrap_or("")
        .to_string();
    assert_eq!(last, format!("out dir/{}", dmg_name("1.2.3")));

    let capture = dir.join("capture");
    assert_eq!(names(&capture), ["Applications", "Drydock.app"]);
    let link = capture.join("Applications");
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(
        std::fs::read_link(&link).unwrap(),
        Path::new("/Applications")
    );

    let app = capture.join("Drydock.app");
    let program = app.join("Contents/MacOS/drydock");
    assert_eq!(std::fs::read(&program).unwrap(), [ARM, INTEL].concat());
    let mode = std::fs::metadata(&program).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    plist_has_version(&app, "1.2.3");
    assert!(app.join("Contents/Resources/LICENSE").is_file());
    assert!(!app.join("Contents/Resources/guide").exists());
    assert!(
        names(&dir.join("scratch dir")).is_empty(),
        "nothing is left in TMPDIR"
    );
}

#[test]
fn the_tools_are_asked_for_both_architectures_and_a_compressed_image() {
    let dir = rig("tools");
    ok(&run(&dir, &[], &args(&[])));
    let lipo = calls(&dir, "lipo");
    assert!(
        lipo.iter().any(|c| c.iter().any(|a| a == "-create")
            && c.iter().any(|a| a == "arm drydock")
            && c.iter().any(|a| a == "intel drydock")),
        "{lipo:?}"
    );
    assert!(
        lipo.iter().any(|c| c.iter().any(|a| a == "-verify_arch")
            && c.iter().any(|a| a == "arm64")
            && c.iter().any(|a| a == "x86_64")),
        "{lipo:?}"
    );
    let hdiutil = calls(&dir, "hdiutil");
    assert_eq!(hdiutil.len(), 1, "{hdiutil:?}");
    for pair in [
        ["-volname", "Drydock"],
        ["-fs", "HFS+"],
        ["-format", "UDZO"],
    ] {
        assert!(
            hdiutil[0].windows(2).any(|w| w == pair),
            "{pair:?}: {hdiutil:?}"
        );
    }
}

#[test]
fn the_guide_and_the_workspace_version_go_through_bundle_sh() {
    let dir = rig("guide");
    write(&dir.join("built guide/index.html"), b"<p>index</p>", 0o644);
    ok(&run(&dir, &[], &args(&["--guide", "built guide"])));
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(names(&dir.join("out dir")), [dmg_name(version)]);
    let app = dir.join("capture/Drydock.app");
    plist_has_version(&app, version);
    assert!(app.join("Contents/Resources/guide/index.html").is_file());
}

#[test]
fn equals_options_and_the_environment_version_work() {
    let dir = rig("equals");
    let out = run(
        &dir,
        &[("DRYDOCK_VERSION", "7.8")],
        &["--arm64=arm drydock", "--x86_64=intel drydock", "new/out"],
    );
    ok(&out);
    assert_eq!(names(&dir.join("new/out")), [dmg_name("7.8")]);
}

#[test]
fn an_old_image_of_the_same_version_is_replaced_and_other_files_stay() {
    let dir = rig("replace");
    let old = dir.join("out dir").join(dmg_name("2.0"));
    write(&old, b"old", 0o644);
    write(&dir.join("out dir/keep.txt"), b"mine", 0o644);
    ok(&run(&dir, &[], &args(&["--version=2.0"])));
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "stand-in image\n");
    assert_eq!(
        std::fs::read(dir.join("out dir/keep.txt")).unwrap(),
        b"mine"
    );
}

#[test]
fn a_failing_step_keeps_the_old_image_and_cleans_up() {
    for fail in ["STUB_LIPO_FAIL", "STUB_VERIFY_FAIL", "STUB_HDIUTIL_FAIL"] {
        let dir = rig(&format!("fail-{fail}"));
        let old = dir.join("out dir").join(dmg_name("2.0"));
        write(&old, b"old", 0o644);
        let out = run(&dir, &[(fail, "1")], &args(&["--version", "2.0"]));
        assert!(!out.status.success(), "{fail}: {out:?}");
        assert_eq!(names(&dir.join("out dir")), [dmg_name("2.0")], "{fail}");
        assert_eq!(std::fs::read(&old).unwrap(), b"old", "{fail}");
        assert!(names(&dir.join("scratch dir")).is_empty(), "{fail}");
        if fail != "STUB_HDIUTIL_FAIL" {
            assert!(calls(&dir, "hdiutil").is_empty(), "{fail}");
        }
    }
}

#[test]
fn bad_arguments_and_missing_inputs_write_nothing() {
    let dir = rig("errors");
    let [a, ap, x, xp] = INPUTS;
    let cases: &[(i32, &[&str])] = &[
        (2, &[]),
        (2, &[a, ap, x, xp]),
        (2, &["", a, ap, x, xp]),
        (2, &["out", "other", a, ap, x, xp]),
        (2, &["out", a, ap, x, xp, "--nope"]),
        (2, &["out", x, xp, "--arm64"]),
        (2, &["out", x, xp, "--arm64="]),
        (2, &["out", a, ap, "--x86_64"]),
        (2, &["out", a, ap, x, xp, "--guide"]),
        (2, &["out", a, ap, x, xp, "--version="]),
        (2, &["out", a, ap, x, xp, "--version", ""]),
        (2, &["out", a, ap, x, xp, "--version", "1.2-rc1"]),
        (1, &["out", a, "absent", x, xp]),
        (1, &["out", a, ap, x, "absent"]),
        (1, &["out", a, ap, x, xp, "--guide", "absent"]),
    ];
    for (code, args) in cases {
        let out = run(&dir, &[], args);
        assert_eq!(out.status.code(), Some(*code), "{args:?}: {out:?}");
        assert!(!out.stderr.is_empty(), "{args:?} says why");
        assert!(!dir.join("out").exists(), "{args:?} wrote nothing");
        assert!(names(&dir.join("scratch dir")).is_empty(), "{args:?}");
        assert!(calls(&dir, "hdiutil").is_empty(), "{args:?}");
    }
}

/// Linux has neither tool, so taking a stand-in away leaves it missing.
#[cfg(target_os = "linux")]
#[test]
fn a_missing_tool_is_named() {
    for tool in ["lipo", "hdiutil"] {
        let dir = rig(&format!("missing-{tool}"));
        std::fs::remove_file(dir.join("bin").join(tool)).unwrap();
        let out = run(&dir, &[], &args(&[]));
        assert_eq!(out.status.code(), Some(1), "{tool}: {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(tool),
            "{tool}: {out:?}"
        );
        assert!(!dir.join("out dir").exists(), "{tool}");
    }
}

#[test]
fn dmg_help_prints_the_usage() {
    let dir = rig("help");
    for flag in ["-h", "--help"] {
        let out = run(&dir, &[], &[flag]);
        ok(&out);
        let text = [out.stdout, out.stderr].concat();
        assert!(String::from_utf8_lossy(&text).contains("dmg.sh DEST"));
    }
}
