// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The helpers shared inside the app crate (`docs/specs/m17-dedup-app.md`).

use std::path::Path;

use drydock::helpers::{field_escape, name_field};
use eframe::egui;
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

#[derive(Default)]
struct Fields {
    first: String,
    second: String,
    first_escaped: bool,
    second_escaped: bool,
    room_right_of_first: f32,
}

fn fields() -> Harness<'static, Fields> {
    Harness::new_ui_state(
        |ui, state: &mut Fields| {
            let right = ui.max_rect().right();
            let first = name_field(ui, "Name", &mut state.first);
            state.room_right_of_first = right - first.rect.right();
            state.first_escaped |= field_escape(ui, &first);
            let second = name_field(ui, "Definition", &mut state.second);
            state.second_escaped |= field_escape(ui, &second);
        },
        Fields::default(),
    )
}

#[test]
fn a_name_field_is_labelled_and_edits_its_text() {
    let mut h = fields();
    h.get_by_label("Name");
    h.get_by_role_and_label(Role::TextInput, "Definition")
        .click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Definition")
        .type_text("Leg");
    h.run();
    assert_eq!(h.state().second, "Leg");
    assert_eq!(h.state().first, "");
}

#[test]
fn a_name_field_takes_the_rest_of_the_row() {
    let mut h = fields();
    h.run();
    let room = h.state().room_right_of_first;
    assert!(room.abs() < 12.0, "{room} points left beside the field");
}

#[test]
fn escape_counts_only_for_the_field_it_was_pressed_in() {
    let mut h = fields();
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run();
    assert!(!h.state().first_escaped);
    h.key_press(Key::Escape);
    h.run();
    assert!(h.state().first_escaped);
    assert!(!h.state().second_escaped);
}

#[test]
fn escape_with_no_field_focused_counts_for_none() {
    let mut h = fields();
    h.key_press(Key::Escape);
    h.run();
    assert!(!h.state().first_escaped);
    assert!(!h.state().second_escaped);
}

#[cfg(target_os = "linux")]
mod commands {
    use std::time::{Duration, Instant};

    use drydock::helpers::command_output;

    const LONG: Duration = Duration::from_secs(10);

    #[test]
    fn output_of_a_successful_command() {
        let out = command_output("sh", &["-c", "printf 'one\\ntwo\\n'"], LONG);
        assert_eq!(out.as_deref(), Some("one\ntwo\n"));
    }

    #[test]
    fn standard_error_is_not_part_of_the_output() {
        let out = command_output("sh", &["-c", "echo out; echo err >&2"], LONG);
        assert_eq!(out.as_deref(), Some("out\n"));
    }

    #[test]
    fn a_failing_command_gives_nothing() {
        assert_eq!(
            command_output("sh", &["-c", "echo partial; exit 1"], LONG),
            None
        );
    }

    #[test]
    fn a_program_that_is_not_there_gives_nothing() {
        assert_eq!(command_output("drydock-no-such-program", &[], LONG), None);
    }

    #[test]
    fn a_command_that_runs_too_long_is_given_up_on() {
        let start = Instant::now();
        let out = command_output("sleep", &["30"], Duration::from_millis(200));
        assert_eq!(out, None);
        assert!(start.elapsed() >= Duration::from_millis(200));
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}

/// The `.rs` files under `dir` that define a function called `name`.
fn defining_files(dir: &Path, name: &str, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("source directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            defining_files(&path, name, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("source file");
            let definitions = text.matches(&format!("fn {name}(")).count();
            let file = path.file_name().expect("file name").to_string_lossy();
            found.extend(std::iter::repeat_n(file.into_owned(), definitions));
        }
    }
}

#[test]
fn each_helper_is_defined_once_in_the_app_crate() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for name in ["gdbus_output", "name_field", "field_escape"] {
        let mut found = Vec::new();
        defining_files(&src, name, &mut found);
        assert_eq!(found, ["helpers.rs"], "definitions of {name}");
    }
}
