// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m16-rpm: `packaging/linux/build-rpm.sh` and `drydock.spec` build an `.rpm` from the tree
//! `stage.sh` lays out. Builds skip themselves when `rpmbuild` or `rpm` is missing.
//! See docs/specs/m16-rpm.md.

#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use drydock::window_icon::APP_ID;

mod pkg_common;
use pkg_common::{NO_COMPRESS, stand_in};

fn packaging() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/linux")
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn have_rpm() -> bool {
    have("rpmbuild") && have("rpm")
}

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-rpm-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run build-rpm.sh from `cwd` with HOME pointing at `home`.
fn build(cwd: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new("bash")
        .current_dir(cwd)
        .env("HOME", home)
        .env(NO_COMPRESS, "1")
        .arg(packaging().join("build-rpm.sh"))
        .args(args)
        .output()
        .expect("bash runs")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn fixture_guide(dir: &Path) -> PathBuf {
    let guide = dir.join("guide-in");
    std::fs::create_dir_all(guide.join("a")).unwrap();
    std::fs::write(guide.join("index.html"), "<html>index</html>").unwrap();
    std::fs::write(guide.join("a/b.html"), "<html>b</html>").unwrap();
    guide
}

struct Built {
    rpm: PathBuf,
}

/// Build once with a guide, version 1.2.3, release 3; shared by the tests that only inspect.
fn built_with_guide() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let dir = temp_dir("shared");
        let guide = fixture_guide(&dir);
        let out = dir.join("out");
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let o = build(
            &dir,
            &home,
            &[
                "--binary",
                stand_in(),
                "--version",
                "1.2.3",
                "--release",
                "3",
                "--guide",
                guide.to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ],
        );
        assert!(o.status.success(), "build-rpm.sh failed: {}", stderr(&o));
        assert!(
            !stderr(&o).contains("bogus date"),
            "the %changelog date is valid: {}",
            stderr(&o)
        );
        let last = String::from_utf8_lossy(&o.stdout)
            .trim()
            .lines()
            .last()
            .unwrap()
            .to_string();
        let rpm = PathBuf::from(&last);
        assert!(
            rpm.is_file(),
            "the last stdout line is the rpm path: {last}"
        );
        assert_eq!(rpm.parent().unwrap(), out, "the rpm is in --out");
        Built { rpm }
    })
}

fn rpm_q(rpm: &Path, args: &[&str]) -> String {
    let o = Command::new("rpm")
        .arg("-qp")
        .args(args)
        .arg(rpm)
        .output()
        .expect("rpm runs");
    assert!(o.status.success(), "rpm -qp {args:?}: {}", stderr(&o));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// `rpm -qp --dump`: (path, size, digest, mode octal string, owner, group) per entry.
fn dump(rpm: &Path) -> Vec<(String, String, String, String, String, String)> {
    rpm_q(rpm, &["--dump"])
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            (
                f[0].to_string(),
                f[1].to_string(),
                f[3].to_string(),
                f[4].to_string(),
                f[5].to_string(),
                f[6].to_string(),
            )
        })
        .collect()
}

