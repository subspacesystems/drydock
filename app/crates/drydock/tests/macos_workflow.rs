// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The macOS CI workflow `.github/workflows/macos.yml`, its test runner
//! `packaging/macos/ci-test.sh` and the GPU test list `packaging/macos/gpu-tests.txt`
//! (`docs/specs/m15-mac-ci.md`; the `dmg` job: `docs/specs/m18-mac-ci-dmg.md`). Nobody can run the job from here, so these read the workflow as
//! text and run the script against a stub `cargo`; the real proof is the job on main.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn workflow() -> String {
    read(&app().join("../.github/workflows/macos.yml"))
}

fn ci_yml() -> String {
    read(&app().join("../.github/workflows/ci.yml"))
}

fn script() -> PathBuf {
    app().join("packaging/macos/ci-test.sh")
}

fn gpu_list_path() -> PathBuf {
    app().join("packaging/macos/gpu-tests.txt")
}

/// The lines of a top-level key's block (`on:`, `jobs:`), without the key line.
fn block(text: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with(&format!("{key}:")) {
            inside = true;
            continue;
        }
        if inside {
            if !line.is_empty() && !line.starts_with(' ') && !line.starts_with('#') {
                break;
            }
            out.push(line.to_string());
        }
    }
    assert!(inside, "no top-level `{key}:` in the workflow");
    out
}

/// The non-comment lines of the workflow.
fn code_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// The non-comment lines of one job under `jobs:`, without the job's own key line.
fn job(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in block(&workflow(), "jobs") {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let is_key = line.starts_with("  ") && !line.starts_with("   ");
        if is_key {
            inside = line.trim() == format!("{name}:");
        } else if inside {
            out.push(line);
        }
    }
    assert!(!out.is_empty(), "no `{name}` job");
    out
}

/// The steps of a job, each as its lines joined; a step starts at `      - `.
fn steps(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in job(name) {
        if line.starts_with("      - ") {
            out.push(line);
        } else if let Some(step) = out.last_mut() {
            step.push('\n');
            step.push_str(&line);
        }
    }
    out
}

/// The index of the one step of the `dmg` job that contains `what`.
fn dmg_step(what: &str) -> usize {
    let found: Vec<usize> = steps("dmg")
        .iter()
        .enumerate()
        .filter(|(_, s)| s.contains(what))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(found.len(), 1, "one dmg step with {what:?}: {found:?}");
    found[0]
}

// ---- the workflow --------------------------------------------------------------------------

#[test]
fn runs_on_pushes_to_main_and_by_hand_only() {
    let on = block(&workflow(), "on").join("\n");
    assert!(on.contains("push:"), "{on}");
    assert!(on.contains("branches: [main]"), "{on}");
    assert!(on.contains("workflow_dispatch"), "{on}");
    assert!(
        !on.contains("pull_request"),
        "macOS minutes cost 10x on a private repo: {on}"
    );
    assert!(!on.contains("schedule"), "{on}");
}

#[test]
fn two_macos_jobs_on_apple_silicon_images() {
    let text = workflow();
    let runs_on: Vec<String> = code_lines(&text)
        .into_iter()
        .filter(|l| l.trim_start().starts_with("runs-on:"))
        .collect();
    assert_eq!(
        runs_on.len(),
        2,
        "the test job and the dmg job: {runs_on:?}"
    );
    for name in ["macos", "dmg"] {
        let line = job(name)
            .into_iter()
            .find(|l| l.trim_start().starts_with("runs-on:"))
            .unwrap_or_else(|| panic!("{name} has no runs-on"));
        let label = line.split(':').nth(1).unwrap().trim().to_string();
        // macos-14 and newer are arm64; macos-13 is Intel and being retired;
        // -large/-xlarge/-intel labels cost more or are Intel.
        let num: u32 = label
            .strip_prefix("macos-")
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("runner label {label:?} should look like macos-15"));
        assert!(num >= 14, "{label}");
    }
    assert!(!text.contains("macos-13"));
    assert!(!text.contains("ubuntu"), "never cross-compile from Linux");
    assert!(
        !text.contains("osxcross") && !text.contains("zigbuild") && !text.contains("cargo-xwin"),
        "Apple's SDK is used on Apple hardware only"
    );
}

