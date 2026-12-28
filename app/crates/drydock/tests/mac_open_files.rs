// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Files macOS asks the running program to open (`docs/specs/m18-mac-open-files.md`). The event
//! itself only exists on a Mac; the queue between it and the app is plain code, tested here.

use std::fs;
use std::path::{Path, PathBuf};

use drydock::open_files::{OpenFiles, Step, same_file};

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

/// A new empty folder for `test`, under its real path (the system's may be a link).
fn temp_dir(test: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("drydock-open-files-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(dir).unwrap()
}

fn open(name: &str) -> Option<Step> {
    Some(Step::Open(PathBuf::from(name)))
}

#[test]
fn nothing_waits_at_first() {
    let files = OpenFiles::default();
    assert!(!files.is_waiting());
    assert_eq!(files.next(false, None), None);
    assert_eq!(files.next(true, None), None);
}

#[test]
fn a_file_raises_the_window_then_opens_once() {
    let files = OpenFiles::default();
    files.add(paths(&["/m/a.drydock"]));
    assert!(files.is_waiting());
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert!(files.is_waiting(), "raised, not opened yet");
    assert_eq!(files.next(false, None), open("/m/a.drydock"));
    assert!(!files.is_waiting());
    assert_eq!(files.next(false, None), None);
}

#[test]
fn only_the_first_of_several_files_opens() {
    let files = OpenFiles::default();
    files.add(paths(&["", "/m/a.drydock", "/m/b.drydock"]));
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert_eq!(files.next(false, None), open("/m/a.drydock"));
    assert_eq!(files.next(false, None), None);
}

#[test]
fn a_request_without_a_path_changes_nothing() {
    let files = OpenFiles::default();
    files.add(Vec::new());
    files.add(paths(&[""]));
    assert!(!files.is_waiting());

    files.add(paths(&["/m/a.drydock"]));
    files.add(Vec::new());
    files.add(paths(&["", ""]));
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert_eq!(files.next(false, None), open("/m/a.drydock"));
}

#[test]
fn a_file_waits_while_the_app_is_busy() {
    let files = OpenFiles::default();
    files.add(paths(&["/m/a.drydock"]));
    for _ in 0..5 {
        assert_eq!(files.next(true, None), None);
        assert!(files.is_waiting(), "the file is not lost");
    }
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert_eq!(files.next(false, None), open("/m/a.drydock"));
}

#[test]
fn a_question_opened_after_the_raise_holds_the_file_again() {
    let files = OpenFiles::default();
    files.add(paths(&["/m/a.drydock"]));
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert_eq!(files.next(true, None), None);
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert_eq!(files.next(false, None), open("/m/a.drydock"));
}

#[test]
fn a_later_request_replaces_the_waiting_file() {
    let files = OpenFiles::default();
    files.add(paths(&["/m/a.drydock"]));
    assert_eq!(files.next(true, None), None);
    files.add(paths(&["/m/b.drydock"]));
    assert_eq!(files.next(false, None), Some(Step::Raise));
    // Also between the two steps, and then from the start.
    files.add(paths(&["/m/c.drydock"]));
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert_eq!(files.next(false, None), open("/m/c.drydock"));
    assert_eq!(files.next(false, None), None);
}

#[test]
fn the_open_document_is_only_brought_forward() {
    let files = OpenFiles::default();
    let current = Path::new("/m/a.drydock");
    files.add(paths(&["/m/a.drydock"]));
    assert_eq!(files.next(false, Some(current)), Some(Step::Raise));
    assert!(!files.is_waiting(), "it must not be loaded again");
    assert_eq!(files.next(false, Some(current)), None);

    files.add(paths(&["/m/b.drydock"]));
    assert_eq!(files.next(false, Some(current)), Some(Step::Raise));
    assert_eq!(files.next(false, Some(current)), open("/m/b.drydock"));
}

/// `drydock a.drydock` in a terminal: macOS also sends the argument as an event, which arrives
/// while the program is still loading it.
#[test]
fn the_file_from_the_command_line_is_not_opened_twice() {
    let dir = temp_dir("twice");
    let file = dir.join("a.drydock");
    fs::write(&file, b"x").unwrap();
    fs::create_dir(dir.join("sub")).unwrap();
    let as_typed = dir.join("sub").join("..").join("a.drydock");

    let files = OpenFiles::default();
    files.add(vec![file]);
    assert_eq!(files.next(true, None), None, "loading the argument");
    assert_eq!(files.next(false, Some(&as_typed)), Some(Step::Raise));
    assert_eq!(files.next(false, Some(&as_typed)), None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn same_file_resolves_paths() {
    let dir = temp_dir("same");
    let a = dir.join("a.drydock");
    let sub = dir.join("sub");
    fs::create_dir(&sub).unwrap();
    let other = sub.join("a.drydock");
    fs::write(&a, b"same").unwrap();
    fs::write(&other, b"same").unwrap();

    assert!(same_file(&a, &a));
    assert!(same_file(&a, &sub.join("..").join("a.drydock")));
    assert!(!same_file(&a, &other), "same name and content, other file");

    let gone = dir.join("gone.drydock");
    assert!(same_file(&gone, &gone), "equal paths need no file");
    assert!(!same_file(&gone, &a));
    assert!(!same_file(&gone, &dir.join("gone2.drydock")));
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn same_file_follows_links() {
    let dir = temp_dir("links");
    let a = dir.join("a.drydock");
    let link = dir.join("link.drydock");
    fs::write(&a, b"x").unwrap();
    std::os::unix::fs::symlink(&a, &link).unwrap();
    assert!(same_file(&a, &link));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn clones_share_the_queue_across_threads() {
    fn shareable<T: Clone + Send + Sync + 'static>(_: &T) {}
    let files = OpenFiles::default();
    shareable(&files);
    let handler = files.clone();
    std::thread::spawn(move || handler.add(paths(&["/m/a.drydock"])))
        .join()
        .unwrap();
    assert!(files.is_waiting());
    assert_eq!(files.next(false, None), Some(Step::Raise));
    assert_eq!(files.next(false, None), open("/m/a.drydock"));
}

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace('\r', "")
}

/// eframe does not call `App::ui` while the window is minimized or covered, only `App::logic`,
/// so a queue read in `ui` would leave a double-clicked file waiting out of sight.
#[test]
fn the_app_reads_the_queue_in_logic() {
    let app = read("src/app.rs");
    let start = app
        .find("    fn logic(")
        .expect("app.rs implements eframe::App::logic");
    let body = &app[start..];
    let body = &body[..body.find("\n    }\n").expect("the end of logic")];
    assert!(body.contains("open_files"), "logic reads the queue: {body}");
    assert!(
        app.contains("set_open_files_handler"),
        "app.rs registers the handler (macOS only)"
    );
}

#[test]
fn the_winit_patch_is_marked_and_listed() {
    let vendor = "../../vendor/winit";
    let api = read(&format!("{vendor}/src/platform/macos.rs"));
    assert!(api.contains("pub fn set_open_files_handler"));
    let delegate = read(&format!("{vendor}/src/platform_impl/macos/app_state.rs"));
    assert!(delegate.contains("#[method(application:openURLs:)]"));
    for (file, text) in [("macos.rs", &api), ("app_state.rs", &delegate)] {
        assert!(
            text.contains("Local patch (Drydock, PATCHES.md)"),
            "{file}: the patch is marked"
        );
    }
    let patches = read(&format!("{vendor}/PATCHES.md"));
    for name in [
        "set_open_files_handler",
        "src/platform/macos.rs",
        "src/platform_impl/macos/app_state.rs",
        "NSURL",
    ] {
        assert!(patches.contains(name), "PATCHES.md names {name}");
    }
    assert!(
        !patches.contains("Five groups"),
        "the intro no longer miscounts the groups"
    );
}
