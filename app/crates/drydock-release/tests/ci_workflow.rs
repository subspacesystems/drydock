// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Text checks of `.github/workflows/ci.yml`'s `advisories` job. The oracle cannot run GitHub
//! Actions; the real proof is the next main run's advisories job.

use std::path::PathBuf;

/// The `advisories:` job's text (from its header to the next top-level job), or `None` when the
/// workflow file is not in this checkout.
fn advisories_job() -> Option<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.github/workflows/ci.yml");
    let text = std::fs::read_to_string(path).ok()?;
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let top_level_job = line.starts_with("  ")
            && !line.starts_with("   ")
            && line.trim_end().ends_with(':')
            && !line.trim_start().starts_with('#');
        if top_level_job {
            if inside {
                break;
            }
            inside = line.trim() == "advisories:";
        }
        if inside {
            out.push(line);
        }
    }
    (!out.is_empty()).then(|| out.join("\n"))
}

fn job() -> Option<String> {
    let j = advisories_job();
    if j.is_none()
        && std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.github")
            .exists()
    {
        panic!("ci.yml has no advisories job");
    }
    j
}

#[test]
fn install_replaces_a_cached_binary() {
    let Some(job) = job() else { return };
    let install = job
        .lines()
        .find(|l| l.contains("cargo install"))
        .expect("an install line");
    assert!(
        install.contains("--force"),
        "install must pass --force: {install}"
    );
    assert!(install.contains("--locked"), "{install}");
    assert!(install.contains("cargo-deny"), "{install}");
    assert!(
        install.contains("--version \"$CARGO_DENY_VERSION\""),
        "pin kept: {install}"
    );
}

#[test]
fn probe_runs_the_binary_not_the_cargo_proxy() {
    let Some(job) = job() else { return };
    assert!(
        !job.contains("cargo deny --version"),
        "probe must not go through cargo"
    );
    let probe = job
        .lines()
        .find(|l| l.contains("--version") && l.contains("grep"))
        .expect("a probe line");
    assert!(
        probe.contains("cargo-deny\" --version") || probe.contains("cargo-deny --version"),
        "probe must run the cargo-deny binary itself: {probe}"
    );
    assert!(probe.contains("$CARGO_DENY_VERSION"), "{probe}");
}

#[test]
fn toolchain_is_installed_before_the_cargo_deny_step() {
    let Some(job) = job() else { return };
    let tool = job
        .find("rustup show active-toolchain || rustup toolchain install")
        .expect("a toolchain step");
    let step = job.find("name: cargo-deny").expect("the cargo-deny step");
    assert!(tool < step, "toolchain step must come first");
}

#[test]
fn advisories_step_unchanged_and_never_ignores() {
    let Some(job) = job() else { return };
    assert!(
        job.contains("run: cargo deny --workspace --manifest-path Cargo.toml check advisories")
    );
    assert!(!job.contains("--ignore"), "no advisory ignores");
    assert!(job.contains("path: ~/.cargo/bin/cargo-deny"), "cache kept");
}
