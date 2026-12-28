// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m15-mac-ci-test-fix: the packaging scripts run on a Mac's BSD tools and its bash 3.2, and the
//! macOS job's test runner prints each failing test's panic message at the end of its output.
//! Nobody can run the macOS job from here, so these read the scripts as text and run
//! `packaging/macos/ci-test.sh` against a stub `cargo`.
//! See docs/specs/m15-mac-ci-test-fix.md.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn packaging() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging")
}

/// The script's lines without comments and blank lines.
fn code(rel: &str) -> Vec<String> {
    std::fs::read_to_string(packaging().join(rel))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

// ---- BSD tools ------------------------------------------------------------------------------

#[test]
fn no_script_uses_realpath_flags_that_macos_lacks() {
    for script in [
        "release.sh",
        "publish.sh",
        "sign-github-release.sh",
        "macos/bundle.sh",
    ] {
        for line in code(script) {
            assert!(
                !line.contains("realpath -") && !line.contains("realpath --"),
                "{script}: macOS realpath takes no options (-m needs a GNU one): {line}"
            );
        }
    }
}

#[test]
fn scripts_that_checksum_fall_back_to_shasum() {
    for script in ["release.sh", "sign-github-release.sh"] {
        let lines = code(script);
        assert!(
            lines.iter().any(|l| l.contains("sha256sum")),
            "{script} still checksums with sha256sum where it exists"
        );
        assert!(
            lines.iter().any(|l| l.contains("shasum -a 256")),
            "{script}: macOS has `shasum -a 256`, not sha256sum"
        );
    }
}

#[test]
fn no_script_resolves_the_sign_command_through_symlinks() {
    // macOS temp dirs live behind /var -> /private/var; a resolved path no longer matches the
    // one the caller passed.
    for line in code("release.sh") {
        assert!(
            !line.contains("realpath"),
            "release.sh: make a path absolute with cd and pwd (no -P): {line}"
        );
    }
}

// ---- bash 3.2 -------------------------------------------------------------------------------

/// With `set -u`, bash 3.2 treats `"${x[@]}"` of an empty array as an unbound variable. Every
/// array the script starts as `x=()` must be expanded as `${x[@]+"${x[@]}"}`.
#[test]
fn ci_test_sh_expands_possibly_empty_arrays_safely_for_bash_3() {
    let lines = code("macos/ci-test.sh");
    assert!(lines.iter().any(|l| l.contains("set -euo pipefail")));
    let arrays: Vec<String> = lines
        .iter()
        .filter_map(|l| l.strip_suffix("=()").map(str::to_string))
        .collect();
    assert!(
        arrays.len() >= 2,
        "the script starts arrays empty: {arrays:?}"
    );
    for name in &arrays {
        let bare = format!("\"${{{name}[@]}}\"");
        let guarded = format!("${{{name}[@]+\"${{{name}[@]}}\"}}");
        for line in &lines {
            let rest = line.replace(&guarded, "");
            assert!(
                !rest.contains(&bare),
                "{name} may be empty: expand it as {guarded}: {line}"
            );
        }
    }
}

// ---- failing tests are readable from the end of the output ----------------------------------

const PANICKING_CARGO: &str = r#"#!/usr/bin/env bash
case " $* " in
    *" --doc "*) exit 0 ;;
esac
echo "running 1 test"
echo "test the_menu_shows_cmd ... FAILED"
echo
echo "failures:"
echo
echo "---- the_menu_shows_cmd stdout ----"
echo "thread 'the_menu_shows_cmd' panicked at tests/menus_items.rs:75:5:"
echo "File menu lacks Ctrl+N"
echo "note: run with \`RUST_BACKTRACE=1\` environment variable to display a backtrace"
for i in $(seq 1 120); do echo "   Compiling filler-$i v0.1.0"; done
echo "error: 1 target failed:"
echo "    \`-p drydock --test menus_items\`"
exit 101
"#;

fn run_ci_test(has_gpu: &str, cargo_body: &str, name: &str) -> Output {
    let root =
        std::env::temp_dir().join(format!("drydock-mac-scripts-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let cargo = root.join("cargo");
    std::fs::write(&cargo, cargo_body).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = Command::new("bash")
        .arg(packaging().join("macos/ci-test.sh"))
        .env("CARGO", &cargo)
        .env("HAS_GPU", has_gpu)
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .expect("bash runs");
    let _ = std::fs::remove_dir_all(&root);
    out
}

fn combined(o: &Output) -> Vec<String> {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
    .lines()
    .map(str::to_string)
    .collect()
}

#[test]
fn a_failing_run_ends_with_each_failing_tests_panic_message() {
    for gpu in ["true", "false"] {
        let out = run_ci_test(gpu, PANICKING_CARGO, &format!("fail-{gpu}"));
        assert!(!out.status.success(), "HAS_GPU={gpu}: still fails");
        let lines = combined(&out);
        let tail: Vec<&String> = lines.iter().rev().take(30).collect();
        assert!(
            tail.iter()
                .any(|l| l.contains("panicked at tests/menus_items.rs:75:5")),
            "HAS_GPU={gpu}: the panic location is in the last 30 lines: {tail:?}"
        );
        assert!(
            tail.iter().any(|l| l.contains("File menu lacks Ctrl+N")),
            "HAS_GPU={gpu}: the panic message is in the last 30 lines: {tail:?}"
        );
    }
}

#[test]
fn a_passing_run_prints_no_failure_summary() {
    let ok = "#!/usr/bin/env bash\necho 'test result: ok. 3 passed'\nexit 0\n";
    for gpu in ["true", "false"] {
        let out = run_ci_test(gpu, ok, &format!("ok-{gpu}"));
        assert!(out.status.success(), "HAS_GPU={gpu}: {:?}", combined(&out));
        assert!(
            !combined(&out).iter().any(|l| l.contains("panicked at")),
            "HAS_GPU={gpu}: nothing to report"
        );
    }
}

#[test]
fn the_annotation_step_also_names_the_failed_targets_in_the_log() {
    // The thread log keeps only the end of the job log: the step's own stdout must hold the
    // messages, not just the `::error` annotations.
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.github/workflows/macos.yml"),
    )
    .unwrap();
    let at = text.find("Failed tests as annotations").expect("the step");
    let step = &text[at..];
    assert!(
        step.contains("panicked at") && step.contains("::error title=test failure::"),
        "still annotates"
    );
    assert!(
        step.contains("grep") && step.contains("-A"),
        "also prints each panic with its message lines (grep -A) to the log"
    );
}