#[test]
fn every_action_is_pinned_to_a_sha_that_another_workflow_uses() {
    let ci = ci_yml();
    let release = read(&app().join("../.github/workflows/release.yml"));
    let mut uses = 0;
    for line in code_lines(&workflow()) {
        let Some(rest) = line
            .trim_start()
            .strip_prefix("- uses:")
            .or_else(|| line.trim_start().strip_prefix("uses:"))
        else {
            continue;
        };
        uses += 1;
        let rest = rest.trim();
        let (name, sha) = rest.split_once('@').unwrap_or_else(|| panic!("{line}"));
        let sha = sha.split_whitespace().next().unwrap();
        assert_eq!(sha.len(), 40, "{line}");
        assert!(sha.chars().all(|c| c.is_ascii_hexdigit()), "{line}");
        let pinned = format!("{name}@{sha}");
        assert!(
            ci.contains(&pinned) || release.contains(&pinned),
            "{pinned} is not a version ci.yml or release.yml already pins"
        );
    }
    assert!(uses >= 2, "checkout and rust-cache at least");
}

#[test]
fn checks_out_caches_and_fetches_like_the_other_jobs() {
    let text = workflow();
    assert!(text.contains("actions/checkout@"));
    assert!(text.contains("Swatinem/rust-cache@"));
    assert!(text.contains("workspaces: app"));
    assert!(
        text.contains("rust-toolchain.toml"),
        "the toolchain step names it"
    );
    assert!(text.contains("rustup show active-toolchain || rustup toolchain install"));
    assert!(text.contains("cargo fetch --locked"));
    let defaults = block(&text, "defaults").join("\n");
    assert!(defaults.contains("working-directory: app"), "{defaults}");
    assert!(text.contains("contents: read"));
}

#[test]
fn the_dmg_job_builds_both_apple_targets_in_release() {
    let lines = job("dmg");
    for target in ["aarch64-apple-darwin", "x86_64-apple-darwin"] {
        assert!(
            lines
                .iter()
                .any(|l| l.contains("rustup target add") && l.contains(target)),
            "rustup target add {target}"
        );
        let build = lines
            .iter()
            .find(|l| l.contains("cargo build") && l.contains(&format!("--target {target}")))
            .unwrap_or_else(|| panic!("no cargo build for {target}"));
        for part in ["--release", "--locked", "-p drydock "] {
            assert!(build.contains(part), "{part}: {build}");
        }
    }
    assert!(
        !job("macos").iter().any(|l| l.contains("cargo build")),
        "the dmg job's release builds replace the test job's debug builds"
    );
}

#[test]
fn the_dmg_job_is_independent_of_the_test_job_and_set_up_like_it() {
    let text = job("dmg").join("\n");
    assert!(
        !text.contains("needs:"),
        "a failing test must not hide the dmg"
    );
    assert!(text.contains("timeout-minutes: 90"), "{text}");
    for part in [
        "actions/checkout@",
        "Swatinem/rust-cache@",
        "workspaces: app",
        "rustup show active-toolchain || rustup toolchain install",
        "cargo fetch --locked",
    ] {
        assert!(text.contains(part), "{part}");
    }
}

#[test]
fn the_dmg_job_builds_the_guide_packs_checks_and_uploads_in_that_order() {
    let guide = dmg_step("-p drydock-guide");
    let arm = dmg_step("--target aarch64-apple-darwin");
    let intel = dmg_step("--target x86_64-apple-darwin");
    let pack = dmg_step("packaging/macos/dmg.sh");
    let check = dmg_step("packaging/macos/check-dmg.sh");
    let upload = dmg_step("actions/upload-artifact@");
    assert!(guide < pack && arm < pack && intel < pack);
    assert!(pack < check && check < upload);

    let steps = steps("dmg");
    assert!(steps[guide].contains("docs/guide"), "{}", steps[guide]);
    assert!(
        steps[guide].contains("$RUNNER_TEMP/guide"),
        "{}",
        steps[guide]
    );
    for part in ["\"$RUNNER_TEMP/dmg\"", "--guide \"$RUNNER_TEMP/guide\""] {
        assert!(steps[pack].contains(part), "{part}: {}", steps[pack]);
    }
    assert!(
        steps[check].contains("$RUNNER_TEMP/dmg/"),
        "{}",
        steps[check]
    );
}

