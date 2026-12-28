// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m8-guide-help: finding and opening the bundled guide, with a stub browser launcher.
//! See docs/specs/m8-guide-help.md.

use drydock::guide_help::{
    BrowserLauncher, GUIDE_INDEX, browser_command, find_guide, guide_candidates, open_guide,
};
use drydock::input::{Action, Modifiers, key};
use drydock::look::Os;
use drydock::viewstate::{Effect, ViewState};
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Stub {
    opened: RefCell<Vec<PathBuf>>,
    fail: Option<&'static str>,
}

impl BrowserLauncher for Stub {
    fn open(&self, page: &Path) -> Result<(), String> {
        self.opened.borrow_mut().push(page.to_path_buf());
        match self.fail {
            Some(reason) => Err(reason.to_owned()),
            None => Ok(()),
        }
    }
}

#[test]
fn installed_layout_comes_first() {
    let c = guide_candidates(Some(Path::new("/opt/drydock")));
    assert_eq!(c[0], Path::new("/opt/drydock/guide").join(GUIDE_INDEX));
    assert!(c.len() >= 3, "the system layout and a dev fallback follow");
}

#[test]
fn system_layout_is_second() {
    let c = guide_candidates(Some(Path::new("/usr/bin")));
    assert_eq!(
        c[1],
        Path::new("/usr/bin/../share/doc/drydock/guide").join(GUIDE_INDEX)
    );
    assert_eq!(c.len(), 3);
}

