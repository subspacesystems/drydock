// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m17-split-app-files, real window: opening the file named on the command line shows it and
//! lists it in the recent files, and Ctrl+S writes it. Holds before and after the move. Runs
//! the binary under Xvfb with xdotool and `DRYDOCK_GUI_TESTS=1`; skips itself otherwise.

use std::path::Path;
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

use drydock::recent::{RecentFiles, recent_file};

fn tool(args: &[&str]) -> Output {
    Command::new("xdotool")
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("xdotool: {e}"))
}

fn windows(name: &str) -> Vec<String> {
    String::from_utf8_lossy(&tool(&["search", "--name", name]).stdout)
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

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_file_opened_at_startup_is_listed_as_recent_and_saves() {
    if std::env::var_os("DRYDOCK_GUI_TESTS").is_none() {
        eprintln!("skipped: DRYDOCK_GUI_TESTS is unset");
        return;
    }
    let dir = std::env::temp_dir().join(format!("m17-files-x11-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("m17-window.drydock");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slab.drydock");
    std::fs::copy(fixture, &file).unwrap();
    let vars = [
        ("HOME", dir.join("home")),
        ("XDG_CONFIG_HOME", dir.join("config")),
    ];
    let store = recent_file(|name| {
        vars.iter()
            .find(|(var, _)| *var == name)
            .map(|(_, value)| value.clone().into_os_string())
    })
    .unwrap();

    let _app = Kill(
        Command::new(env!("CARGO_BIN_EXE_drydock"))
            .arg(&file)
            .envs(vars.clone())
            .spawn()
            .expect("drydock starts"),
    );
    let title = "^m17-window.drydock - Drydock$";
    wait_for("the opened file's window", || windows(title).len() == 1);
    let main = windows(title)[0].clone();
    wait_for("the recent list", || {
        RecentFiles::load(&store).paths().contains(&file)
    });
    std::thread::sleep(Duration::from_millis(1500));

    std::fs::remove_file(&file).unwrap();
    tool(&["windowfocus", "--sync", &main]);
    tool(&["key", "ctrl+s"]);
    wait_for("Ctrl+S to write the file", || file.is_file());
}
