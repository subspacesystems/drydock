// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m22-snap-hover-tools, real window: a slanted line is drawn, then a second one that hovers
//! the first and ends near its parallel; the saved file has two exactly parallel edges. Runs
//! the real binary under Xvfb (no window manager) with xdotool and `DRYDOCK_GUI_TESTS=1`;
//! skips itself otherwise.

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

#[test]
fn a_hovered_line_gives_a_parallel_line() {
    if std::env::var_os("DRYDOCK_GUI_TESTS").is_none() {
        eprintln!("skipped: DRYDOCK_GUI_TESTS is unset");
        return;
    }
    let dir = std::env::temp_dir().join(format!("drydock-edge-ref-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join("edgeref.drydock");
    format::save(&Model::new(), &path).expect("an empty model saves");
    let _app = Kill(
        Command::new(env!("CARGO_BIN_EXE_drydock"))
            .arg(&path)
            .spawn()
            .expect("drydock starts"),
    );
    let name = "^edgeref.drydock.* - Drydock$";
    wait_for("the main window", || windows(name).len() == 1);
    let main = windows(name)[0].clone();
    pause(1500);

    let (w, h) = size(&main);
    let (x, y) = (w / 2, h / 2);
    tool("xdotool", &["windowfocus", "--sync", &main]);
    // Top view, parallel projection: parallel on screen is parallel in the model.
    key("F3");
    key("shift+p");

    // The first line, 160 right and 60 down.
    key("l");
    click_at(&main, x - 80, y - 90);
    click_at(&main, x + 80, y - 30);
    key("Escape");

    // The second starts below, hovers the first at a quarter of its length, and ends 4 px
    // off the parallel through its start.
    click_at(&main, x - 80, y + 40);
    move_to(&main, x - 40, y - 75);
    move_to(&main, x + 80, y + 104);
    click_at(&main, x + 80, y + 104);
    wait_for("the lines", || title(&main).contains('*'));
    key("ctrl+s");
    wait_for("the saved title", || !title(&main).contains('*'));

    let model = format::load(&path).expect("the saved model loads");
    let ctx = model.root().geometry();
    let at = |id| ctx.vertex(id).expect("a vertex").position;
    let directions: Vec<DVec3> = ctx
        .edges()
        .map(|(_, edge)| (at(edge.ends[1]) - at(edge.ends[0])).normalize())
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(directions.len(), 2, "{directions:?}");
    assert!(
        directions[0].cross(directions[1]).length() < 1e-9,
        "parallel: {directions:?}"
    );
}