#[test]
fn the_package_lists_exactly_these_files() {
    if !have_rpm() {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    let b = built_with_guide();
    // `rpm -qplv` marks directories with a leading `d`.
    let verbose = rpm_q(&b.rpm, &["-lv"]);
    let mut files = BTreeSet::new();
    let mut dirs = BTreeSet::new();
    for line in verbose.lines() {
        let path = line.rsplit(' ').next().unwrap().to_string();
        if line.starts_with('d') {
            dirs.insert(path);
        } else {
            files.insert(path);
        }
    }
    let want: BTreeSet<String> = [
        "/usr/bin/drydock".to_string(),
        format!("/usr/share/applications/{APP_ID}.desktop"),
        format!("/usr/share/icons/hicolor/48x48/apps/{APP_ID}.png"),
        format!("/usr/share/icons/hicolor/128x128/apps/{APP_ID}.png"),
        format!("/usr/share/icons/hicolor/256x256/apps/{APP_ID}.png"),
        "/usr/share/doc/drydock/README.md".to_string(),
        "/usr/share/doc/drydock/NOTICE".to_string(),
        "/usr/share/doc/drydock/LICENSE".to_string(),
        "/usr/share/doc/drydock/copyright".to_string(),
        "/usr/share/doc/drydock/guide/index.html".to_string(),
        "/usr/share/doc/drydock/guide/a/b.html".to_string(),
    ]
    .into_iter()
    .collect();
    assert_eq!(
        files, want,
        "no build-id links, no debug files, nothing else"
    );
    // The package owns only its own directories, never /usr, /usr/bin, hicolor and the like.
    for d in &dirs {
        assert!(
            d == "/usr/share/doc/drydock" || d.starts_with("/usr/share/doc/drydock/"),
            "package owns a system directory: {d}"
        );
    }
    assert!(dirs.contains("/usr/share/doc/drydock"));
}

#[test]
fn owner_modes_and_digests_come_from_the_staged_tree() {
    if !have_rpm() {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    let b = built_with_guide();
    let sum = Command::new("sha256sum").arg(stand_in()).output().unwrap();
    let bin_sum = String::from_utf8_lossy(&sum.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    for (path, _size, digest, mode, owner, group) in dump(&b.rpm) {
        assert_eq!((owner.as_str(), group.as_str()), ("root", "root"), "{path}");
        // `--dump` also lists the directories the package owns (mode 040755).
        if mode.starts_with("04") {
            assert!(mode.ends_with("755"), "{path}: {mode}");
            continue;
        }
        if path == "/usr/bin/drydock" {
            assert!(mode.ends_with("755"), "{path}: {mode}");
            assert_eq!(
                digest, bin_sum,
                "the binary is shipped as is (not stripped)"
            );
        } else {
            assert!(mode.ends_with("644"), "{path}: {mode}");
        }
    }
}

#[test]
fn name_version_release_license_and_summary() {
    if !have_rpm() {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    let b = built_with_guide();
    let q = rpm_q(
        &b.rpm,
        &[
            "--qf",
            "%{NAME}|%{VERSION}|%{RELEASE}|%{LICENSE}|%{SUMMARY}|%{DESCRIPTION}",
        ],
    );
    let f: Vec<&str> = q.split('|').collect();
    assert_eq!(
        &f[..4],
        ["drydock", "1.2.3", "3", "GPL-3.0-or-later"],
        "{q}"
    );
    assert!(!f[4].trim().is_empty(), "summary");
    assert!(!f[5].trim().is_empty(), "description");
    assert!(
        !f[4].to_lowercase().contains("sketchup"),
        "no third-party marks"
    );
    // Default release is 1 and file name follows rpm's convention.
    let name = b.rpm.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        name.starts_with("drydock-1.2.3-3.") && name.ends_with(".rpm"),
        "{name}"
    );
}

#[test]
fn requires_come_from_the_binary_and_are_not_debian_specific() {
    if !have_rpm() {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    let b = built_with_guide();
    let req = rpm_q(&b.rpm, &["--requires"]);
    assert!(
        req.lines().any(|l| l.starts_with("libc.so.6")),
        "requires libc:\n{req}"
    );
    for l in req.lines() {
        let low = l.to_lowercase();
        assert!(
            !low.contains("debian") && !low.contains("dpkg") && !low.contains("-linux-gnu"),
            "distro-specific require: {l}"
        );
    }
}

#[test]
fn the_license_file_is_marked_as_a_license() {
    if !have_rpm() {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    let b = built_with_guide();
    let lic = rpm_q(&b.rpm, &["-L"]);
    let set: BTreeSet<&str> = lic.lines().collect();
    assert!(set.contains("/usr/share/doc/drydock/LICENSE"), "{lic}");
    assert!(!set.contains("/usr/bin/drydock"));
}

#[test]
fn scriptlets_only_use_tools_that_exist() {
    if !have_rpm() {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    let b = built_with_guide();
    let scripts = rpm_q(&b.rpm, &["--scripts"]);
    // Anything that runs a cache updater first checks that it is installed, and never fails.
    for tool in ["gtk-update-icon-cache", "update-desktop-database"] {
        for line in scripts.lines().filter(|l| l.contains(tool)) {
            assert!(
                line.contains("command -v")
                    || line.contains("which")
                    || line.contains("||")
                    || line.contains("&&"),
                "unguarded call: {line}"
            );
        }
    }
    assert!(
        !scripts.contains("dpkg") && !scripts.contains("apt-get"),
        "{scripts}"
    );
}

#[test]
fn building_leaves_nothing_behind_and_works_without_a_guide() {
    if !have_rpm() {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    let dir = temp_dir("clean");
    let home = dir.join("home");
    let cwd = dir.join("cwd");
    let out = dir.join("out/nested");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    let o = build(
        &cwd,
        &home,
        &[
            "--binary",
            stand_in(),
            "--version",
            "0.9.0",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(o.status.success(), "{}", stderr(&o));
    // --out is created; exactly one rpm in it; release defaults to 1.
    let names: Vec<String> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].starts_with("drydock-0.9.0-1."), "{names:?}");
    // Neither the cwd nor $HOME got an rpmbuild tree or other litter.
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
    let left: Vec<_> = std::fs::read_dir(&home)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert!(left.is_empty(), "HOME was written to: {left:?}");
    let files = rpm_q(&out.join(&names[0]), &["-l"]);
    assert!(!files.contains("/guide"), "no guide staged: {files}");
    assert!(files.contains("/usr/bin/drydock"));
    // Run again into the same --out: still one rpm of that name, replaced.
    let o = build(
        &cwd,
        &home,
        &[
            "--binary",
            stand_in(),
            "--version",
            "0.9.0",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn bad_calls_fail_with_the_right_status_and_write_nothing() {
    // Arguments are checked before rpmbuild is looked for, so this runs everywhere.
    let dir = temp_dir("bad");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let out = dir.join("out");
    let o = out.to_str().unwrap();
    let missing = dir.join("nope");
    let cases: Vec<(Vec<&str>, i32)> = vec![
        (vec![], 2),
        (vec!["--binary", stand_in(), "--out", o], 2), // no version
        (vec!["--binary", stand_in(), "--version", "1.2.3"], 2), // no out
        (vec!["--version", "1.2.3", "--out", o], 2),   // no binary
        (
            vec![
                "--binary",
                stand_in(),
                "--version",
                "1.2",
                "--out",
                o,
                "--bogus",
            ],
            2,
        ),
        (
            vec!["--binary", stand_in(), "--version", "1.2.x", "--out", o],
            2,
        ),
        (
            vec![
                "--binary",
                stand_in(),
                "--version",
                "1.2.3",
                "--out",
                o,
                "--release",
                "a-b",
            ],
            2,
        ),
        (vec!["--binary", stand_in(), "--version"], 2),
        (
            vec![
                "--binary",
                missing.to_str().unwrap(),
                "--version",
                "1.2.3",
                "--out",
                o,
            ],
            1,
        ),
        (
            vec![
                "--binary",
                stand_in(),
                "--version",
                "1.2.3",
                "--out",
                o,
                "--guide",
                missing.to_str().unwrap(),
            ],
            1,
        ),
    ];
    for (args, want) in cases {
        let r = build(&dir, &home, &args);
        assert_eq!(r.status.code(), Some(want), "{args:?}: {}", stderr(&r));
        assert!(!stderr(&r).is_empty(), "{args:?}: says why");
        assert!(!out.exists(), "{args:?}: nothing written");
    }
}

#[test]
fn spec_file_is_licensed_and_has_no_build_step() {
    let spec = std::fs::read_to_string(packaging().join("drydock.spec")).unwrap();
    assert!(spec.contains("License:") && spec.contains("GPL-3.0-or-later"));
    assert!(spec.contains("Name:") && spec.contains("drydock"));
    assert!(
        spec.contains("debug_package"),
        "debuginfo is disabled with a comment"
    );
    assert!(
        !spec.contains("\n%build"),
        "the binary is built by cargo, not rpm"
    );
    assert!(spec.contains("stage.sh"), "%install calls stage.sh");
    assert!(spec.contains("%license"));
    let script = std::fs::read_to_string(packaging().join("build-rpm.sh")).unwrap();
    assert!(script.starts_with("#!/usr/bin/env bash"));
    assert!(script.contains("SPDX-License-Identifier: GPL-3.0-or-later"));
    assert!(script.contains("--define"));
}

/// Day of week for a date (0 = Sunday), Sakamoto's method.
fn weekday(y: i32, m: i32, d: i32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d).rem_euclid(7)
}

#[test]
fn changelog_entry_has_a_real_weekday() {
    // rpm warns "bogus date in %changelog" (and newer versions can refuse) when the day
    // name does not match the date. Runs everywhere, no rpm needed.
    let spec = std::fs::read_to_string(packaging().join("drydock.spec")).unwrap();
    let lines: Vec<&str> = spec.lines().filter(|l| l.starts_with("* ")).collect();
    assert!(!lines.is_empty(), "the spec has a changelog entry");
    let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    for l in lines {
        let f: Vec<&str> = l[2..].split_whitespace().collect();
        let m = months.iter().position(|m| *m == f[1]).expect("month name") as i32 + 1;
        let (d, y): (i32, i32) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        assert_eq!(f[0], days[weekday(y, m, d) as usize], "weekday in: {l}");
    }
}

/// CI run 51005386428: on the GitHub runner `rpmbuild` left an entry in `$HOME`, so
/// `building_leaves_nothing_behind_and_works_without_a_guide` failed. Which entry depends on
/// the rpm version, so this test uses a stand-in `rpmbuild` that writes into `$HOME` the way
/// the real one may. Runs everywhere, no rpm needed.
#[test]
fn rpmbuild_never_sees_the_callers_home() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakehome");
    let home = dir.join("home");
    let cwd = dir.join("cwd");
    let bin = dir.join("bin");
    let out = dir.join("out");
    for d in [&home, &cwd, &bin] {
        std::fs::create_dir_all(d).unwrap();
    }
    let fake = bin.join("rpmbuild");
    std::fs::write(
        &fake,
        r#"#!/bin/sh
# Stand-in rpmbuild: litters $HOME, then "builds" an rpm under the _topdir it was given.
mkdir -p "$HOME/.rpmbuild-litter" 2>/dev/null
top=
while [ $# -gt 0 ]; do
    if [ "$1" = "--define" ]; then
        case $2 in _topdir\ *) top=${2#_topdir } ;; esac
        shift
    fi
    shift
done
mkdir -p "$top/RPMS/x86_64"
echo fake > "$top/RPMS/x86_64/drydock-0.9.0-1.x86_64.rpm"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let o = Command::new("bash")
        .current_dir(&cwd)
        .env("HOME", &home)
        .env("PATH", path)
        .arg(packaging().join("build-rpm.sh"))
        .args(["--binary", stand_in(), "--version", "0.9.0", "--out"])
        .arg(&out)
        .output()
        .expect("bash runs");
    assert!(o.status.success(), "build-rpm.sh failed: {}", stderr(&o));
    assert!(out.join("drydock-0.9.0-1.x86_64.rpm").is_file());
    let left: Vec<_> = std::fs::read_dir(&home)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(
        left.is_empty(),
        "rpmbuild wrote into the caller's HOME: {left:?}"
    );
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
}
