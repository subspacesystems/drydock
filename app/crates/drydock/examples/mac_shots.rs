// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Renders the macOS screenshot set with egui_kittest's wgpu renderer
//! (`docs/specs/m15-mac-screenshots.md`). The first argument is the output directory.

use std::path::Path;

use drydock::screenshots::{SHOTS, index_markdown, shot_ui};
use drydock_render::gpu_report::probe_gpu;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let output = args
        .get(1)
        .ok_or_else(|| "usage: mac_shots OUTPUT_DIR".to_string())?;
    let report = probe_gpu();
    if !report.usable {
        println!("no usable graphics adapter: no screenshots");
        print!("{}", report.text());
        return Ok(());
    }

    let output = Path::new(output);
    std::fs::create_dir_all(output).map_err(|error| format!("{}: {error}", output.display()))?;

    let mut failed = Vec::new();
    for shot in SHOTS {
        let shot = *shot;
        let rendered = render_shot(&shot);
        match rendered {
            Ok(image) => {
                let path = output.join(format!("{}.png", shot.name));
                if let Err(error) = image.save(&path) {
                    eprintln!("{}: couldn't save {}: {error}", shot.name, path.display());
                    failed.push(shot.name);
                }
            }
            Err(error) => {
                eprintln!("{}: {error}", shot.name);
                failed.push(shot.name);
            }
        }
    }
    let index = output.join("index.md");
    std::fs::write(&index, index_markdown())
        .map_err(|error| format!("{}: {error}", index.display()))?;
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("failed to render: {}", failed.join(", ")))
    }
}

fn render_shot(shot: &drydock::screenshots::Shot) -> Result<image::RgbaImage, String> {
    let shot = *shot;
    let mut harness = Harness::builder()
        .with_size(eframe::egui::vec2(shot.size.0 as f32, shot.size.1 as f32))
        .with_pixels_per_point(2.0)
        .wgpu()
        .build_ui(move |ui| shot_ui(&shot, ui));
    harness.run();
    for label in shot.click {
        harness.get_by_label(label).click();
        harness.run();
    }
    harness.render()
}
