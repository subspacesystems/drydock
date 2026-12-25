// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m17-test-packaging: `DRYDOCK_PKG_NO_COMPRESS=1` makes `build-deb.sh` and `build-rpm.sh` write
//! uncompressed packages; otherwise they stay compressed. Builds skip themselves when the tools
//! are missing. See docs/specs/m17-test-packaging.md.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

mod pkg_common;
use pkg_common::{NO_COMPRESS, STAND_IN_LEN, stand_in};

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Run `script` with the variable set to `value` (or unset) and return the package's size.
fn package_size(script: &str, test: &str, value: Option<&str>) -> u64 {
    let dir = std::env::temp_dir().join(format!("drydock-compress-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let home = dir.join("home");
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&home).unwrap();
    let mut command = Command::new("bash");
    command
        .current_dir(&dir)
        .env("HOME", &home)
        .env_remove(NO_COMPRESS)
        .arg(app_dir().join("packaging/linux").join(script))
        .args(["--version", "1.2.3", "--binary", stand_in(), "--out"])
        .arg(&out_dir);
    if let Some(value) = value {
        command.env(NO_COMPRESS, value);
    }
    let out = command.output().expect("bash runs");
    assert!(
        out.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let package = std::fs::read_dir(&out_dir)
        .unwrap()
        .next()
        .expect("one package")
        .unwrap()
        .path();
    let size = std::fs::metadata(&package).unwrap().len();
    let _ = std::fs::remove_dir_all(&dir);
    size
}

/// The stand-in is 4 MiB of mostly zeros: a compressed package is far smaller.
fn check(script: &str, name: &str) {
    let plain = package_size(script, &format!("{name}-plain"), Some("1"));
    assert!(
        plain >= STAND_IN_LEN,
        "{script} with {NO_COMPRESS}=1 still compresses: {plain} bytes"
    );
    for (case, value) in [("unset", None), ("empty", Some("")), ("zero", Some("0"))] {
        let size = package_size(script, &format!("{name}-{case}"), value);
        assert!(
            size < STAND_IN_LEN / 4,
            "{script} ({case}) is not compressed: {size} bytes"
        );
    }
}

#[test]
fn deb_is_uncompressed_only_when_asked() {
    if !have("dpkg-deb") {
        eprintln!("skipped: dpkg-deb is not installed");
        return;
    }
    check("build-deb.sh", "deb");
}

#[test]
fn rpm_is_uncompressed_only_when_asked() {
    if !(have("rpmbuild") && have("rpm")) {
        eprintln!("skipped: rpmbuild or rpm not installed");
        return;
    }
    check("build-rpm.sh", "rpm");
}

#[test]
fn ci_and_release_packages_stay_compressed() {
    let workflows = app_dir().join("../.github/workflows");
    for entry in std::fs::read_dir(workflows).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains(NO_COMPRESS),
            "{} turns compression off",
            path.display()
        );
    }
}
