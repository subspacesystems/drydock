// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The macOS CI workflow `.github/workflows/macos.yml`, its test runner
//! `packaging/macos/ci-test.sh` and the GPU test list `packaging/macos/gpu-tests.txt`
//! (`docs/specs/m15-mac-ci.md`; the `.dmg` steps: `docs/specs/m18-mac-ci-dmg.md`; one job for tests,
//! screenshots and `.dmg`: `docs/specs/m18-mac-ci-one-job.md`). Nobody can run the job from here, so
//! these read the workflow as text and run the script against a stub `cargo`; the real proof is the job on main.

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

/// The index of the one step of the Mac job that contains `what`.
fn mac_step(what: &str) -> usize {
    let found: Vec<usize> = steps("macos")
        .iter()
        .enumerate()
        .filter(|(_, s)| s.contains(what))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(found.len(), 1, "one step with {what:?}: {found:?}");
    found[0]
}

fn step_with(what: &str) -> String {
    steps("macos").remove(mac_step(what))
}

/// A step's `key:` value (`id`, `if`), whether the key opens the step or not.
fn step_key(step: &str, key: &str) -> Option<String> {
    step.lines().find_map(|l| {
        let l = l
            .strip_prefix("      - ")
            .or_else(|| l.strip_prefix("        "))?;
        Some(l.strip_prefix(key)?.strip_prefix(':')?.trim().to_string())
    })
}

/// The `id:` of the one step that contains `what`.
fn id_of(what: &str) -> String {
    let step = step_with(what);
    step_key(&step, "id").unwrap_or_else(|| panic!("this step needs an `id:`: {step}"))
}

/// The step's `if:` expression, without `${{ }}` and spaces.
fn condition(step: &str) -> String {
    step_key(step, "if")
        .unwrap_or_default()
        .replace("${{", "")
        .replace("}}", "")
        .replace(' ', "")
}

// ---- the workflow --------------------------------------------------------------------------

// The schedule and the retry are `macos-retry.yml`'s (`mac_ci_retry.rs`): this workflow has no
// `schedule`, so a run that skipped its Mac job can never read as macOS being green.
#[test]
fn runs_on_mac_changes_pushed_to_main_and_by_hand_only() {
    let lines: Vec<String> = block(&workflow(), "on")
        .into_iter()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect();
    let on = lines.join("\n");
    assert!(on.contains("push:"), "{on}");
    assert!(on.contains("branches: [main]"), "{on}");
    assert!(on.contains("workflow_dispatch"), "{on}");
    let paths: Vec<&str> = lines
        .iter()
        .skip_while(|l| l.trim() != "paths:")
        .skip(1)
        .map_while(|l| l.trim().strip_prefix("- "))
        .map(|p| p.trim_matches(|c| c == '\'' || c == '"'))
        .collect();
    assert_eq!(
        paths,
        ["app/packaging/macos/**", ".github/workflows/macos.yml"],
        "{on}"
    );
    assert!(!on.contains("paths-ignore"), "{on}");
    assert!(
        !on.contains("pull_request"),
        "macOS minutes cost 10x on a private repo: {on}"
    );
    assert!(!on.contains("schedule"), "{on}");
}

#[test]
fn one_macos_job_on_an_apple_silicon_image() {
    let text = workflow();
    let runs_on: Vec<String> = code_lines(&text)
        .into_iter()
        .filter(|l| l.trim_start().starts_with("runs-on:"))
        .collect();
    assert_eq!(runs_on.len(), 1, "one Mac per run: {runs_on:?}");
    let jobs: Vec<String> = block(&text, "jobs")
        .into_iter()
        .filter(|l| l.starts_with("  ") && !l.starts_with("   ") && !l.trim().starts_with('#'))
        .collect();
    assert_eq!(jobs, ["  macos:"]);
    let label = runs_on[0].split(':').nth(1).unwrap().trim().to_string();
    // macos-14 and newer are arm64; macos-13 is Intel and being retired;
    // -large/-xlarge/-intel labels cost more or are Intel.
    let num: u32 = label
        .strip_prefix("macos-")
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("runner label {label:?} should look like macos-15"));
    assert!(num >= 14, "{label}");
    assert!(
        !app()
            .join("../.github/workflows/macos-screenshots.yml")
            .exists(),
        "the screenshots are steps of this job now"
    );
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
fn the_job_builds_both_apple_targets_in_release() {
    let lines = job("macos");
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
}