#[test]
fn the_dmg_is_uploaded_only_after_it_passed_the_check() {
    let step = steps("dmg").remove(dmg_step("actions/upload-artifact@"));
    for part in [
        "name: drydock-macos-universal-dmg",
        "path: ${{ runner.temp }}/dmg/*.dmg",
        "retention-days: 14",
        "if-no-files-found: error",
    ] {
        assert!(step.contains(part), "{part}: {step}");
    }
    assert!(!step.contains("if: "), "not after a failure: {step}");
    assert!(!job("dmg").join("\n").contains("continue-on-error"));
}

#[test]
fn a_dmg_failure_is_readable_from_an_annotation() {
    let all = steps("dmg");
    for what in ["packaging/macos/dmg.sh", "packaging/macos/check-dmg.sh"] {
        let step = &all[dmg_step(what)];
        assert!(step.contains("set -o pipefail"), "{step}");
        assert!(step.contains("tee -a \"$RUNNER_TEMP/dmg.log\""), "{step}");
    }
    let report = &all[dmg_step("::error title=dmg::")];
    assert!(report.contains("if: failure()"), "{report}");
    assert!(report.contains("$RUNNER_TEMP/dmg.log"), "{report}");
}

#[test]
fn the_macos_workflow_has_no_secrets_and_signs_nothing() {
    let code = code_lines(&workflow()).join("\n");
    for word in ["secrets.", "environment:", "codesign", "notarytool"] {
        assert!(
            !code.contains(word),
            "{word} belongs to the Release workflow"
        );
    }
}

#[test]
fn the_adapter_report_runs_before_the_tests_and_feeds_them() {
    let text = workflow();
    let lines = code_lines(&text);
    let report = lines
        .iter()
        .position(|l| l.contains("--example adapters"))
        .expect("a step runs the adapters example");
    assert!(
        lines[report].contains("-p drydock-render"),
        "{}",
        lines[report]
    );
    let tests = lines
        .iter()
        .position(|l| l.contains("packaging/macos/ci-test.sh"))
        .expect("the test step runs packaging/macos/ci-test.sh");
    assert!(report < tests);
    // The example's `gpu=true|false` output reaches the script as HAS_GPU.
    assert!(
        lines
            .iter()
            .any(|l| l.contains("GITHUB_OUTPUT") || l.contains("id:")),
        "the adapter step needs an id and the test step reads its output"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("HAS_GPU:") && l.contains("steps.") && l.contains(".outputs.gpu")),
        "HAS_GPU comes from the adapter step's output"
    );
    // The report step must not fail the job when there is no adapter.
    assert!(
        text.contains("continue-on-error: true") || !text.contains("exit 1"),
        "no adapter is a result, not a failure"
    );
}

#[test]
fn failed_tests_become_annotations_like_the_other_jobs() {
    let text = workflow();
    let at = text
        .find("Failed tests as annotations")
        .expect("the annotations step");
    let step = &text[at..];
    assert!(step.contains("if: failure()"));
    assert!(step.contains("panicked at"));
    assert!(step.contains("::error title=test failure::"));
    assert!(
        text.contains("tee \"$RUNNER_TEMP/test.log\""),
        "the test output is kept for it"
    );
}

