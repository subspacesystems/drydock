// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The adapter report the macOS CI job prints (`docs/specs/m15-mac-ci.md`).

use drydock_dae::FlatScene;
use drydock_render::gpu_report::{GpuReport, adapter_line, probe_gpu};
use drydock_render::{Style, render_headless};
use drydock_view::{Camera, Projection, StandardView};
use glam::DVec3;

#[test]
fn adapter_line_names_the_adapter_backend_and_type() {
    assert_eq!(
        adapter_line("Apple M1 (virtual)", "Metal", "IntegratedGpu"),
        "adapter: Apple M1 (virtual) [Metal, IntegratedGpu]"
    );
}

#[test]
fn text_lists_each_adapter_then_the_verdict() {
    let report = GpuReport {
        adapters: vec![
            adapter_line("A", "Metal", "IntegratedGpu"),
            adapter_line("B", "Vulkan", "Cpu"),
        ],
        usable: true,
    };
    let lines: Vec<String> = report.text().lines().map(str::to_string).collect();
    assert_eq!(
        lines,
        vec![
            "adapter: A [Metal, IntegratedGpu]",
            "adapter: B [Vulkan, Cpu]",
            "usable adapter: yes"
        ]
    );
}

#[test]
fn text_says_so_when_there_are_no_adapters() {
    let report = GpuReport {
        adapters: vec![],
        usable: false,
    };
    let lines: Vec<String> = report.text().lines().map(str::to_string).collect();
    assert_eq!(lines, vec!["no adapters found", "usable adapter: no"]);
}

#[test]
fn github_output_is_one_gpu_line() {
    let mut report = GpuReport {
        adapters: vec![],
        usable: true,
    };
    assert_eq!(report.github_output(), "gpu=true\n");
    report.usable = false;
    assert_eq!(report.github_output(), "gpu=false\n");
}

fn camera() -> Camera {
    let mut c = Camera {
        target: DVec3::ZERO,
        distance: 2.0,
        yaw: 0.0,
        pitch: 0.0,
        fov_y: 35f64.to_radians(),
        projection: Projection::Parallel,
    };
    c.set_standard_view(StandardView::Top);
    c
}

/// `usable` means exactly "the headless renderer gets a device": on a machine where the other
/// render tests run (lavapipe on Linux) it is true, and either way it agrees with them.
#[test]
fn probe_agrees_with_the_headless_renderer() {
    let report = probe_gpu();
    let rendered = render_headless(&FlatScene::default(), &camera(), 8, 8, &Style::default());
    assert_eq!(report.usable, rendered.is_ok(), "report: {}", report.text());
    if report.usable {
        assert!(!report.adapters.is_empty());
        assert!(report.adapters.iter().all(|l| l.starts_with("adapter: ")));
    }
    assert!(report.text().ends_with(if report.usable {
        "usable adapter: yes\n"
    } else {
        "usable adapter: no\n"
    }));
}
