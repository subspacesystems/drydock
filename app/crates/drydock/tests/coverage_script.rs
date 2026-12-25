// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The per-file coverage report `packaging/coverage.sh` and the workflow that runs it
//! (`docs/specs/m17-coverage-report.md`). A copy of the script runs in a scratch tree against a
//! stand-in `cargo`, so these tests need neither cargo-llvm-cov nor a second build.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn script_text() -> String {
    read(&repo().join("app/packaging/coverage.sh"))
}

const CARGO_STUB: &str = r#"#!/usr/bin/env bash
echo "cargo $*" >> "$LOG"
pwd -P >> "$LOG.pwd"
case "${1:-} ${2:-}" in
  "llvm-cov clean") exit "${STUB_CLEAN_STATUS:-0}";;
  "llvm-cov --no-report") exit "${STUB_TEST_STATUS:-0}";;
  "llvm-cov report")
    [ "${STUB_REPORT_STATUS:-0}" = 0 ] || exit "$STUB_REPORT_STATUS"
    out=
    while [ $# -gt 0 ]; do
      [ "$1" = --output-path ] && out=$2
      shift
    done
    cp "$STUB_LCOV" "$out";;
  *) exit 64;;
esac
"#;

/// A scratch tree: `app/packaging/coverage.sh` (a copy), the stand-in cargo and its input.
struct Rig {
    root: PathBuf,
}

impl Rig {
    /// `files` are (path relative to `app/`, covered lines, instrumented lines).
    fn new(name: &str, files: &[(&str, u32, u32)]) -> Rig {
        let dir =
            std::env::temp_dir().join(format!("drydock-coverage-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app/packaging")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        // macOS temp dirs are behind a symlink, and cargo reports physical paths.
        let root = dir.canonicalize().unwrap();
        std::fs::write(root.join("app/packaging/coverage.sh"), script_text()).unwrap();
        let cargo = root.join("bin/cargo");
        std::fs::write(&cargo, CARGO_STUB).unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut lcov = String::new();
        for (file, hit, found) in files {
            lcov += &format!(
                "SF:{}/app/{file}\nFN:1,f\nFNDA:1,f\nFNF:1\nFNH:1\nDA:1,1\nDA:2,0\nLF:{found}\nLH:{hit}\nend_of_record\n",
                root.display()
            );
        }
        std::fs::write(root.join("stub.lcov"), lcov).unwrap();
        Rig { root }
    }

    /// Runs the script from the scratch root (not from `app/`).
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new("bash");
        cmd.arg(self.root.join("app/packaging/coverage.sh"))
            .args(args)
            .current_dir(&self.root)
            .env("CARGO", self.root.join("bin/cargo"))
            .env("LOG", self.root.join("log"))
            .env("STUB_LCOV", self.root.join("stub.lcov"))
            .env_remove("CARGO_TARGET_DIR");
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.output().expect("bash runs")
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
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

/// Report lines as (percent, covered/total, path).
fn rows(report: &str) -> Vec<(String, String, String)> {
    report
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut words = l.split_whitespace();
            let pct = words.next().unwrap().to_string();
            let counts = words.next().unwrap_or_else(|| panic!("{l}")).to_string();
            (pct, counts, words.collect::<Vec<_>>().join(" "))
        })
        .collect()
}

fn row(pct: &str, counts: &str, path: &str) -> (String, String, String) {
    (pct.into(), counts.into(), path.into())
}

const ONE_FILE: &[(&str, u32, u32)] = &[("crates/drydock/src/app.rs", 1, 2)];

