// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The macOS retry workflow `.github/workflows/macos-retry.yml` and its decision script
//! `packaging/macos/ci-retry.py` (`docs/specs/m18-mac-ci-schedule.md`). The script runs against a
//! stand-in `gh` (`fixtures/mac_ci_retry/gh`) that serves the API answers each test writes.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const REPO: &str = "owner/name";
const HEAD: &str = "1111111111111111111111111111111111111111";
const OLD: &str = "2222222222222222222222222222222222222222";
const NOW: &str = "2026-12-28T12:00:00Z";
const RECENT: &str = "2026-12-28T11:00:00Z";
const NOT_ACQUIRED: &str =
    "The job was not acquired by Runner of type hosted even after multiple attempts";
const LOST: &str = "The hosted runner lost communication with the server. Anything in your workflow that terminates the runner process can cause this error.";
const CANCELED: &str = "The run was canceled by @someone.";

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The API answers of one test, as files the stand-in `gh` serves.
struct Api(PathBuf);

impl Drop for Api {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Api {
    /// `main` is at `HEAD`; `runs` are the runs of `macos.yml`, newest first.
    fn new(runs: &[String]) -> Api {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mac-ci-retry-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let api = Api(dir);
        api.put("commits/main", &format!(r#"{{"sha":"{HEAD}"}}"#));
        api.put(
            "actions/workflows/macos.yml/runs?branch=main&per_page=20",
            &format!(
                r#"{{"total_count":{},"workflow_runs":[{}]}}"#,
                runs.len(),
                runs.join(",")
            ),
        );
        api
    }

    fn put(&self, path: &str, body: &str) {
        let name = format!("repos/{REPO}/{path}").replace(['/', '?', '&', '='], "_");
        std::fs::write(self.0.join(name), body).unwrap();
    }

    /// The jobs of run `run`: `(job id, conclusion, step conclusions, annotation messages)`.
    fn jobs(self, run: u64, jobs: &[(u64, &str, &[&str], &[&str])]) -> Api {
        let mut out = Vec::new();
        for (id, conclusion, steps, notes) in jobs {
            let steps: Vec<String> = steps
                .iter()
                .map(|c| format!(r#"{{"name":"step","status":"completed","conclusion":"{c}"}}"#))
                .collect();
            out.push(format!(
                r#"{{"id":{id},"name":"job{id}","status":"completed","conclusion":"{conclusion}","steps":[{}]}}"#,
                steps.join(",")
            ));
            let notes: Vec<String> = notes
                .iter()
                .map(|m| format!(r#"{{"annotation_level":"failure","title":"","message":"{m}"}}"#))
                .collect();
            self.put(
                &format!("check-runs/{id}/annotations"),
                &format!("[{}]", notes.join(",")),
            );
        }
        self.put(
            &format!("actions/runs/{run}/jobs?filter=latest&per_page=100"),
            &format!(
                r#"{{"total_count":{},"jobs":[{}]}}"#,
                out.len(),
                out.join(",")
            ),
        );
        self
    }

    fn run_with(&self, post_exit: i32) -> Output {
        let stubs = app().join("crates/drydock/tests/fixtures/mac_ci_retry");
        let path = std::env::join_paths(
            std::iter::once(stubs).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        Command::new("python3")
            .arg("-I")
            .arg(app().join("packaging/macos/ci-retry.py"))
            .env("PATH", path)
            .env("GITHUB_REPOSITORY", REPO)
            .env("RETRY_NOW", NOW)
            .env("FAKE_GH", &self.0)
            .env("FAKE_GH_POST_EXIT", post_exit.to_string())
            .output()
            .unwrap()
    }

    fn writes(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains("--method"))
            .map(str::to_string)
            .collect()
    }

    /// Runs the script, expects success and one line of output starting with `says`, and returns
    /// the writes it made.
    fn decide(&self, says: &str) -> Vec<String> {
        let out = self.run_with(0);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stdout}{stderr}");
        assert_eq!(stdout.lines().count(), 1, "{stdout:?}");
        assert!(stdout.starts_with(says), "want {says:?}, got {stdout:?}");
        self.writes()
    }

    fn nothing(&self) {
        let writes = self.decide("nothing: ");
        assert!(writes.is_empty(), "{writes:?}");
    }

    fn reruns(&self, run: u64) {
        assert_eq!(
            self.decide("rerun: "),
            [format!(
                "api --method POST repos/{REPO}/actions/runs/{run}/rerun"
            )]
        );
    }

    fn dispatches(&self) {
        assert_eq!(
            self.decide("dispatch: "),
            [format!(
                "api --method POST repos/{REPO}/actions/workflows/macos.yml/dispatches -f ref=main"
            )]
        );
    }
}

fn run(id: u64, sha: &str, status: &str, conclusion: &str, attempt: u32, started: &str) -> String {
    let conclusion = if conclusion.is_empty() {
        "null".to_string()
    } else {
        format!(r#""{conclusion}""#)
    };
    format!(
        r#"{{"id":{id},"head_sha":"{sha}","head_branch":"main","status":"{status}","conclusion":{conclusion},"run_attempt":{attempt},"created_at":"{started}","run_started_at":"{started}"}}"#
    )
}

fn done(id: u64, sha: &str, conclusion: &str, attempt: u32) -> String {
    run(id, sha, "completed", conclusion, attempt, RECENT)
}

/// A failed run of the current commit whose one job never got a runner.
fn no_runner(conclusion: &str, attempt: u32) -> Api {
    Api::new(&[done(7, HEAD, conclusion, attempt)])
        .jobs(7, &[(70, conclusion, &[], &[NOT_ACQUIRED])])
}

// ---- a run is under way ---------------------------------------------------------------------

#[test]
fn a_run_that_is_not_finished_stops_everything() {
    for status in ["queued", "in_progress", "waiting", "requested", "pending"] {
        Api::new(&[run(8, HEAD, status, "", 1, RECENT)]).nothing();
        // Also when it is not the newest run, or belongs to an older commit.
        Api::new(&[
            done(9, HEAD, "failure", 1),
            run(8, OLD, status, "", 1, "2026-12-27T01:00:00Z"),
        ])
        .jobs(9, &[(90, "failure", &[], &[NOT_ACQUIRED])])
        .nothing();
    }
}

// ---- retry ----------------------------------------------------------------------------------

#[test]
fn a_failed_run_with_no_runner_is_run_again() {
    no_runner("failure", 1).reruns(7);
}

#[test]
fn a_cancelled_run_with_no_runner_is_run_again() {
    no_runner("cancelled", 1).reruns(7);
}

#[test]
fn a_runner_that_stopped_answering_counts_as_no_runner() {
    Api::new(&[done(7, HEAD, "failure", 2)])
        .jobs(7, &[(70, "failure", &["success", "cancelled"], &[LOST])])
        .reruns(7);
}

#[test]
fn jobs_that_passed_or_were_skipped_do_not_stop_a_retry() {
    Api::new(&[done(7, HEAD, "failure", 1)])
        .jobs(
            7,
            &[
                (70, "success", &["success"], &[]),
                (71, "skipped", &[], &[]),
                (72, "cancelled", &[], &[NOT_ACQUIRED]),
            ],
        )
        .reruns(7);
}

#[test]
fn five_attempts_are_the_limit() {
    no_runner("failure", 4).reruns(7);
    no_runner("failure", 5).nothing();
    no_runner("failure", 6).nothing();
}

#[test]
fn a_job_that_failed_by_itself_is_never_retried() {
    Api::new(&[done(7, HEAD, "failure", 1)])
        .jobs(
            7,
            &[(
                70,
                "failure",
                &["success", "failure"],
                &["assertion failed"],
            )],
        )
        .nothing();
}

#[test]
fn a_mixed_failure_is_never_retried() {
    let real: (u64, &str, &[&str], &[&str]) = (71, "failure", &["failure"], &["assertion failed"]);
    let none: (u64, &str, &[&str], &[&str]) = (70, "cancelled", &[], &[NOT_ACQUIRED]);
    Api::new(&[done(7, HEAD, "failure", 1)])
        .jobs(7, &[none, real])
        .nothing();
    Api::new(&[done(7, HEAD, "failure", 1)])
        .jobs(7, &[real, none])
        .nothing();
}

#[test]
fn a_failed_step_is_a_real_failure_even_if_the_runner_was_lost_later() {
    Api::new(&[done(7, HEAD, "failure", 1)])
        .jobs(7, &[(70, "failure", &["failure", "cancelled"], &[LOST])])
        .nothing();
}

#[test]
fn a_cancel_by_hand_is_not_retried() {
    Api::new(&[done(7, HEAD, "cancelled", 1)])
        .jobs(7, &[(70, "cancelled", &[], &[CANCELED])])
        .nothing();
    Api::new(&[done(7, HEAD, "cancelled", 1)])
        .jobs(7, &[(70, "cancelled", &["success", "cancelled"], &[])])
        .nothing();
    // A cancelled run without any job says nothing about runners.
    Api::new(&[done(7, HEAD, "cancelled", 1)])
        .jobs(7, &[])
        .nothing();
}

#[test]
fn a_run_that_passed_is_left_alone_however_old() {
    Api::new(&[run(
        7,
        HEAD,
        "completed",
        "success",
        1,
        "2026-12-01T00:00:00Z",
    )])
    .nothing();
}

#[test]
fn an_older_commit_is_never_retried() {
    Api::new(&[done(7, OLD, "failure", 1)])
        .jobs(7, &[(70, "failure", &[], &[NOT_ACQUIRED])])
        .nothing();
}

// ---- start a run ----------------------------------------------------------------------------

#[test]
fn an_untested_commit_is_run_after_six_hours() {
    let last = |started| Api::new(&[run(7, OLD, "completed", "success", 1, started)]);
    last("2026-12-28T05:59:00Z").dispatches();
    last("2026-12-27T11:00:00Z").dispatches();
    last("2026-12-28T06:01:00Z").nothing();
    last(RECENT).nothing();
}

#[test]
fn an_old_commit_without_a_runner_is_replaced_by_a_run_of_the_new_one() {
    Api::new(&[run(
        7,
        OLD,
        "completed",
        "failure",
        1,
        "2026-12-28T02:00:00Z",
    )])
    .jobs(7, &[(70, "failure", &[], &[NOT_ACQUIRED])])
    .dispatches();
}

#[test]
fn a_repository_with_no_run_yet_gets_one() {
    Api::new(&[]).dispatches();
}

// ---- errors ---------------------------------------------------------------------------------

#[test]
fn an_api_error_fails_and_writes_nothing() {
    // The jobs of the run are missing, so the stand-in `gh` fails.
    let api = Api::new(&[done(7, HEAD, "failure", 1)]);
    let out = api.run_with(0);
    assert!(!out.status.success(), "{out:?}");
    assert!(api.writes().is_empty(), "{:?}", api.writes());
}

#[test]
fn a_refused_retry_fails_the_script() {
    let api = no_runner("failure", 1);
    let out = api.run_with(1);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(api.writes().len(), 1);
}

// ---- the workflow ---------------------------------------------------------------------------

fn workflow(name: &str) -> String {
    read(&app().join("../.github/workflows").join(name))
}

/// The workflow without comment lines.
fn code(name: &str) -> String {
    workflow(name)
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_retry_workflow_runs_every_half_hour_and_by_hand() {
    let text = code("macos-retry.yml");
    assert!(text.contains("schedule:"), "{text}");
    assert!(
        text.contains("*/30 * * * *") || text.contains("7,37 * * * *"),
        "every 30 minutes: {text}"
    );
    assert!(text.contains("workflow_dispatch"), "{text}");
    assert!(!text.contains("push:"), "{text}");
    assert!(!text.contains("pull_request"), "{text}");
}

#[test]
fn the_retry_workflow_has_just_the_rights_it_needs_and_costs_no_mac() {
    let text = code("macos-retry.yml");
    let rights: Vec<&str> = text
        .lines()
        .skip_while(|l| *l != "permissions:")
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .map(str::trim)
        .collect();
    let mut sorted = rights.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ["actions: write", "checks: read", "contents: read"]);
    let runs_on: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("runs-on:"))
        .collect();
    assert_eq!(runs_on.len(), 1, "{runs_on:?}");
    assert!(runs_on[0].contains("ubuntu-"), "{runs_on:?}");
    assert!(text.contains("timeout-minutes:"), "{text}");
    assert!(text.contains("concurrency:"), "{text}");
}

#[test]
fn the_retry_workflow_runs_the_script_with_the_runs_token() {
    let text = code("macos-retry.yml");
    assert!(
        text.contains("python3 -I app/packaging/macos/ci-retry.py"),
        "{text}"
    );
    assert!(text.contains("GH_TOKEN: ${{ github.token }}"), "{text}");
    assert!(!text.contains("secrets."), "{text}");
    let ci = workflow("ci.yml");
    let uses: Vec<&str> = text.lines().filter(|l| l.contains("uses:")).collect();
    assert!(!uses.is_empty(), "the script needs a checkout: {text}");
    for line in uses {
        let pin = line
            .split("uses:")
            .nth(1)
            .unwrap()
            .split('#')
            .next()
            .unwrap()
            .trim();
        assert!(ci.contains(pin), "pin as ci.yml does: {pin}");
    }
}

#[test]
fn releasing_says_when_macos_runs_and_how_to_start_it() {
    let text = read(&app().join("../docs/releasing.md"));
    for what in ["macos-retry.yml", "6 hours", "gh workflow run macos.yml"] {
        assert!(text.contains(what), "docs/releasing.md: {what}");
    }
}