#[test]
fn the_one_job_has_time_for_a_cold_cache() {
    let lines = job("macos");
    let minutes: u32 = lines
        .iter()
        .find_map(|l| l.strip_prefix("    timeout-minutes:"))
        .expect("the job has a timeout")
        .trim()
        .parse()
        .unwrap();
    assert!((120..=360).contains(&minutes), "{minutes}");
}

#[test]
fn the_job_runs_tests_then_screenshots_then_the_dmg() {
    let order = [
        "--example adapters",
        "packaging/macos/ci-test.sh",
        "::error title=test failure::",
        "--example mac_shots",
        "name: macos-screenshots",
        "- name: Free disk space",
        "--target aarch64-apple-darwin",
        "--target x86_64-apple-darwin",
        "packaging/macos/dmg.sh",
        "packaging/macos/check-dmg.sh",
        "name: drydock-macos-universal-dmg",
        "packaging/macos/check-open.sh",
        "::error title=dmg::",
    ];
    let at: Vec<usize> = order.iter().map(|w| mac_step(w)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{order:?}: {at:?}");
    assert!(mac_step("-p drydock-guide") < mac_step("packaging/macos/dmg.sh"));
}

#[test]
fn a_failed_part_does_not_hide_the_others_and_the_job_stays_red() {
    assert!(
        !job("macos").join("\n").contains("continue-on-error"),
        "a failed step must fail the job"
    );
    // The first step of each later part runs whatever happened before it.
    for what in [
        "--example mac_shots",
        "- name: Free disk space",
        "-p drydock-guide",
    ] {
        assert_eq!(condition(&step_with(what)), "!cancelled()", "{what}");
    }
}

#[test]
fn each_dmg_step_runs_only_after_the_one_before_it_passed() {
    let chain = [
        "-p drydock-guide",
        "--target aarch64-apple-darwin",
        "--target x86_64-apple-darwin",
        "packaging/macos/dmg.sh",
        "packaging/macos/check-dmg.sh",
    ];
    for pair in chain.windows(2) {
        let want = format!("!cancelled()&&steps.{}.outcome=='success'", id_of(pair[0]));
        assert_eq!(condition(&step_with(pair[1])), want, "{}", pair[1]);
    }
    // The image is kept, and opened through the system, only if it passed the check.
    let checked = format!(
        "!cancelled()&&steps.{}.outcome=='success'",
        id_of("packaging/macos/check-dmg.sh")
    );
    for what in [
        "name: drydock-macos-universal-dmg",
        "packaging/macos/check-open.sh",
    ] {
        assert_eq!(condition(&step_with(what)), checked, "{what}");
    }
}

#[test]
fn the_dmg_steps_build_the_guide_pack_and_check() {
    let guide = step_with("-p drydock-guide");
    assert!(guide.contains("docs/guide"), "{guide}");
    assert!(guide.contains("$RUNNER_TEMP/guide"), "{guide}");
    let pack = step_with("packaging/macos/dmg.sh");
    for part in ["\"$RUNNER_TEMP/dmg\"", "--guide \"$RUNNER_TEMP/guide\""] {
        assert!(pack.contains(part), "{part}: {pack}");
    }
    let check = step_with("packaging/macos/check-dmg.sh");
    assert!(check.contains("$RUNNER_TEMP/dmg/"), "{check}");
}

#[test]
fn both_artifacts_keep_their_names_and_settings() {
    let dmg = step_with("name: drydock-macos-universal-dmg");
    for part in [
        "actions/upload-artifact@",
        "path: ${{ runner.temp }}/dmg/*.dmg",
        "retention-days: 14",
        "if-no-files-found: error",
    ] {
        assert!(dmg.contains(part), "{part}: {dmg}");
    }
    let shots = step_with("name: macos-screenshots");
    for part in [
        "actions/upload-artifact@",
        "path: ${{ runner.temp }}/shots",
        "retention-days: 14",
        "if-no-files-found: warn",
    ] {
        assert!(shots.contains(part), "{part}: {shots}");
    }
    assert!(
        ["!cancelled()", "always()"].contains(&condition(&shots).as_str()),
        "what was rendered is uploaded even when rendering failed: {shots}"
    );
}

#[test]
fn a_dmg_failure_is_readable_from_an_annotation() {
    let logged = [
        "-p drydock-guide",
        "--target aarch64-apple-darwin",
        "--target x86_64-apple-darwin",
        "packaging/macos/dmg.sh",
        "packaging/macos/check-dmg.sh",
        "packaging/macos/check-open.sh",
    ];
    let report = step_with("::error title=dmg::");
    assert!(report.contains("$RUNNER_TEMP/dmg.log"), "{report}");
    let cond = condition(&report);
    assert!(cond.starts_with("failure()&&("), "{cond}");
    // Only when one of the steps that write the log failed: a failed test must not print the end
    // of a good build's log as an error.
    for what in logged {
        let step = step_with(what);
        assert!(step.contains("set -o pipefail"), "{step}");
        assert!(step.contains("tee -a \"$RUNNER_TEMP/dmg.log\""), "{step}");
        let failed = format!("steps.{}.outcome=='failure'", id_of(what));
        assert!(cond.contains(&failed), "{failed}: {cond}");
    }
    assert_eq!(cond.matches("outcome==").count(), logged.len(), "{cond}");
}

/// The script of the step's `run: |` block.
#[cfg(unix)]
fn run_block(step: &str) -> String {
    let (_, body) = step.split_once("run: |\n").expect("a `run: |` block");
    body.lines()
        .map(|l| l.strip_prefix("          ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(unix)]
#[test]
fn freeing_disk_space_drops_test_programs_and_keeps_what_the_cache_saves() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("drydock-macos-ci-{}-free", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let file = |rel: &str, mode: u32| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"x").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    };
    let gone = [
        file("target/debug/deps/it-0123456789abcdef", 0o755),
        file("target/debug/deps/mac_screenshots-0123456789abcdef", 0o755),
        file("target/debug/examples/mac_shots", 0o755),
        file("target/debug/incremental/drydock-1/query-cache.bin", 0o644),
    ];
    let kept = [
        file("target/debug/deps/libserde_derive-01.dylib", 0o755),
        file("target/debug/deps/libserde-02.rlib", 0o644),
        file("target/debug/deps/libserde-02.rmeta", 0o644),
        file("target/debug/build/ring-03/build-script-build", 0o755),
        file("target/release/drydock-guide", 0o755),
    ];
    let script = run_block(&step_with("- name: Free disk space"));
    let run = || {
        Command::new("bash")
            .args(["-eo", "pipefail", "-c", &script])
            .current_dir(&root)
            .output()
            .unwrap()
    };
    let out = run();
    assert!(out.status.success(), "{out:?}");
    for path in &gone {
        assert!(!path.exists(), "still there: {}", path.display());
    }
    for path in &kept {
        assert!(path.exists(), "removed: {}", path.display());
    }
    // A run whose test build never started has no target directory to clean.
    std::fs::remove_dir_all(root.join("target")).unwrap();
    let out = run();
    assert!(out.status.success(), "{out:?}");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn releasing_md_describes_the_one_job() {
    let doc = read(&app().join("../docs/releasing.md"));
    for part in [
        ".github/workflows/macos.yml",
        "drydock-macos-universal-dmg",
        "macos-screenshots",
    ] {
        assert!(doc.contains(part), "{part}");
    }
    for stale in ["macos-screenshots.yml", "`dmg` job", "macOS jobs"] {
        assert!(!doc.contains(stale), "{stale}");
    }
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
    let step = step_with("::error title=test failure::");
    assert!(step.contains("Failed tests as annotations"), "{step}");
    assert!(step.contains("panicked at"), "{step}");
    // Only for a failed test step: a failed dmg part has no test failures to report.
    let want = format!(
        "failure()&&steps.{}.outcome=='failure'",
        id_of("packaging/macos/ci-test.sh")
    );
    assert_eq!(condition(&step), want);
    assert!(
        step_with("packaging/macos/ci-test.sh").contains("tee \"$RUNNER_TEMP/test.log\""),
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
