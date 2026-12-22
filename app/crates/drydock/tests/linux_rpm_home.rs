// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m16-rpm-home-clean: `build-rpm.sh` must keep rpmbuild away from the caller's $HOME.
//! A stand-in `rpmbuild` that litters $HOME (as the real one does on some distros) is put
//! first on PATH, so this runs without rpm installed. See docs/specs/m16-rpm-home-clean.md.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_drydock");

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/linux/build-rpm.sh")
}

const FAKE_RPMBUILD: &str = r#"#!/usr/bin/env bash
# Stand-in rpmbuild: writes litter into $HOME, then "builds" an rpm under _topdir.
top=
while [ $# -gt 0 ]; do
    if [ "$1" = --define ]; then
        case $2 in _topdir\ *) top=${2#_topdir } ;; esac
        shift
    fi
    shift
done
mkdir -p "$HOME/.rpmdb" "$HOME/.cache/rpm"
echo x > "$HOME/.rpmmacros"
mkdir -p "$top/RPMS/x86_64"
echo rpm > "$top/RPMS/x86_64/drydock-0.9.0-1.x86_64.rpm"
"#;

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-rpmhome-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn run(dir: &Path, home: &Path, out: &Path) -> std::process::Output {
    let bin_dir = dir.join("fakebin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let fake = bin_dir.join("rpmbuild");
    std::fs::write(&fake, FAKE_RPMBUILD).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin_dir.display(), std::env::var("PATH").unwrap());
    Command::new("bash")
        .current_dir(dir.join("cwd"))
        .env("HOME", home)
        .env("PATH", path)
        .arg(script())
        .args(["--binary", BIN, "--version", "0.9.0", "--out"])
        .arg(out)
        .output()
        .expect("bash runs")
}

#[test]
fn rpmbuild_never_writes_into_the_callers_home() {
    let dir = temp_dir("litter");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(dir.join("cwd")).unwrap();
    let out = dir.join("out");
    let o = run(&dir, &home, &out);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(listing(&out), ["drydock-0.9.0-1.x86_64.rpm"]);
    assert_eq!(listing(&home), Vec::<String>::new(), "HOME has litter");
    assert_eq!(listing(&dir.join("cwd")), Vec::<String>::new());
}

#[test]
fn an_existing_rpmmacros_in_home_is_left_alone() {
    let dir = temp_dir("keep");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(dir.join("cwd")).unwrap();
    std::fs::write(home.join(".rpmmacros"), "mine\n").unwrap();
    let o = run(&dir, &home, &dir.join("out"));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(listing(&home), [".rpmmacros"]);
    assert_eq!(
        std::fs::read_to_string(home.join(".rpmmacros")).unwrap(),
        "mine\n"
    );
}
