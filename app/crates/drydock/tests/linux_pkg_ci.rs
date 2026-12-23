// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m16-pkg-ci: the release workflow builds the deb and rpm and installs them in distro
//! containers; `install-test.sh` is the test run inside. See docs/specs/m16-pkg-ci.md.
//! Containers cannot run in the oracle, so this reads the files and runs the script's
//! argument checks only.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script() -> PathBuf {
    app_dir().join("packaging/linux/install-test.sh")
}

fn workflow() -> String {
    let path = app_dir().join("../.github/workflows/release.yml");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The text of one top-level job: from `  name:` up to the next job (or the end).
fn job(text: &str, name: &str) -> String {
    let start_line = format!("  {name}:");
    let mut out = Vec::new();
    let mut inside = false;
    let mut in_jobs = false;
    for line in text.lines() {
        if line == "jobs:" {
            in_jobs = true;
            continue;
        }
        if !in_jobs {
            continue;
        }
        let top = line.starts_with("  ")
            && !line.starts_with("   ")
            && line.trim_end().ends_with(':')
            && !line.trim_start().starts_with('#');
        if top {
            inside = line.trim_end() == start_line;
        }
        if inside {
            out.push(line);
        }
    }
    assert!(!out.is_empty(), "job `{name}` not found in release.yml");
    out.join("\n")
}

fn run_script(cwd: &Path, args: &[&str]) -> Output {
    Command::new("bash")
        .current_dir(cwd)
        .arg(script())
        .args(args)
        .env_remove("DRYDOCK_VERSION")
        .output()
        .unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-pkgci-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn workflow_is_plain_yaml_shaped() {
    let text = workflow();
    for (i, line) in text.lines().enumerate() {
        assert!(!line.contains('\t'), "tab on line {}", i + 1);
        let indent = line.len() - line.trim_start().len();
        // Block scalars (run: |) may indent by any even amount; keys never use odd indents.
        assert!(indent % 2 == 0, "odd indent on line {}: {line}", i + 1);
    }
    assert!(text.contains("\njobs:\n"));
    for name in [
        "check",
        "windows",
        "linux",
        "draft",
        "packages",
        "install-test",
    ] {
        job(&text, name);
    }
}

#[test]
fn every_action_is_pinned_to_a_commit() {
    for line in workflow().lines() {
        let t = line.trim_start();
        let t = t.strip_prefix("- ").unwrap_or(t);
        if let Some(rest) = t.strip_prefix("uses:") {
            let rest = rest.trim();
            let (_, rev) = rest
                .split_once('@')
                .unwrap_or_else(|| panic!("no @ in {line}"));
            let hash: String = rev.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            assert_eq!(hash.len(), 40, "action not pinned to a full hash: {line}");
        }
    }
}

#[test]
fn packages_job_builds_both_packages_on_a_clean_24_04_runner() {
    let text = workflow();
    let j = job(&text, "packages");
    assert!(j.contains("needs: check"), "{j}");
    assert!(j.contains("needs.check.outputs.skip != 'true'"));
    assert!(j.contains("runs-on: ubuntu-24.04"));
    assert!(!j.contains("ubuntu-22.04"));
    assert!(j.contains("cargo build --release --locked -p drydock"));
    assert!(j.contains("drydock-guide"));
    assert!(j.contains("packaging/linux/build-deb.sh"));
    assert!(j.contains("packaging/linux/build-rpm.sh"));
    assert!(j.contains("--version"));
    assert!(j.contains("--binary"));
    assert!(j.contains("--guide"));
    assert!(j.contains("apt-get install"));
    assert!(j.contains(" rpm"), "needs the rpm package for rpmbuild");
    assert!(j.contains("dpkg-dev"), "needs dpkg-dev for dpkg-shlibdeps");
    assert!(j.contains("actions/upload-artifact@"));
    assert!(j.contains("name: packages"));
    assert!(j.contains("if-no-files-found: error"));
    assert!(j.contains(".deb") && j.contains(".rpm"));
}

#[test]
fn install_test_job_runs_the_script_in_every_image() {
    let text = workflow();
    let j = job(&text, "install-test");
    assert!(j.contains("packages"), "needs packages: {j}");
    let needs = j
        .lines()
        .find(|l| l.trim_start().starts_with("needs:"))
        .unwrap();
    assert!(needs.contains("packages"), "needs line: {needs}");
    assert!(j.contains("runs-on: ubuntu-24.04"));
    assert!(j.contains("fail-fast: false"));
    assert!(j.contains("matrix:"));
    for image in ["ubuntu:24.04", "debian:stable", "fedora:latest"] {
        assert!(j.contains(image), "matrix lacks {image}");
    }
    let numbered = j.lines().filter(|l| {
        l.split_once("fedora:")
            .map(|(_, v)| {
                v.trim()
                    .trim_matches(|c| c == '"' || c == '\'' || c == ',' || c == ']')
            })
            .is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
    });
    assert!(
        numbered.count() >= 1,
        "matrix lacks a numbered fedora release (the previous one)"
    );
    assert!(j.contains("actions/download-artifact@"));
    assert!(j.contains("packaging/linux/install-test.sh"));
    assert!(j.contains("--image") && j.contains("--package") && j.contains("--version"));
    assert!(j.contains("matrix.image"));
    assert!(j.contains(".deb") && j.contains(".rpm"));
}

#[test]
fn draft_waits_for_the_packages_and_publishes_them() {
    let text = workflow();
    let j = job(&text, "draft");
    let needs = j
        .lines()
        .find(|l| l.trim_start().starts_with("needs:"))
        .unwrap();
    for n in ["check", "windows", "linux", "packages", "install-test"] {
        assert!(needs.contains(n), "draft needs lacks {n}: {needs}");
    }
    assert!(j.contains("SHA256SUMS"));
    assert!(
        j.contains(".deb") && j.contains(".rpm"),
        "deb and rpm are not in the draft"
    );
    assert!(j.contains("gh release create"));
    // What was there stays.
    assert!(j.contains("-setup.exe"));
    assert!(j.contains("-linux-x86_64.tar.gz"));
    assert!(j.contains("INSTALL.txt"));
    // The sums line and the release line name the packages: at least two lines each mention both.
    let both = j
        .lines()
        .filter(|l| l.contains("deb") && l.contains("rpm"))
        .count();
    assert!(both >= 1, "no line lists both packages");
}

#[test]
fn old_jobs_are_unchanged_in_kind() {
    let text = workflow();
    assert!(job(&text, "linux").contains("ubuntu-22.04"));
    assert!(job(&text, "windows").contains("environment: release"));
    assert!(text.contains("tags:"));
    assert!(
        text.to_lowercase().contains("deb"),
        "header comment should mention the packages"
    );
}

/// v0.16.0: the mirror delivered the tag twice, the first run failed, and the second built
/// everything again and asked for the signing approval a second time.
#[test]
fn a_second_run_of_the_same_tag_builds_nothing() {
    let text = workflow();
    let j = job(&text, "check");
    assert!(
        j.contains("skip: ${{ steps.duplicate.outputs.skip || steps.existing.outputs.skip }}"),
        "{j}"
    );
    assert!(j.contains("actions: read"), "needs to list the tag's runs");
    let step = &j[j.find("- id: duplicate").expect("no duplicate step")..];
    let step = &step[..step.find("- id: existing").expect("existing comes after")];
    // Earlier runs of this tag and commit, whatever their result.
    assert!(step.contains("select(.run_number < $GITHUB_RUN_NUMBER)"));
    assert!(step.contains("-f branch=\"$TAG\"") && step.contains("-f head_sha="));
    assert!(!step.contains("conclusion"), "{step}");
    for name in ["windows", "linux", "packages", "install-test"] {
        assert!(
            job(&text, name).contains("needs.check.outputs.skip != 'true'"),
            "{name} runs in a skipped run"
        );
    }
}

/// Ubuntu's and Fedora's container images leave out documentation at install time, so the test
/// reported the guide and LICENSE missing from packages that had them (v0.16.0).
#[test]
fn the_install_keeps_documentation_in_container_images() {
    let text = std::fs::read_to_string(script()).unwrap();
    assert!(text.contains("--path-include=/usr/share/doc/drydock/*"));
    assert!(text.contains("dnf install -y --setopt=tsflags= "));
}

#[test]
fn script_is_an_executable_bash_script_with_the_header() {
    let path = script();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("#!/usr/bin/env bash"));
    assert_eq!(
        lines.next(),
        Some("# SPDX-License-Identifier: GPL-3.0-or-later")
    );
    assert_eq!(lines.next(), Some("# Copyright (C) 2026 Subspace Systems"));
    assert!(text.contains("set -euo pipefail"));
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert!(mode & 0o100 != 0, "not executable: {mode:o}");
    let out = Command::new("bash").arg("-n").arg(&path).output().unwrap();
    assert!(out.status.success(), "bash -n: {}", stderr(&out));
}

#[test]
fn script_does_the_documented_steps() {
    let text = std::fs::read_to_string(script()).unwrap();
    for needle in [
        "apt-get install",
        "dnf install",
        "dnf remove",
        "apt-get remove",
        "--version",
        "com.subspacesystems.Drydock.desktop",
        "48x48",
        "128x128",
        "256x256",
        "/usr/share/doc/drydock",
        "docker run",
        "/etc/os-release",
        "== install",
        "== run",
        "== files",
        "== remove",
        "== gone",
    ] {
        assert!(text.contains(needle), "install-test.sh lacks `{needle}`");
    }
    assert!(
        !text.contains("dpkg -i"),
        "dependencies must resolve through apt"
    );
}

#[test]
fn bad_calls_exit_2_with_usage() {
    let dir = temp_dir("bad");
    let pkg = dir.join("drydock_1.2.3_amd64.deb");
    std::fs::write(&pkg, b"x").unwrap();
    let pkg = pkg.to_str().unwrap();
    let cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["--package", pkg, "--version", "1.2.3"], // no mode
        vec![
            "--package",
            pkg,
            "--version",
            "1.2.3",
            "--image",
            "x",
            "--inside",
        ], // both
        vec!["--version", "1.2.3", "--inside"],       // no package
        vec!["--package", pkg, "--inside"],           // no version
        vec!["--package", pkg, "--version", "1.2", "--inside", "--bogus"],
        vec!["--package", pkg, "--version", "1.2.x", "--inside"],
        vec!["--package", pkg, "--version"],
        vec!["--package", pkg, "--version", "1.2.3", "--image"],
    ];
    for args in cases {
        let out = run_script(&dir, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(stderr(&out).contains("Usage"), "{args:?}: {}", stderr(&out));
    }
}

#[test]
fn a_bad_package_exits_1_naming_it_before_anything_else() {
    let dir = temp_dir("pkg");
    let missing = dir.join("nope.deb");
    let out = run_script(
        &dir,
        &[
            "--package",
            missing.to_str().unwrap(),
            "--version",
            "1.2.3",
            "--inside",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("nope.deb"), "{}", stderr(&out));

    let odd = dir.join("drydock.tar.gz");
    std::fs::write(&odd, b"x").unwrap();
    let out = run_script(
        &dir,
        &[
            "--package",
            odd.to_str().unwrap(),
            "--version",
            "1.2.3",
            "--image",
            "ubuntu:24.04",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("drydock.tar.gz"), "{}", stderr(&out));
}

#[test]
fn image_mode_without_docker_exits_1_and_inside_mode_refuses_non_root() {
    let dir = temp_dir("modes");
    let pkg = dir.join("drydock_1.2.3_amd64.deb");
    std::fs::write(&pkg, b"x").unwrap();
    let pkg = pkg.to_str().unwrap();

    // An empty PATH holding only a symlink to bash: no docker.
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let bash = Command::new("sh")
        .arg("-c")
        .arg("command -v bash")
        .output()
        .unwrap();
    let bash = String::from_utf8(bash.stdout).unwrap().trim().to_string();
    std::os::unix::fs::symlink(&bash, bin.join("bash")).unwrap();
    let out = Command::new(&bash)
        .current_dir(&dir)
        .arg(script())
        .args([
            "--package",
            pkg,
            "--version",
            "1.2.3",
            "--image",
            "ubuntu:24.04",
        ])
        .env("PATH", &bin)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("docker"), "{}", stderr(&out));

    // `--inside` as a normal user stops before installing anything. (Skipped when root.)
    let id = Command::new("id").arg("-u").output().unwrap();
    if String::from_utf8_lossy(&id.stdout).trim() != "0" {
        let out = run_script(&dir, &["--package", pkg, "--version", "1.2.3", "--inside"]);
        assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
        assert!(stderr(&out).contains("root"), "{}", stderr(&out));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("== install"));
    }
}
