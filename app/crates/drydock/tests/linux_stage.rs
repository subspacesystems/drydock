// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m16-linux-layout: `packaging/linux/stage.sh` lays out the file tree the Linux packages are
//! made from, and the hidden `--write-desktop-files` option it relies on.
//! See docs/specs/m16-linux-layout.md.

#![cfg(unix)]

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use drydock::desktop_entry::{desktop_entry_text, files_for};
use drydock::window_icon::APP_ID;

const BIN: &str = env!("CARGO_BIN_EXE_drydock");

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script() -> PathBuf {
    app_dir().join("packaging/linux/stage.sh")
}

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-stage-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run the script under bash with umask 077, from an unrelated cwd.
fn stage(cwd: &Path, args: &[&str]) -> Output {
    Command::new("bash")
        .current_dir(cwd)
        .arg("-c")
        .arg("umask 077; exec bash \"$@\"")
        .arg("stage")
        .arg(script())
        .args(args)
        .output()
        .expect("bash runs")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn fixture_guide(dir: &Path) -> PathBuf {
    let guide = dir.join("guide-in");
    std::fs::create_dir_all(guide.join("a")).unwrap();
    std::fs::create_dir_all(guide.join("img")).unwrap();
    std::fs::write(guide.join("index.html"), "<html>index</html>").unwrap();
    std::fs::set_permissions(guide.join("index.html"), PermissionsExt::from_mode(0o600)).unwrap();
    std::fs::write(guide.join("a/b.html"), "<html>b</html>").unwrap();
    std::fs::write(guide.join("img/x.png"), [137u8, 80, 78, 71]).unwrap();
    guide
}

/// Every path under `root` (files and directories), relative, with its mode bits.
fn tree(root: &Path) -> Vec<(String, u32, bool)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, u32, bool)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.push((rel, meta.permissions().mode() & 0o7777, meta.is_dir()));
            if meta.is_dir() {
                walk(root, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn staged(test: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir(test);
    let guide = fixture_guide(&dir);
    let root = dir.join("root");
    let out = stage(
        &dir,
        &[
            root.to_str().unwrap(),
            "--binary",
            BIN,
            "--guide",
            guide.to_str().unwrap(),
            "--version",
            "1.2.3",
        ],
    );
    assert!(out.status.success(), "stage.sh failed: {}", stderr(&out));
    let last = String::from_utf8_lossy(&out.stdout)
        .trim()
        .lines()
        .last()
        .unwrap()
        .to_string();
    assert!(
        last.starts_with("staged drydock 1.2.3 into "),
        "last line: {last}"
    );
    (dir, root)
}

#[test]
fn the_tree_has_exactly_these_files() {
    let (_dir, root) = staged("files");
    let files: BTreeSet<String> = tree(&root)
        .into_iter()
        .filter(|(_, _, is_dir)| !is_dir)
        .map(|(path, _, _)| path)
        .collect();
    let mut want: BTreeSet<String> = [
        "usr/bin/drydock".to_string(),
        format!("usr/share/applications/{APP_ID}.desktop"),
        format!("usr/share/icons/hicolor/48x48/apps/{APP_ID}.png"),
        format!("usr/share/icons/hicolor/128x128/apps/{APP_ID}.png"),
        format!("usr/share/icons/hicolor/256x256/apps/{APP_ID}.png"),
        "usr/share/doc/drydock/README.md".to_string(),
        "usr/share/doc/drydock/NOTICE".to_string(),
        "usr/share/doc/drydock/LICENSE".to_string(),
        "usr/share/doc/drydock/copyright".to_string(),
        "usr/share/doc/drydock/guide/index.html".to_string(),
        "usr/share/doc/drydock/guide/a/b.html".to_string(),
        "usr/share/doc/drydock/guide/img/x.png".to_string(),
    ]
    .into_iter()
    .collect();
    assert_eq!(files, std::mem::take(&mut want));
}

#[test]
fn modes_are_0755_for_the_binary_and_directories_and_0644_for_the_rest() {
    let (_dir, root) = staged("modes");
    for (path, mode, is_dir) in tree(&root) {
        let want = if is_dir || path == "usr/bin/drydock" {
            0o755
        } else {
            0o644
        };
        assert_eq!(mode, want, "{path}: mode {mode:o}, want {want:o}");
    }
}

#[test]
fn desktop_file_and_icons_are_what_the_app_writes_per_user() {
    let (_dir, root) = staged("desktop");
    let share = root.join("usr/share");
    let files = files_for(&share, Path::new("drydock"));
    assert_eq!(files.len(), 4);
    for file in files {
        let got =
            std::fs::read(&file.path).unwrap_or_else(|e| panic!("{}: {e}", file.path.display()));
        assert_eq!(got, file.bytes, "{}", file.path.display());
    }
    let text =
        std::fs::read_to_string(share.join(format!("applications/{APP_ID}.desktop"))).unwrap();
    assert_eq!(text, desktop_entry_text(Path::new("drydock")));
    let exec = text.lines().find_map(|l| l.strip_prefix("Exec=")).unwrap();
    assert!(
        !exec.contains('/'),
        "Exec must be the bare program name: {exec}"
    );
}

#[test]
fn docs_are_copies_of_their_sources() {
    let (_dir, root) = staged("docs");
    let doc = root.join("usr/share/doc/drydock");
    let repo = app_dir().join("..");
    for (name, src) in [
        ("README.md", repo.join("README.md")),
        ("LICENSE", repo.join("LICENSE")),
        ("NOTICE", app_dir().join("NOTICE")),
    ] {
        assert_eq!(
            std::fs::read(doc.join(name)).unwrap(),
            std::fs::read(src).unwrap(),
            "{name}"
        );
    }
    assert_eq!(
        std::fs::read(root.join("usr/bin/drydock")).unwrap(),
        std::fs::read(BIN).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(doc.join("guide/a/b.html")).unwrap(),
        "<html>b</html>"
    );
}

#[test]
fn copyright_file_names_the_holder_and_license() {
    let (_dir, root) = staged("copyright");
    let text = std::fs::read_to_string(root.join("usr/share/doc/drydock/copyright")).unwrap();
    assert!(text.is_ascii());
    assert!(
        text.starts_with(
            "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n"
        ),
        "{text}"
    );
    for want in [
        "Upstream-Name: Drydock",
        "Copyright: 2026 Subspace Systems",
        "License: GPL-3.0-or-later",
        "/usr/share/doc/drydock/LICENSE",
    ] {
        assert!(text.contains(want), "missing {want:?} in:\n{text}");
    }
}

#[test]
fn a_second_run_gives_the_same_tree() {
    let (dir, root) = staged("twice");
    let before = tree(&root);
    let guide = dir.join("guide-in");
    let out = stage(
        &dir,
        &[
            root.to_str().unwrap(),
            "--binary",
            BIN,
            "--guide",
            guide.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(tree(&root), before);
}

#[test]
fn without_a_guide_there_is_no_guide_directory() {
    let dir = temp_dir("noguide");
    let root = dir.join("root");
    let out = stage(&dir, &[root.to_str().unwrap(), "--binary", BIN]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!root.join("usr/share/doc/drydock/guide").exists());
    assert!(root.join("usr/share/doc/drydock/copyright").is_file());
}

#[test]
fn bad_calls_fail_with_the_right_status_and_write_nothing() {
    let dir = temp_dir("errors");
    let root = dir.join("root");
    let r = root.to_str().unwrap();
    let missing = dir.join("nope");
    let m = missing.to_str().unwrap();
    let not_dir = dir.join("file");
    std::fs::write(&not_dir, "x").unwrap();

    let out = stage(&dir, &[]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    let out = stage(&dir, &[r, "--bogus"]);
    assert_eq!(out.status.code(), Some(2));
    let out = stage(&dir, &[r, "--binary"]);
    assert_eq!(out.status.code(), Some(2));
    let out = stage(&dir, &[r, "--binary", BIN, "--version", "one.two"]);
    assert_eq!(out.status.code(), Some(2));

    let out = stage(&dir, &[r, "--binary", m]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains(m), "{}", stderr(&out));
    let out = stage(
        &dir,
        &[r, "--binary", BIN, "--guide", not_dir.to_str().unwrap()],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        !root.exists() || tree(&root).is_empty(),
        "nothing is written on an error"
    );
}

#[test]
fn write_desktop_files_writes_files_for_a_bare_drydock() {
    let dir = temp_dir("option");
    let out = Command::new(BIN)
        .arg("--write-desktop-files")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(out.stdout.is_empty());
    for file in files_for(&dir, Path::new("drydock")) {
        assert_eq!(std::fs::read(&file.path).unwrap(), file.bytes);
    }
    let out = Command::new(BIN)
        .arg("--write-desktop-files")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let help = Command::new(BIN).arg("--help").output().unwrap();
    assert!(!String::from_utf8_lossy(&help.stdout).contains("write-desktop-files"));
}
