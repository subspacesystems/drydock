// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-bundle: `packaging/macos/bundle.sh` lays out `Drydock.app` around a built program.
//! Runs on Linux and macOS, with a stand-in for the program.
//! See docs/specs/m18-mac-bundle.md.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use usvg::roxmltree;

const PROGRAM: &[u8] = b"#!/bin/sh\necho stand-in\n";

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script() -> PathBuf {
    app_dir().join("packaging/macos/bundle.sh")
}

/// A fresh folder (with a space in its name) holding `my drydock`, the stand-in program.
fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock bundle-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir.join("my drydock"), PROGRAM, 0o700);
    dir
}

fn write(path: &Path, bytes: &[u8], mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Runs the script in `cwd` under a tight umask, with `DRYDOCK_VERSION` set to `env`.
fn run(cwd: &Path, env: Option<&str>, args: &[&str]) -> Output {
    let mut command = Command::new("bash");
    command
        .args(["-c", "umask 077; exec bash \"$@\"", "bash"])
        .arg(script())
        .args(args)
        .current_dir(cwd)
        .env_remove("DRYDOCK_VERSION");
    if let Some(v) = env {
        command.env("DRYDOCK_VERSION", v);
    }
    command.output().unwrap()
}

/// Bundles the stand-in program into `dir/out`, with `extra` options; returns the bundle.
fn bundled(dir: &Path, env: Option<&str>, extra: &[&str]) -> PathBuf {
    let mut args = vec!["out", "--binary", "my drydock"];
    args.extend_from_slice(extra);
    let out = run(dir, env, &args);
    assert!(
        out.status.success(),
        "bundle.sh {args:?}: {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    dir.join("out/Drydock.app")
}

fn fixture_guide(dir: &Path) {
    write(&dir.join("built guide/index.html"), b"<p>index</p>", 0o600);
    write(&dir.join("built guide/a/b.html"), b"<p>b</p>", 0o755);
    write(&dir.join("built guide/img/x.png"), b"png", 0o600);
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The top `dict` of `Info.plist` as (key, value) pairs: a string's text, or the tag (`true`).
fn plist(app: &Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
    assert!(text.starts_with("<?xml "), "an XML property list: {text}");
    assert!(text.contains("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\""));
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(&text, options).expect("well-formed XML");
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "plist");
    assert_eq!(root.attribute("version"), Some("1.0"));
    let dicts: Vec<_> = root.children().filter(|n| n.is_element()).collect();
    assert_eq!(dicts.len(), 1);
    assert_eq!(dicts[0].tag_name().name(), "dict");
    let items: Vec<_> = dicts[0].children().filter(|n| n.is_element()).collect();
    assert_eq!(items.len() % 2, 0, "keys and values alternate");
    items
        .chunks(2)
        .map(|pair| {
            assert_eq!(pair[0].tag_name().name(), "key");
            let value = match pair[1].tag_name().name() {
                "string" => pair[1].text().unwrap_or("").to_string(),
                tag => format!("<{tag}>"),
            };
            (pair[0].text().unwrap_or("").to_string(), value)
        })
        .collect()
}

fn value(app: &Path, key: &str) -> String {
    let found: Vec<String> = plist(app)
        .into_iter()
        .filter(|(k, _)| k == key)
        .map(|(_, v)| v)
        .collect();
    assert_eq!(found.len(), 1, "{key} appears once: {found:?}");
    found[0].clone()
}

fn versions(app: &Path) -> (String, String) {
    (
        value(app, "CFBundleShortVersionString"),
        value(app, "CFBundleVersion"),
    )
}

fn both(v: &str) -> (String, String) {
    (v.to_string(), v.to_string())
}

#[test]
fn the_script_is_licensed_strict_and_executable() {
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
    assert_ne!(mode & 0o111, 0, "bundle.sh is executable");
}

#[test]
fn the_script_avoids_what_a_mac_does_not_have() {
    let text = std::fs::read_to_string(script()).unwrap();
    for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
        for gnu in [
            "readlink -f",
            "mapfile",
            "readarray",
            "declare -A",
            "-printf '",
            "-printf \"",
            "install -D",
        ] {
            assert!(!line.contains(gnu), "not on a Mac ({gnu}): {line}");
        }
    }
}

#[test]
fn the_bundle_holds_the_program_and_the_licence_files() {
    let dir = temp_dir("tree");
    let app = bundled(&dir, None, &[]);
    assert_eq!(names(&app), ["Contents"]);
    assert_eq!(
        names(&app.join("Contents")),
        ["Info.plist", "MacOS", "Resources"]
    );
    assert_eq!(names(&app.join("Contents/MacOS")), ["drydock"]);
    let resources = app.join("Contents/Resources");
    assert!(!resources.join("guide").exists(), "no --guide, no guide");
    assert_eq!(
        std::fs::read(app.join("Contents/MacOS/drydock")).unwrap(),
        PROGRAM
    );
    for (name, source) in [
        ("LICENSE", app_dir().join("../LICENSE")),
        ("NOTICE", app_dir().join("NOTICE")),
    ] {
        assert_eq!(
            std::fs::read(resources.join(name)).unwrap(),
            std::fs::read(source).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn the_built_guide_is_copied_under_resources() {
    let dir = temp_dir("guide");
    fixture_guide(&dir);
    let app = bundled(&dir, None, &["--guide", "built guide"]);
    let guide = app.join("Contents/Resources/guide");
    assert_eq!(names(&guide), ["a", "img", "index.html"]);
    for file in ["index.html", "a/b.html", "img/x.png"] {
        assert_eq!(
            std::fs::read(guide.join(file)).unwrap(),
            std::fs::read(dir.join("built guide").join(file)).unwrap(),
            "{file}"
        );
    }
}

#[test]
fn modes_do_not_depend_on_the_umask_or_the_sources() {
    let dir = temp_dir("modes");
    fixture_guide(&dir);
    let app = bundled(&dir, None, &["--guide", "built guide"]);
    let mut todo = vec![app.clone()];
    let mut seen = 0;
    while let Some(path) = todo.pop() {
        let meta = std::fs::metadata(&path).unwrap();
        let program = path == app.join("Contents/MacOS/drydock");
        let want = if meta.is_dir() || program {
            0o755
        } else {
            0o644
        };
        assert_eq!(
            meta.permissions().mode() & 0o7777,
            want,
            "{}",
            path.display()
        );
        seen += 1;
        if meta.is_dir() {
            todo.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
        }
    }
    assert!(seen > 10, "walked the whole bundle: {seen}");
}

#[test]
fn info_plist_names_the_program() {
    let dir = temp_dir("plist");
    let app = bundled(&dir, None, &["--version", "1.2.3"]);
    for (key, want) in [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", "Drydock"),
        ("CFBundleExecutable", "drydock"),
        ("CFBundleIdentifier", "com.subspacesystems.Drydock"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", "Drydock"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", "1.2.3"),
        ("CFBundleVersion", "1.2.3"),
        (
            "LSApplicationCategoryType",
            "public.app-category.graphics-design",
        ),
        ("LSMinimumSystemVersion", "11.0"),
        ("NSHighResolutionCapable", "<true>"),
        (
            "NSHumanReadableCopyright",
            "Copyright (C) 2026 Subspace Systems",
        ),
    ] {
        assert_eq!(value(&app, key), want, "{key}");
    }
    assert_eq!(
        value(&app, "CFBundleIdentifier"),
        drydock::window_icon::APP_ID
    );
}

#[cfg(target_os = "macos")]
#[test]
fn plutil_accepts_info_plist() {
    let dir = temp_dir("plutil");
    let app = bundled(&dir, None, &[]);
    let out = Command::new("plutil")
        .arg("-lint")
        .arg(app.join("Contents/Info.plist"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn the_version_comes_from_the_option_then_the_environment_then_the_workspace() {
    let dir = temp_dir("version");
    let workspace = both(env!("CARGO_PKG_VERSION"));
    assert_eq!(versions(&bundled(&dir, None, &[])), workspace);
    assert_eq!(versions(&bundled(&dir, Some(""), &[])), workspace);
    assert_eq!(versions(&bundled(&dir, Some("  "), &[])), workspace);
    assert_eq!(versions(&bundled(&dir, Some("7.8"), &[])), both("7.8"));
    assert_eq!(
        versions(&bundled(&dir, Some("7.8"), &["--version", "9"])),
        both("9")
    );
    assert_eq!(
        versions(&bundled(&dir, None, &["--version=10.0.1"])),
        both("10.0.1")
    );
}

#[test]
fn options_may_be_written_with_an_equals_sign_and_dest_may_be_nested() {
    let dir = temp_dir("equals");
    fixture_guide(&dir);
    let out = run(
        &dir,
        None,
        &[
            "--binary=my drydock",
            "--guide=built guide",
            "new/deeper folder",
        ],
    );
    assert!(out.status.success(), "{:?}", out);
    let app = dir.join("new/deeper folder/Drydock.app");
    assert!(app.join("Contents/Info.plist").is_file());
    assert!(app.join("Contents/Resources/guide/a/b.html").is_file());
}

#[test]
fn an_old_bundle_is_replaced_and_its_neighbours_are_left_alone() {
    let dir = temp_dir("replace");
    fixture_guide(&dir);
    write(&dir.join("out/keep.txt"), b"mine", 0o644);
    let app = bundled(&dir, None, &["--guide", "built guide"]);
    write(&app.join("Contents/Resources/stale"), b"old", 0o644);
    write(&dir.join("my drydock"), b"newer", 0o755);
    let app = bundled(&dir, None, &[]);
    assert!(!app.join("Contents/Resources/stale").exists());
    assert!(!app.join("Contents/Resources/guide").exists());
    assert_eq!(
        std::fs::read(app.join("Contents/MacOS/drydock")).unwrap(),
        b"newer"
    );
    assert_eq!(std::fs::read(dir.join("out/keep.txt")).unwrap(), b"mine");
}

#[test]
fn errors_exit_with_the_right_code_and_change_nothing() {
    let dir = temp_dir("errors");
    std::fs::create_dir_all(dir.join("markdown only")).unwrap();
    write(&dir.join("markdown only/SUMMARY.md"), b"# x", 0o644);
    let app = bundled(&dir, None, &[]);
    write(&app.join("Contents/Resources/marker"), b"old", 0o644);

    let b = "my drydock";
    let cases: &[(i32, Option<&str>, &[&str])] = &[
        (2, None, &[]),
        (2, None, &["--binary", b]),
        (2, None, &["", "--binary", b]),
        (2, None, &["out", "other", "--binary", b]),
        (2, None, &["out", "--binary", b, "--nope"]),
        (2, None, &["out", "--binary"]),
        (2, None, &["out", "--binary="]),
        (2, None, &["out", "--binary", b, "--guide"]),
        (2, None, &["out", "--binary", b, "--version="]),
        (2, None, &["out", "--binary", b, "--version", "1.2-rc1"]),
        (2, None, &["out", "--binary", b, "--version", "<1>"]),
        (2, Some("v1.2"), &["out", "--binary", b]),
        (1, None, &["out", "--binary", "absent"]),
        (1, None, &["out", "--binary", "markdown only"]),
        (1, None, &["out", "--binary", b, "--guide", "absent"]),
        (1, None, &["out", "--binary", b, "--guide", "markdown only"]),
    ];
    for (code, env, args) in cases {
        let out = run(&dir, *env, args);
        assert_eq!(out.status.code(), Some(*code), "{env:?} {args:?}: {out:?}");
        assert!(!out.stderr.is_empty(), "{args:?} says why");
        assert!(
            app.join("Contents/Resources/marker").is_file(),
            "{args:?} left the old bundle alone"
        );
    }
    assert!(!dir.join("other").exists());
}

#[test]
fn help_prints_the_usage() {
    let dir = temp_dir("help");
    for flag in ["-h", "--help"] {
        let out = run(&dir, None, &[flag]);
        assert!(out.status.success(), "{flag}: {out:?}");
        let text = [out.stdout, out.stderr].concat();
        assert!(String::from_utf8_lossy(&text).contains("bundle.sh DEST"));
    }
    assert_eq!(names(&dir), ["my drydock"]);
}
