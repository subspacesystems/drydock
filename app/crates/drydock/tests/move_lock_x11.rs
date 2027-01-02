// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m22-snap-move-lock, real window: a rectangle is drawn, then moved with Move while the
//! right arrow locks red, and the saved file shows it moved along red only. Runs the real
//! binary under Xvfb (no window manager) with xdotool and `DRYDOCK_GUI_TESTS=1`; skips
//! itself otherwise. See docs/specs/m22-snap-move-lock.md.

use std::path::Path;
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

use drydock_kernel::format;
use drydock_kernel::model::Model;
use glam::DVec3;

fn tool(cmd: &str, args: &[&str]) -> Output {
    Command::new(cmd)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn windows(name: &str) -> Vec<String> {
    String::from_utf8_lossy(&tool("xdotool", &["search", "--name", name]).stdout)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(40);
    while Instant::now() < end {
        if ready() {
            return;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    panic!("timed out waiting for {what}");
}

fn title(id: &str) -> String {
    String::from_utf8_lossy(&tool("xdotool", &["getwindowname", id]).stdout)
        .trim()
        .to_owned()
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Width and height of a window.
fn size(id: &str) -> (i32, i32) {
    let out = tool("xdotool", &["getwindowgeometry", "--shell", id]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let value = |key: &str| -> i32 {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.trim().parse().ok())
            .unwrap_or_else(|| panic!("no {key} in {text}"))
    };
    (value("WIDTH="), value("HEIGHT="))
}

fn click_at(main: &str, x: i32, y: i32) {
    tool(
        "xdotool",
        &[
            "mousemove",
            "--window",
            main,
            &x.to_string(),
            &y.to_string(),
        ],
    );
    pause(300);
    tool("xdotool", &["click", "1"]);
    pause(300);
}

fn move_to(main: &str, x: i32, y: i32) {
    tool(
        "xdotool",
        &[
            "mousemove",
            "--window",
            main,
            &x.to_string(),
            &y.to_string(),
        ],
    );
    pause(500);
}

fn key(name: &str) {
    tool("xdotool", &["key", name]);
    pause(500);
}

/// Ctrl+S, then the file's four corners' centre.
fn saved_centre(main: &str, path: &Path) -> DVec3 {
    key("ctrl+s");
    wait_for("the saved title", || !title(main).contains('*'));
    let model = format::load(path).expect("the saved model loads");
    let points: Vec<DVec3> = model
        .root()
        .geometry()
        .vertices()
        .map(|(_, vertex)| vertex.position)
        .collect();
    assert_eq!(points.len(), 4, "the rectangle: {points:?}");
    points.iter().copied().sum::<DVec3>() / 4.0
}

#[test]
fn the_right_arrow_keeps_a_move_on_the_red_axis() {
    if std::env::var_os("DRYDOCK_GUI_TESTS").is_none() {
        eprintln!("skipped: DRYDOCK_GUI_TESTS is unset");
        return;
    }
    let dir = std::env::temp_dir().join(format!("drydock-move-lock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join("movelock.drydock");
    format::save(&Model::new(), &path).expect("an empty model saves");
    let _app = Kill(
        Command::new(env!("CARGO_BIN_EXE_drydock"))
            .arg(&path)
            .spawn()
            .expect("drydock starts"),
    );
    let name = "^movelock.drydock.* - Drydock$";
    wait_for("the main window", || windows(name).len() == 1);
    let main = windows(name)[0].clone();
    pause(1500);

    let (w, h) = size(&main);
    tool("xdotool", &["windowfocus", "--sync", &main]);
    key("r");
    click_at(&main, w / 2 - 60, h / 2);
    click_at(&main, w / 2 + 60, h / 2 + 40);
    wait_for("the rectangle", || title(&main).contains('*'));
    let before = saved_centre(&main, &path);

    // Move picks the face under the first click; the second is well off the red axis.
    key("m");
    click_at(&main, w / 2, h / 2 + 20);
    key("Right");
    move_to(&main, w / 2 + 90, h / 2 - 90);
    click_at(&main, w / 2 + 90, h / 2 - 90);
    wait_for("the move", || title(&main).contains('*'));
    let moved = saved_centre(&main, &path) - before;

    let _ = std::fs::remove_dir_all(&dir);
    assert!(moved.x.abs() > 0.01, "it moved: {moved:?}");
    assert!(
        moved.y.abs() < 1e-6 && moved.z.abs() < 1e-6,
        "along red only: {moved:?}"
    );
}
