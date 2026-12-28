// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The macOS screenshot set (`docs/specs/m15-mac-screenshots.md`): the manifest, the index page,
//! the rendering through egui_kittest's wgpu renderer (skipped without a usable adapter), and the
//! workflow that uploads the PNGs. Needs the `wgpu` feature of `egui_kittest` (dev-dependency).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use drydock::screenshots::{SHOTS, Shot, index_markdown, shot_ui};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// ---- the manifest and the index ------------------------------------------------------------

#[test]
fn the_set_covers_the_main_window_menus_and_main_dialogs() {
    let names: Vec<&str> = SHOTS.iter().map(|s| s.name).collect();
    for needle in [
        "main-window",
        "file-menu",
        "edit-menu",
        "materials",
        "entity-info",
        "cut-list",
        "stock",
        "print-setup",
        "about",
    ] {
        assert!(
            names.iter().any(|n| n.ends_with(needle)),
            "no shot for {needle}: {names:?}"
        );
    }
}

#[test]
fn names_are_ordered_unique_file_stems_and_sizes_are_sane() {
    let mut seen = HashSet::new();
    let mut last = String::new();
    for s in SHOTS {
        let (num, rest) = s.name.split_at(2);
        assert!(num.chars().all(|c| c.is_ascii_digit()), "{}", s.name);
        assert!(rest.starts_with('-') && rest.len() > 1, "{}", s.name);
        assert!(
            s.name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{}",
            s.name
        );
        assert!(seen.insert(s.name), "duplicate {}", s.name);
        assert!(s.name > last.as_str(), "{} is out of order", s.name);
        last = s.name.to_string();
        assert!(!s.title.trim().is_empty());
        assert!(!s.title.contains('\n'));
        assert!((300..=1920).contains(&s.size.0), "{} width", s.name);
        assert!((300..=1200).contains(&s.size.1), "{} height", s.name);
    }
}

#[test]
fn the_index_lists_every_shot_in_order() {
    let text = index_markdown();
    assert!(text.starts_with("# "), "{text}");
    let items: Vec<&str> = text.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(items.len(), SHOTS.len(), "{text}");
    for (line, s) in items.iter().zip(SHOTS) {
        assert_eq!(*line, format!("- {}.png: {}", s.name, s.title));
    }
    assert!(text.ends_with('\n'));
    assert_eq!(text, index_markdown(), "deterministic");
}

// ---- rendering -----------------------------------------------------------------------------

fn render(shot: &Shot) -> image::RgbaImage {
    let shot = *shot;
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(shot.size.0 as f32, shot.size.1 as f32))
        .with_pixels_per_point(2.0)
        .wgpu()
        .build_ui(move |ui| shot_ui(&shot, ui));
    h.run();
    for label in shot.click {
        h.get_by_label(label).click();
        h.run();
    }
    h.render().unwrap_or_else(|e| panic!("{}: {e}", shot.name))
}

/// A usable adapter and device, found the way the renderer does (a Mac runner may have none).
fn have_adapter() -> bool {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    pollster::block_on(async {
        let Ok(adapter) = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
        else {
            return false;
        };
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .is_ok()
    })
}

fn distinct_colors(img: &image::RgbaImage) -> usize {
    img.pixels().map(|p| p.0).collect::<HashSet<_>>().len()
}

#[test]
fn every_shot_renders_at_retina_size_and_is_not_blank() {
    if !have_adapter() {
        eprintln!("skipped: no usable graphics adapter");
        return;
    }
    let mut hashes = HashSet::new();
    for shot in SHOTS {
        let img = render(shot);
        assert_eq!(
            (img.width(), img.height()),
            (shot.size.0 * 2, shot.size.1 * 2),
            "{}",
            shot.name
        );
        assert!(
            distinct_colors(&img) >= 12,
            "{} looks blank ({} colors)",
            shot.name,
            distinct_colors(&img)
        );
        assert!(
            hashes.insert(img.as_raw().clone()),
            "{} is identical to an earlier shot",
            shot.name
        );
    }
}

#[test]
fn the_menu_shots_differ_from_the_plain_main_window() {
    if !have_adapter() {
        eprintln!("skipped: no usable graphics adapter");
        return;
    }
    let plain = render(&SHOTS[0]);
    for shot in SHOTS.iter().filter(|s| !s.click.is_empty()) {
        assert_ne!(render(shot).as_raw(), plain.as_raw(), "{}", shot.name);
    }
}

#[test]
fn rendering_twice_gives_the_same_picture() {
    if !have_adapter() {
        eprintln!("skipped: no usable graphics adapter");
        return;
    }
    let cut_list = SHOTS.iter().find(|s| s.name.ends_with("cut-list")).unwrap();
    assert_eq!(render(cut_list).as_raw(), render(cut_list).as_raw());
}

// ---- the example and the workflow ------------------------------------------------------------

#[test]
fn the_example_exists_and_takes_the_output_directory() {
    let text = read(&app().join("crates/drydock/examples/mac_shots.rs"));
    assert!(text.contains("SHOTS") && text.contains("index_markdown"));
    assert!(
        text.contains("index.md"),
        "writes the index next to the PNGs"
    );
    assert!(
        text.contains("args"),
        "the output directory is the first argument"
    );
}

fn workflow() -> String {
    read(&app().join("../.github/workflows/macos.yml"))
}

fn code(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The one step of the workflow that contains `what`.
fn step_with(what: &str) -> String {
    let c = code(&workflow());
    let found: Vec<&str> = c
        .split("\n      - ")
        .skip(1)
        .filter(|s| s.contains(what))
        .collect();
    assert_eq!(found.len(), 1, "one step with {what:?}: {found:?}");
    found[0].to_string()
}

#[test]
fn the_macos_workflow_renders_the_set_and_uploads_what_exists() {
    let render = step_with("--example mac_shots");
    assert!(render.contains("--locked"), "{render}");
    // Without a Metal adapter the example exits 0 with a note and no PNGs; the job stays green
    // and the summary says so (the example prints the reason).
    assert!(render.contains("GITHUB_STEP_SUMMARY"), "{render}");
    assert!(
        render.contains("SHOT_DIR: ${{ runner.temp }}/shots"),
        "{render}"
    );
    let upload = step_with("name: macos-screenshots");
    assert!(upload.contains("actions/upload-artifact@"), "{upload}");
    assert!(upload.contains("if-no-files-found: warn"), "{upload}");
    assert!(
        !code(&workflow()).to_lowercase().contains("screencapture"),
        "the pictures are rendered, not captured from a window"
    );
}

#[test]
fn this_test_file_is_on_the_gpu_list() {
    let list = read(&app().join("packaging/macos/gpu-tests.txt"));
    assert!(
        list.lines().any(|l| l.trim() == "drydock/mac_screenshots"),
        "add drydock/mac_screenshots to gpu-tests.txt (m15-mac-ci's list)"
    );
}