#[test]
fn script_has_the_header_strict_mode_and_the_executable_bit() {
    let text = script_text();
    let lines: Vec<&str> = text.lines().take(3).collect();
    assert_eq!(
        lines,
        [
            "#!/usr/bin/env bash",
            "# SPDX-License-Identifier: GPL-3.0-or-later",
            "# Copyright (C) 2026 Subspace Systems",
        ]
    );
    assert!(text.contains("set -euo pipefail"));
    let mode = std::fs::metadata(repo().join("app/packaging/coverage.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(mode & 0o111, 0, "coverage.sh is executable");
}

#[test]
fn cleans_tests_then_reports_the_workspace_without_vendor() {
    let rig = Rig::new("commands", ONE_FILE);
    let out = rig.root.join("out");
    let o = rig.run(&["--out", out.to_str().unwrap()], &[]);
    assert!(o.status.success(), "{}", text(&o));
    let log = rig.log();
    assert_eq!(log.len(), 3, "{log:?}");
    assert_eq!(log[0], "cargo llvm-cov clean --workspace");
    assert_eq!(
        log[1],
        "cargo llvm-cov --no-report --workspace --no-fail-fast"
    );
    assert_eq!(
        log[2],
        format!(
            "cargo llvm-cov report --failure-mode all --lcov --output-path {}/lcov.info --ignore-filename-regex /vendor/",
            out.display()
        )
    );
    let app = rig.root.join("app").display().to_string();
    for dir in read(&rig.root.join("log.pwd")).lines() {
        assert_eq!(dir, app, "cargo runs in app/");
    }
}

#[test]
fn lists_files_lowest_coverage_first_with_a_total() {
    let rig = Rig::new(
        "sorted",
        &[
            ("crates/a/src/full.rs", 7, 7),
            ("crates/a/src/half_b.rs", 5, 10),
            ("crates/a/src/tenth.rs", 1, 11),
            // Both round to 0.0%: the exact share decides, not the name.
            ("crates/a/src/aaa_barely.rs", 1, 3000),
            ("crates/b/src/none.rs", 0, 10),
            ("crates/a/src/half_a.rs", 2, 4),
            // No instrumented lines: left out.
            ("crates/a/src/empty.rs", 0, 0),
            // Vendored code is neither listed nor counted.
            ("vendor/winit/src/lib.rs", 0, 500),
            // Only the top-level vendor folder is vendored code.
            ("crates/a/src/my_vendor.rs", 9, 10),
        ],
    );
    let o = rig.run(&["--out", "out"], &[]);
    assert!(o.status.success(), "{}", text(&o));
    let report = read(&rig.root.join("out/report.txt"));
    assert_eq!(
        rows(&report),
        [
            row("0.0%", "0/10", "crates/b/src/none.rs"),
            row("0.0%", "1/3000", "crates/a/src/aaa_barely.rs"),
            row("9.1%", "1/11", "crates/a/src/tenth.rs"),
            row("50.0%", "2/4", "crates/a/src/half_a.rs"),
            row("50.0%", "5/10", "crates/a/src/half_b.rs"),
            row("90.0%", "9/10", "crates/a/src/my_vendor.rs"),
            row("100.0%", "7/7", "crates/a/src/full.rs"),
            row("0.8%", "25/3052", "TOTAL"),
        ],
        "{report}"
    );
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        stdout.contains(&report),
        "the report is printed too: {stdout}"
    );
}

#[test]
fn default_output_is_target_coverage_under_app() {
    let rig = Rig::new("default", ONE_FILE);
    let o = rig.run(&[], &[]);
    assert!(o.status.success(), "{}", text(&o));
    let out = rig.root.join("app/target/coverage");
    assert!(out.join("lcov.info").is_file());
    assert_eq!(
        rows(&read(&out.join("report.txt")))[0],
        row("50.0%", "1/2", "crates/drydock/src/app.rs")
    );
}

#[test]
fn a_failing_test_run_still_reports_and_keeps_its_status() {
    let rig = Rig::new("failing", ONE_FILE);
    let o = rig.run(&["--out", "out"], &[("STUB_TEST_STATUS", "101")]);
    assert_eq!(o.status.code(), Some(101), "{}", text(&o));
    assert_eq!(rows(&read(&rig.root.join("out/report.txt"))).len(), 2);
}

#[test]
fn a_failed_clean_or_report_leaves_no_stale_report() {
    for (name, var) in [
        ("clean", "STUB_CLEAN_STATUS"),
        ("report", "STUB_REPORT_STATUS"),
    ] {
        let rig = Rig::new(name, ONE_FILE);
        let out = rig.root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("report.txt"), "old").unwrap();
        std::fs::write(out.join("lcov.info"), "old").unwrap();
        let o = rig.run(&["--out", "out"], &[(var, "3")]);
        assert_eq!(o.status.code(), Some(3), "{}", text(&o));
        assert!(!out.join("report.txt").exists(), "{name}");
        assert!(!out.join("lcov.info").exists(), "{name}");
    }
}

