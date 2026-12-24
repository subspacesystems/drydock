// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Small helpers shared by more than one module of the app
//! (`docs/specs/m17-dedup-app.md`).

use eframe::egui;

/// Runs `program` with `args` and returns what it wrote to standard output. `None` when it
/// can't be started, exits unsuccessfully or is still running after `timeout` (it is then
/// killed). Standard error is discarded.
#[cfg(target_os = "linux")]
pub fn command_output(
    program: &str,
    args: &[&str],
    timeout: std::time::Duration,
) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut text = String::new();
                child.stdout.take()?.read_to_string(&mut text).ok()?;
                return Some(text);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// [`command_output`] of `gdbus`: how the app asks the desktop portal a question.
#[cfg(target_os = "linux")]
pub fn gdbus_output(args: &[&str], timeout: std::time::Duration) -> Option<String> {
    command_output("gdbus", args, timeout)
}

/// An info window's name field: `label`, then a one-line text field over `text` that takes
/// the rest of the row and is labelled by it. Returns the text field's response.
pub fn name_field(ui: &mut egui::Ui, label: &str, text: &mut String) -> egui::Response {
    ui.horizontal(|ui| {
        let label = ui.label(label);
        ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY))
            .labelled_by(label.id)
    })
    .inner
}

/// Whether Escape was pressed in the text field behind `response`, which has the focus or
/// lost it this frame.
pub fn field_escape(ui: &egui::Ui, response: &egui::Response) -> bool {
    (response.has_focus() || response.lost_focus())
        && ui.input(|input| input.key_pressed(egui::Key::Escape))
}
