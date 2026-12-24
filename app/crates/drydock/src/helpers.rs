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
    let _ = (program, args, timeout);
    unimplemented!()
}

/// [`command_output`] of `gdbus`: how the app asks the desktop portal a question.
#[cfg(target_os = "linux")]
pub fn gdbus_output(args: &[&str], timeout: std::time::Duration) -> Option<String> {
    command_output("gdbus", args, timeout)
}

/// An info window's name field: `label`, then a one-line text field over `text` that takes
/// the rest of the row and is labelled by it. Returns the text field's response.
pub fn name_field(ui: &mut egui::Ui, label: &str, text: &mut String) -> egui::Response {
    let _ = (ui, label, text);
    unimplemented!()
}

/// Whether Escape was pressed in the text field behind `response`, which has the focus or
/// lost it this frame.
pub fn field_escape(ui: &egui::Ui, response: &egui::Response) -> bool {
    let _ = (ui, response);
    unimplemented!()
}