#[test]
fn a_report_with_no_files_is_an_error() {
    let rig = Rig::new("nothing", &[("vendor/winit/src/lib.rs", 1, 2)]);
    let o = rig.run(&["--out", "out"], &[]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(!rig.root.join("out/report.txt").exists());
}

#[test]
fn bad_arguments_are_a_usage_error() {
    let rig = Rig::new("usage", ONE_FILE);
    for args in [&["--nope"][..], &["--out"][..], &["out"][..]] {
        let o = rig.run(args, &[]);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", text(&o));
    }
    assert!(rig.log().is_empty(), "nothing ran");
}

// ---- the workflow ---------------------------------------------------------------------------

/// The workflow without its comment lines.
fn workflow() -> String {
    read(&repo().join(".github/workflows/coverage.yml"))
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn workflow_runs_weekly_by_hand_and_when_it_changes() {
    let w = workflow();
    let on = w
        .split("\non:")
        .nth(1)
        .and_then(|s| s.split("\npermissions:").next())
        .expect("`on:` before `permissions:`");
    for needed in [
        "workflow_dispatch",
        "schedule:",
        "cron:",
        "push:",
        "branches: [main]",
        "paths:",
        ".github/workflows/coverage.yml",
        "app/packaging/coverage.sh",
    ] {
        assert!(on.contains(needed), "{needed}: {on}");
    }
    assert!(!on.contains("pull_request"), "{on}");
    assert!(w.contains("contents: read"));
}

#[test]
fn workflow_sets_up_like_the_linux_job_and_runs_the_script() {
    let w = workflow();
    for needed in [
        "runs-on: ubuntu-24.04",
        "mesa-vulkan-drivers",
        "VK_ICD_FILENAMES",
        "xvfb",
        "xdotool",
        "rustup component add llvm-tools-preview",
        "CARGO_LLVM_COV_VERSION:",
        "cargo install --locked cargo-llvm-cov --version",
        "DRYDOCK_GUI_TESTS: \"1\"",
        "xvfb-run",
        "packaging/coverage.sh",
    ] {
        assert!(w.contains(needed), "missing {needed}");
    }
}

#[test]
fn workflow_uploads_the_report_even_when_tests_fail() {
    let w = workflow();
    let at = w.find("actions/upload-artifact@").expect("an upload step");
    let start = w[..at].rfind("\n      - ").expect("its step");
    let step = w[start + 1..].split("\n      - ").next().unwrap();
    assert!(
        step.contains("!cancelled()") || step.contains("always()"),
        "{step}"
    );
    assert!(step.contains("app/target/coverage"), "{step}");
}

#[test]
fn workflow_actions_are_pinned_to_commits() {
    let w = workflow();
    let uses: Vec<&str> = w.lines().filter_map(|l| l.split("uses:").nth(1)).collect();
    assert!(uses.len() >= 2, "checkout, upload: {uses:?}");
    for u in uses {
        let rev = u.split_once('@').expect("@").1;
        let hex = rev.chars().take_while(char::is_ascii_hexdigit).count();
        assert_eq!(hex, 40, "not pinned: {u}");
    }
}

#[test]
fn contributing_names_the_script() {
    assert!(read(&repo().join("CONTRIBUTING.md")).contains("packaging/coverage.sh"));
}

// ---- a failure shows without a login (docs/specs/m17-coverage-fix.md) -------------------------

/// The `run` script of the workflow step called `name`.
fn step_script(name: &str) -> String {
    let w = workflow();
    let head = format!("      - name: {name}");
    let mut lines = w.lines().skip_while(|l| l.trim_end() != head).skip(1);
    let run = lines
        .by_ref()
        .take_while(|l| !l.starts_with("      - "))
        .find_map(|l| l.trim_start().strip_prefix("run:"))
        .unwrap_or_else(|| panic!("step `{name}` with a `run`"))
        .trim();
    let script = if run == "|" {
        lines
            .take_while(|l| l.is_empty() || l.starts_with("          "))
            .map(|l| l.get(10..).unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        run.to_string()
    };
    assert!(!script.contains("${{"), "{script}");
    script
}

/// A scratch `app/` with a stand-in `xvfb-run` that prints `out` to stdout, then `err` to
/// stderr, and exits with `$STUB_STATUS`.
struct Steps {
    root: PathBuf,
}

impl Steps {
    fn new(name: &str, out: &str, err: &str) -> Steps {
        let root = std::env::temp_dir().join(format!(
            "drydock-coverage-steps-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        for dir in ["app/target/coverage", "bin", "tmp"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("out"), out).unwrap();
        fs::write(root.join("err"), err).unwrap();
        fs::write(root.join("summary"), "").unwrap();
        let stub = root.join("bin/xvfb-run");
        fs::write(
            &stub,
            "#!/usr/bin/env bash\necho \"$*\" > \"$STUB_DIR/args\"\ncat \"$STUB_DIR/out\"\n\
             cat \"$STUB_DIR/err\" >&2\nexit \"${STUB_STATUS:-0}\"\n",
        )
        .unwrap();
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
        Steps { root }
    }

    /// Runs a workflow step's script as the runner does, in `app/`.
    fn run(&self, step: &str, status: i32) -> Output {
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        Command::new("bash")
            .args(["-e", "-c", &step_script(step)])
            .current_dir(self.root.join("app"))
            .env("PATH", path)
            .env("RUNNER_TEMP", self.root.join("tmp"))
            .env("GITHUB_STEP_SUMMARY", self.root.join("summary"))
            .env("STUB_DIR", &self.root)
            .env("STUB_STATUS", status.to_string())
            .output()
            .unwrap()
    }

    fn summary(&self) -> String {
        read(&self.root.join("summary"))
    }
}

impl Drop for Steps {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn annotations(o: &Output) -> Vec<String> {
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter(|l| l.starts_with("::error"))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_coverage_step_logs_outside_the_artifact_and_keeps_the_status() {
    let steps = Steps::new("status", "from stdout\n", "from stderr\n");
    for status in [0, 7] {
        let o = steps.run("coverage", status);
        assert_eq!(o.status.code(), Some(status), "{}", text(&o));
        assert!(text(&o).contains("from stdout"), "still in the job log");
        assert!(text(&o).contains("from stderr"), "still in the job log");
    }
    assert!(read(&steps.root.join("args")).contains("packaging/coverage.sh"));
    let log = read(&steps.root.join("tmp/coverage.log"));
    assert!(
        log.contains("from stdout") && log.contains("from stderr"),
        "{log}"
    );
    let kept: Vec<_> = fs::read_dir(steps.root.join("app/target/coverage"))
        .unwrap()
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
}

#[test]
fn without_a_report_the_end_of_the_output_is_an_annotation() {
    let out: String = (1..=100).map(|i| format!("out {i:03}\n")).collect();
    let err = "\x1b[1m\x1b[31merror\x1b[0m: no profile can be merged\nat 50% done\r\n";
    let steps = Steps::new("annotation", &out, err);
    steps.run("coverage", 1);
    let o = steps.run("Coverage summary", 0);
    assert!(o.status.success(), "{}", text(&o));
    let found = annotations(&o);
    assert_eq!(found.len(), 1, "{}", text(&o));
    let a = &found[0];
    assert!(a.starts_with("::error::"), "{a}");
    assert!(a.contains("out 090%0Aout 091"), "{a}");
    assert!(
        a.contains("error: no profile can be merged%0Aat 50%25 done"),
        "{a}"
    );
    assert!(!a.contains("out 050"), "only the end: {a}");
    assert!(!a.contains('\x1b') && !a.contains('\r'), "{a:?}");
}

#[test]
fn with_a_report_there_is_a_summary_and_no_annotation() {
    let steps = Steps::new("summary", "all good\n", "");
    steps.run("coverage", 0);
    fs::write(
        steps.root.join("app/target/coverage/report.txt"),
        "  50.0%  1/2  TOTAL\n",
    )
    .unwrap();
    let o = steps.run("Coverage summary", 0);
    assert!(o.status.success(), "{}", text(&o));
    assert!(annotations(&o).is_empty(), "{}", text(&o));
    assert!(
        steps.summary().contains("50.0%  1/2  TOTAL"),
        "{}",
        steps.summary()
    );
}

#[test]
fn without_any_output_there_is_still_an_annotation() {
    let steps = Steps::new("nothing", "", "");
    let o = steps.run("Coverage summary", 0);
    assert!(o.status.success(), "{}", text(&o));
    let found = annotations(&o);
    assert_eq!(found.len(), 1, "{}", text(&o));
    assert!(found[0].starts_with("::error::"), "{found:?}");
}

// ---- the job fits on a runner's disk (docs/specs/m17-coverage-disk.md) ------------------------

/// The first line of each step, in order, without the list dash.
fn step_heads(w: &str) -> Vec<&str> {
    w.lines()
        .filter_map(|l| l.strip_prefix("      - "))
        .map(str::trim_end)
        .collect()
}

fn step_at(heads: &[&str], name: &str) -> usize {
    let head = format!("name: {name}");
    heads
        .iter()
        .position(|h| *h == head)
        .unwrap_or_else(|| panic!("a step called `{name}`: {heads:?}"))
}

#[test]
fn the_coverage_build_has_no_debuginfo_or_incremental_files() {
    let w = workflow();
    let env = w
        .split("\nenv:\n")
        .nth(1)
        .and_then(|s| s.split("\ndefaults:").next())
        .expect("a workflow-level `env:` before `defaults:`");
    for needed in [
        "  CARGO_PROFILE_DEV_DEBUG: \"0\"",
        "  CARGO_INCREMENTAL: \"0\"",
    ] {
        assert!(env.lines().any(|l| l == needed), "{needed}: {env}");
    }
    // Nothing overrides them: the test profile takes `debug` from the dev profile.
    assert_eq!(w.matches("CARGO_PROFILE_DEV_DEBUG").count(), 1, "{w}");
    assert_eq!(w.matches("CARGO_INCREMENTAL").count(), 1, "{w}");
    assert!(!w.contains("CARGO_PROFILE_TEST"), "{w}");
    assert!(!read(&repo().join("app/Cargo.toml")).contains("[profile.test"));
}

#[test]
fn unused_sdks_are_removed_before_anything_is_built() {
    let w = workflow();
    let heads = step_heads(&w);
    let free = step_at(&heads, "Free disk space");
    assert!(free > 0, "after the checkout, which `app/` comes from");
    assert!(free < step_at(&heads, "llvm-tools"), "{heads:?}");
    assert!(free < step_at(&heads, "fetch"), "{heads:?}");

    // Read, never run: it removes directories.
    let script = step_script("Free disk space");
    assert!(script.contains("sudo rm -rf "), "{script}");
    let mut paths: Vec<&str> = script
        .split_whitespace()
        .map(|t| t.trim_matches(['"', '\'', ';']))
        .filter(|t| t.starts_with('/'))
        .map(|t| t.trim_end_matches('/'))
        .collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        [
            "/opt/ghc",
            "/opt/hostedtoolcache/CodeQL",
            "/usr/local/lib/android",
            "/usr/local/share/boost",
            "/usr/share/dotnet",
        ],
        "{script}"
    );
}

#[test]
fn disk_use_is_printed_before_and_after_the_coverage_step() {
    let w = workflow();
    let heads = step_heads(&w);
    let coverage = step_at(&heads, "coverage");
    assert_eq!(step_at(&heads, "Disk before coverage") + 1, coverage);
    assert_eq!(step_at(&heads, "Disk after coverage"), coverage + 1);
    let after = w
        .split("\n      - name: Disk after coverage\n")
        .nth(1)
        .and_then(|s| s.split("\n      - ").next())
        .unwrap();
    assert!(after.contains("!cancelled()"), "{after}");

    let steps = Steps::new("disk", "", "");
    let df = steps.root.join("bin/df");
    fs::write(
        &df,
        "#!/usr/bin/env bash\necho 'Filesystem Size Used Avail Use% Mounted on'\n\
         echo '/dev/root 72G 60G 12G 84% /'\n",
    )
    .unwrap();
    fs::set_permissions(&df, fs::Permissions::from_mode(0o755)).unwrap();

    let before = steps.run("Disk before coverage", 0);
    assert!(before.status.success(), "{}", text(&before));
    assert!(text(&before).contains("/dev/root 72G"), "{}", text(&before));

    // The log needs a login, so the space left is also an annotation.
    let o = steps.run("Disk after coverage", 0);
    assert!(o.status.success(), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.lines().any(|l| l.starts_with("/dev/root 72G")), "{out}");
    let notices: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with("::notice::"))
        .collect();
    assert_eq!(notices.len(), 1, "{out}");
    assert!(notices[0].contains("12G"), "{notices:?}");
}

#[test]
fn the_job_uses_only_githubs_own_actions() {
    // No build cache: restoring and saving it costs disk, and a weekly job gains little.
    let w = workflow();
    for u in w.lines().filter_map(|l| l.split("uses:").nth(1)) {
        assert!(u.trim().starts_with("actions/"), "{u}");
    }
}
