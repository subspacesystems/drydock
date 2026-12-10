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
    read(&app().join("../.github/workflows/macos-screenshots.yml"))
}

fn code(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_workflow_runs_on_main_and_by_hand_on_an_apple_silicon_runner() {
    let text = workflow();
    let c = code(&text);
    assert!(c.contains("branches: [main]"), "{c}");
    assert!(c.contains("workflow_dispatch"));
    assert!(!c.contains("pull_request") && !c.contains("schedule"));
    let runs_on: Vec<&str> = c
        .lines()
        .filter(|l| l.trim_start().starts_with("runs-on:"))
        .collect();
    assert_eq!(runs_on.len(), 1, "{runs_on:?}");
    let n: u32 = runs_on[0]
        .split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("macos-")
        .and_then(|n| n.parse().ok())
        .expect("macos-NN label");
    assert!(n >= 14);
    assert!(c.contains("contents: read"));
    assert!(c.contains("working-directory: app"));
    assert!(c.contains("timeout-minutes"));
    assert!(!c.contains("ubuntu") && !c.contains("osxcross") && !c.contains("zigbuild"));
}

#[test]
fn the_workflow_renders_the_set_and_always_uploads_what_exists() {
    let text = workflow();
    let c = code(&text);
    assert!(c.contains("--example mac_shots"), "{c}");
    assert!(c.contains("--locked"));
    // Without a Metal adapter the example exits 0 with a note and no PNGs; the job stays green
    // and the summary says so (the example prints the reason).
    assert!(c.contains("GITHUB_STEP_SUMMARY"), "{c}");
    let upload = c
        .split("- uses: actions/upload-artifact@")
        .nth(1)
        .expect("an upload-artifact step");
    let sha = upload.split_whitespace().next().unwrap();
    assert_eq!(sha.len(), 40);
    assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(
        read(&app().join("../.github/workflows/release.yml"))
            .contains(&format!("actions/upload-artifact@{sha}")),
        "use the SHA release.yml already pins"
    );
    let step: String = upload.lines().take(12).collect::<Vec<_>>().join("\n");
    assert!(step.contains("name: macos-screenshots"), "{step}");
    assert!(step.contains("retention-days: 14"), "{step}");
    assert!(step.contains("if-no-files-found: warn"), "{step}");
    assert!(step.contains("path:"), "{step}");
    let before = c.split("- uses: actions/upload-artifact@").next().unwrap();
    assert!(
        before
            .trim_end()
            .lines()
            .rev()
            .take(14)
            .any(|l| l.contains("if: always()") || l.contains("if: ${{ always() }}")),
        "the upload runs even when the render step failed: {step}"
    );
    assert!(
        !c.to_lowercase().contains("screencapture"),
        "the pictures are rendered, not captured from a window"
    );
}

#[test]
fn the_workflow_uses_the_same_toolchain_and_cache_steps_as_the_macos_job() {
    let c = code(&workflow());
    assert!(c.contains("rustup show active-toolchain || rustup toolchain install"));
    assert!(c.contains("Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0"));
    assert!(c.contains("actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"));
    assert!(c.contains("workspaces: app"));
    assert!(c.contains("cargo fetch --locked"));
}

#[test]
fn this_test_file_is_on_the_gpu_list() {
    let list = read(&app().join("packaging/macos/gpu-tests.txt"));
    assert!(
        list.lines().any(|l| l.trim() == "drydock/mac_screenshots"),
        "add drydock/mac_screenshots to gpu-tests.txt (m15-mac-ci's list)"
    );
}
