// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Lists the graphics adapters wgpu finds and whether a device can be requested
//! (`docs/specs/m15-mac-ci.md`). The macOS CI job runs this to learn whether the runner VM has a
//! usable Metal device: it prints the report, writes `gpu=true|false` to `$GITHUB_OUTPUT` and the
//! report to `$GITHUB_STEP_SUMMARY` when those are set, and exits 0 either way.

use std::fs::OpenOptions;
use std::io::Write;

use drydock_render::gpu_report::probe_gpu;

fn main() {
    let report = probe_gpu();
    let text = report.text();
    print!("{text}");

    if let Ok(path) = std::env::var("GITHUB_OUTPUT") {
        append(&path, &report.github_output());
    }
    if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") {
        append(&path, "### Graphics adapters\n\n");
        append(&path, &text);
    }
}

/// Appends `text` to `path`, ignoring a missing file or write error: the example exits 0 either way.
fn append(path: &str, text: &str) {
    if let Ok(mut file) = OpenOptions::new().append(true).open(path) {
        let _ = file.write_all(text.as_bytes());
    }
}