/// A fresh empty directory under the system temp dir, removed by the caller.
fn temp_tree(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("drydock-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn write_page(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(GUIDE_INDEX), "<html></html>").unwrap();
}

#[test]
fn finds_the_guide_in_a_system_prefix_tree() {
    let root = temp_tree("guide-sys");
    std::fs::create_dir_all(root.join("usr/bin")).unwrap();
    write_page(&root.join("usr/share/doc/drydock/guide"));
    let c = guide_candidates(Some(&root.join("usr/bin")));
    let found = find_guide(&c, |p| p.is_file() && p.starts_with(&root));
    let found = found.expect("the system guide is found from usr/bin");
    assert!(found.ends_with(Path::new("share/doc/drydock/guide").join(GUIDE_INDEX)));
    assert!(found.is_file());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn tarball_layout_beats_the_system_layout() {
    let root = temp_tree("guide-both");
    std::fs::create_dir_all(root.join("usr/bin")).unwrap();
    write_page(&root.join("usr/share/doc/drydock/guide"));
    write_page(&root.join("usr/bin/guide"));
    let c = guide_candidates(Some(&root.join("usr/bin")));
    let found = find_guide(&c, |p| p.is_file() && p.starts_with(&root)).unwrap();
    assert_eq!(found, root.join("usr/bin/guide").join(GUIDE_INDEX));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn dev_fallback_is_the_guide_the_build_made() {
    // The build script builds docs/guide into $OUT_DIR/guide and exports it as DRYDOCK_DEV_GUIDE.
    let dev = PathBuf::from(env!("DRYDOCK_DEV_GUIDE"));
    let c = guide_candidates(None);
    assert_eq!(c, vec![dev.join(GUIDE_INDEX)]);
    let c = guide_candidates(Some(Path::new("/opt/drydock")));
    assert_eq!(c.len(), 3);
    assert_eq!(c[2], dev.join(GUIDE_INDEX));
    let text = c[2].to_string_lossy().replace('\\', "/");
    assert!(!text.contains("../../target"), "{text}");
}

#[test]
fn find_guide_takes_the_first_existing() {
    let c = vec![
        PathBuf::from("/a/index.html"),
        PathBuf::from("/b/index.html"),
        PathBuf::from("/c/index.html"),
    ];
    let found = find_guide(&c, |p| p != Path::new("/a/index.html"));
    assert_eq!(found, Some(PathBuf::from("/b/index.html")));
    assert_eq!(find_guide(&c, |_| false), None);
    assert_eq!(find_guide(&[], |_| true), None);
}

#[test]
fn browser_commands_per_os() {
    let page = Path::new("/g/index.html");
    let (prog, args) = browser_command(Os::Linux, page);
    assert_eq!(prog, "xdg-open");
    assert_eq!(args, vec![OsString::from("/g/index.html")]);
    let (prog, args) = browser_command(Os::Mac, page);
    assert_eq!(prog, "open");
    assert_eq!(args, vec![OsString::from("/g/index.html")]);
    let (prog, args) = browser_command(Os::Windows, Path::new("C:\\D\\guide\\index.html"));
    assert_eq!(prog, "cmd");
    assert_eq!(
        args,
        vec![
            OsString::from("/C"),
            OsString::from("start"),
            OsString::from(""),
            OsString::from("C:\\D\\guide\\index.html"),
        ]
    );
}

#[test]
fn opens_the_found_page() {
    let stub = Stub::default();
    let c = vec![
        PathBuf::from("/x/index.html"),
        PathBuf::from("/y/index.html"),
    ];
    let msg = open_guide(&c, |p| p == Path::new("/y/index.html"), &stub);
    assert_eq!(*stub.opened.borrow(), vec![PathBuf::from("/y/index.html")]);
    assert!(msg.contains("User Guide"), "{msg}");
    assert!(!msg.to_lowercase().contains("modeler"), "{msg}");
}

#[test]
fn missing_guide_gives_a_message_and_launches_nothing() {
    let stub = Stub::default();
    let c = vec![PathBuf::from("/x/index.html")];
    let msg = open_guide(&c, |_| false, &stub);
    assert!(stub.opened.borrow().is_empty());
    assert!(msg.contains("User Guide"), "{msg}");
    assert!(msg.contains("not found"), "{msg}");
}

#[test]
fn launcher_failure_is_reported() {
    let stub = Stub {
        fail: Some("no browser"),
        ..Stub::default()
    };
    let c = vec![PathBuf::from("/x/index.html")];
    let msg = open_guide(&c, |_| true, &stub);
    assert_eq!(stub.opened.borrow().len(), 1);
    assert!(msg.contains("no browser"), "{msg}");
    assert!(msg.contains("User Guide"), "{msg}");
}

#[test]
fn f1_is_the_guide_key() {
    let none = Modifiers::default();
    assert_eq!(key("F1", none), Some(Action::UserGuide));
    let shift = Modifiers {
        shift: true,
        ..none
    };
    assert_eq!(key("F1", shift), None);
}

#[test]
fn the_action_becomes_an_effect() {
    let mut view = ViewState::new();
    assert_eq!(
        view.apply(Action::UserGuide, (800.0, 600.0)),
        Effect::UserGuide
    );
}

// m18-mac-guide: inside Drydock.app the program is in Contents/MacOS and the guide in
// Contents/Resources/guide. See docs/specs/m18-mac-guide.md. Lookups are limited to the temp
// tree (or a made-up path), so the build's own guide cannot stand in for the bundled one.

#[test]
fn bundle_guide_comes_first_in_a_bundle() {
    let exe_dir = Path::new("/Applications/Drydock.app/Contents/MacOS");
    let c = guide_candidates(Some(exe_dir));
    assert_eq!(
        c[0],
        Path::new("/Applications/Drydock.app/Contents/Resources/guide").join(GUIDE_INDEX)
    );
    assert_eq!(c[1], exe_dir.join("guide").join(GUIDE_INDEX));
    assert_eq!(c.len(), 4, "{c:?}");
    assert_eq!(c[3], Path::new(env!("DRYDOCK_DEV_GUIDE")).join(GUIDE_INDEX));
}

#[test]
fn the_guide_is_found_in_a_bundle_tree() {
    // A space in the path, and a bundle the user renamed.
    let root = temp_tree("guide-bundle");
    let contents = root.join("My Apps/Drydock 2.app/Contents");
    std::fs::create_dir_all(contents.join("MacOS")).unwrap();
    write_page(&contents.join("Resources/guide"));
    let c = guide_candidates(Some(&contents.join("MacOS")));
    let stub = Stub::default();
    let message = open_guide(&c, |p| p.is_file() && p.starts_with(&root), &stub);
    let page = contents.join("Resources/guide").join(GUIDE_INDEX);
    assert_eq!(*stub.opened.borrow(), vec![page], "{message}");
    assert_eq!(message, "Opened the Drydock User Guide in your browser.");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn only_a_contents_macos_folder_counts_as_a_bundle() {
    for dir in [
        "/opt/MacOS",
        "/opt/Contents",
        "/opt/Contents/bin",
        "/opt/Contents/MacOS/x",
    ] {
        let c = guide_candidates(Some(Path::new(dir)));
        assert_eq!(c.len(), 3, "{dir}: {c:?}");
        assert_eq!(c[0], Path::new(dir).join("guide").join(GUIDE_INDEX));
    }
}