#[test]
fn the_workflow_documents_where_the_gpu_skips_are_listed() {
    let text = workflow();
    let comments: String = text
        .lines()
        .filter(|l| l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(comments.contains("gpu-tests.txt"), "{comments}");
    assert!(comments.contains("Metal"), "{comments}");
}

#[test]
fn ci_yml_is_left_to_linux_and_windows() {
    let ci = ci_yml();
    assert!(!ci.contains("macos"), "the macOS job is its own workflow");
    assert!(ci.contains("pull_request:"));
    assert!(
        !ci.contains("gpu-tests") && !ci.contains("ci-test.sh"),
        "Linux never skips GPU tests"
    );
}

// ---- the GPU test list ---------------------------------------------------------------------

fn gpu_entries() -> Vec<String> {
    read(&gpu_list_path())
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn every_listed_gpu_test_exists() {
    let entries = gpu_entries();
    assert!(!entries.is_empty());
    for e in &entries {
        let (krate, target) = e.split_once('/').unwrap_or_else(|| panic!("{e}"));
        assert!(
            app()
                .join(format!("crates/{krate}/tests/{target}.rs"))
                .is_file(),
            "{e} is listed but there is no such test file"
        );
    }
}

/// A test file that renders or asks wgpu for an adapter must be listed, so the macOS job skips
/// it (and says so) when the runner has none, and a new one is not forgotten.
#[test]
fn every_test_file_that_needs_a_gpu_is_listed() {
    let entries = gpu_entries();
    let markers = [
        "render_headless",
        "request_adapter",
        "Renderer::new",
        "NoDevice",
    ];
    let mut found = 0;
    for krate in std::fs::read_dir(app().join("crates")).unwrap() {
        let krate = krate.unwrap().path();
        let Ok(tests) = std::fs::read_dir(krate.join("tests")) else {
            continue;
        };
        for t in tests {
            let t = t.unwrap().path();
            if t.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            // This file and the list's own checker mention the markers.
            if t.file_name().unwrap() == "macos_workflow.rs"
                || t.file_name().unwrap() == "gpu_report.rs"
            {
                continue;
            }
            if markers.iter().any(|m| read(&t).contains(m)) {
                found += 1;
                let name = format!(
                    "{}/{}",
                    krate.file_name().unwrap().to_string_lossy(),
                    t.file_stem().unwrap().to_string_lossy()
                );
                assert!(
                    entries.contains(&name),
                    "{name} needs a GPU: add it to gpu-tests.txt"
                );
            }
        }
    }
    assert!(found >= 10, "the scan found only {found} files");
}

// ---- ci-test.sh ----------------------------------------------------------------------------

const CARGO_STUB: &str = r#"#!/usr/bin/env bash
echo "cargo $*" >> "$LOG"
exit "${STUB_CARGO_EXIT:-0}"
"#;

struct Rig {
    root: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Rig {
        let root =
            std::env::temp_dir().join(format!("drydock-macos-ci-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let p = root.join("bin/cargo");
        std::fs::write(&p, CARGO_STUB).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Rig { root }
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("log.txt"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn run(&self, env: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new("bash");
        cmd.arg(script())
            .env("LOG", self.root.join("log.txt"))
            .env("CARGO", self.root.join("bin/cargo"))
            .env_remove("HAS_GPU")
            .env_remove("GITHUB_STEP_SUMMARY");
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.output().expect("bash runs")
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn with_a_gpu_the_whole_workspace_runs() {
    let rig = Rig::new("gpu");
    let out = rig.run(&[("HAS_GPU", "true")]);
    assert!(out.status.success(), "{}", text(&out));
    let log = rig.log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].starts_with("cargo test --workspace"), "{}", log[0]);
    assert!(log[0].contains("--locked"), "{}", log[0]);
    assert!(log[0].contains("--no-fail-fast"), "{}", log[0]);
    assert!(
        !log[0].contains("--test "),
        "nothing is skipped: {}",
        log[0]
    );
    assert!(!text(&out).contains("skipp"), "{}", text(&out));
}

#[test]
fn without_a_gpu_only_the_listed_tests_are_left_out_and_each_is_named() {
    let rig = Rig::new("nogpu");
    let out = rig.run(&[("HAS_GPU", "false")]);
    assert!(out.status.success(), "{}", text(&out));
    let log = rig.log();
    assert!(log.iter().all(|l| l.starts_with("cargo test ")), "{log:?}");
    // The workspace's tests except the listed targets, plus unit tests and doc tests.
    let main = log
        .iter()
        .find(|l| l.contains("--lib"))
        .expect("a --lib run");
    assert!(
        main.contains("--workspace") && main.contains("--locked"),
        "{main}"
    );
    assert!(
        main.contains("--bins") && main.contains("--no-fail-fast"),
        "{main}"
    );
    assert!(
        log.iter()
            .any(|l| l.contains("--doc") && l.contains("--workspace")),
        "{log:?}"
    );
    let args: Vec<&str> = main.split_whitespace().collect();
    let ran = |t: &str| args.windows(2).any(|w| w == ["--test", t]);
    let listed = gpu_entries();
    for e in &listed {
        let target = e.split_once('/').unwrap().1;
        assert!(!ran(target), "{target} needs a GPU but ran: {main}");
    }
    // Non-GPU test files still run (the kittest ones among them).
    assert!(ran("it"), "{main}");
    assert!(
        ran("gpu_report"),
        "the report's own tests run without a GPU: {main}"
    );
    // The reason and every skipped test are printed.
    let said = text(&out);
    assert!(said.contains("no usable Metal adapter"), "{said}");
    for e in &listed {
        assert!(said.contains(e.as_str()), "{e} not named in: {said}");
    }
}

/// Whether `tests/it.rs` of a crate lists `FILE.rs` as a module of its one test program, so
/// the file is not a target of its own.
fn in_one_program(krate: &std::path::Path, stem: &str) -> bool {
    std::fs::read_to_string(krate.join("tests/it.rs"))
        .is_ok_and(|it| it.contains(&format!("#[path = \"{stem}.rs\"]")))
}

#[test]
fn without_a_gpu_every_target_named_exists() {
    let rig = Rig::new("targets");
    let out = rig.run(&[("HAS_GPU", "false")]);
    assert!(out.status.success(), "{}", text(&out));
    let crates: Vec<PathBuf> = std::fs::read_dir(app().join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    let mut named = Vec::new();
    for line in rig.log() {
        let args: Vec<&str> = line.split_whitespace().collect();
        for w in args.windows(2).filter(|w| w[0] == "--test") {
            named.push(w[1].to_string());
        }
    }
    for t in &named {
        assert!(
            crates
                .iter()
                .any(|c| c.join(format!("tests/{t}.rs")).is_file() && !in_one_program(c, t)),
            "--test {t}: no crate has such a target"
        );
    }
    // The merged programs run too.
    assert!(named.iter().any(|t| t == "it"), "{named:?}");
}

#[test]
fn the_skip_report_goes_to_the_job_summary_when_there_is_one() {
    let rig = Rig::new("summary");
    let summary = rig.root.join("summary.md");
    let out = rig.run(&[
        ("HAS_GPU", "false"),
        ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap()),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    let md = std::fs::read_to_string(&summary).expect("summary written");
    assert!(md.contains("no usable Metal adapter"), "{md}");
    assert!(md.contains("drydock-render/coincident"), "{md}");

    let rig = Rig::new("summary-gpu");
    let summary = rig.root.join("summary.md");
    let out = rig.run(&[
        ("HAS_GPU", "true"),
        ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap()),
    ]);
    assert!(out.status.success());
    let md = std::fs::read_to_string(&summary).unwrap_or_default();
    assert!(!md.contains("skipped"), "nothing skipped with a GPU: {md}");
}

#[test]
fn an_unknown_or_missing_has_gpu_is_an_error_not_a_silent_skip() {
    let rig = Rig::new("unset");
    let out = rig.run(&[]);
    assert!(!out.status.success(), "{}", text(&out));
    assert!(rig.log().is_empty(), "nothing ran: {:?}", rig.log());
    let out = rig.run(&[("HAS_GPU", "maybe")]);
    assert!(!out.status.success());
    assert!(rig.log().is_empty());
}

#[test]
fn a_failing_cargo_fails_the_script_in_both_modes() {
    for gpu in ["true", "false"] {
        let rig = Rig::new(&format!("fail-{gpu}"));
        let out = rig.run(&[("HAS_GPU", gpu), ("STUB_CARGO_EXIT", "101")]);
        assert!(!out.status.success(), "HAS_GPU={gpu}: {}", text(&out));
    }
}
