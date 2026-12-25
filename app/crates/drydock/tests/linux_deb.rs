// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m16-deb: `packaging/linux/build-deb.sh` packs the staged tree into a `.deb`.
//! See docs/specs/m16-deb.md.

#![cfg(unix)]

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod pkg_common;
use pkg_common::{NO_COMPRESS, stand_in};

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script() -> PathBuf {
    app_dir().join("packaging/linux/build-deb.sh")
}

fn have(tool: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {tool}"))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// `true` (after printing why) when the test cannot run on this machine.
fn skip() -> bool {
    if have("dpkg-deb") {
        false
    } else {
        eprintln!("skipped: dpkg-deb is not installed");
        true
    }
}

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-deb-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture_guide(dir: &Path) -> PathBuf {
    let guide = dir.join("guide-in");
    std::fs::create_dir_all(guide.join("img")).unwrap();
    std::fs::write(guide.join("index.html"), "<html>index</html>").unwrap();
    std::fs::write(guide.join("img/x.png"), [137u8, 80, 78, 71]).unwrap();
    guide
}

fn build(cwd: &Path, args: &[&str]) -> Output {
    Command::new("bash")
        .current_dir(cwd)
        .arg("-c")
        .arg("umask 077; exec bash \"$@\"")
        .arg("build-deb")
        .arg(script())
        .args(args)
        .env(NO_COMPRESS, "1")
        .output()
        .expect("bash runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Build version 1.2.3 into `<temp>/out`; returns (temp dir, deb path).
fn built(test: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir(test);
    let guide = fixture_guide(&dir);
    let out_dir = dir.join("out");
    let out = build(
        &dir,
        &[
            "--version",
            "1.2.3",
            "--binary",
            stand_in(),
            "--guide",
            guide.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "build failed: {}", stderr(&out));
    (dir, out_dir.join("drydock_1.2.3_amd64.deb"))
}

fn dpkg_deb(args: &[&str], deb: &Path) -> String {
    let out = Command::new("dpkg-deb")
        .args(args)
        .arg(deb)
        .output()
        .expect("dpkg-deb runs");
    assert!(out.status.success(), "dpkg-deb {args:?}: {}", stderr(&out));
    stdout(&out)
}

fn field(deb: &Path, name: &str) -> String {
    dpkg_deb(&["-f"], deb); // the whole control file parses
    let out = Command::new("dpkg-deb")
        .args(["-f"])
        .arg(deb)
        .arg(name)
        .output()
        .unwrap();
    assert!(out.status.success(), "no field {name}");
    stdout(&out).trim_end().to_string()
}

fn extract_control(dir: &Path, deb: &Path) -> PathBuf {
    let ctl = dir.join("ctl");
    let out = Command::new("dpkg-deb")
        .arg("-e")
        .arg(deb)
        .arg(&ctl)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    ctl
}

#[test]
fn output_is_named_after_the_version_and_is_the_only_file() {
    if skip() {
        return;
    }
    let (dir, deb) = built("name");
    assert!(deb.is_file(), "{} missing", deb.display());
    let names: Vec<_> = std::fs::read_dir(dir.join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["drydock_1.2.3_amd64.deb"]);
}

#[test]
fn last_stdout_line_is_the_package_path() {
    if skip() {
        return;
    }
    let dir = temp_dir("stdout");
    let out_dir = dir.join("out");
    let out = build(
        &dir,
        &[
            "--version",
            "1.2.3",
            "--binary",
            stand_in(),
            "--out",
            out_dir.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    let last = text.lines().last().unwrap();
    assert!(last.ends_with("drydock_1.2.3_amd64.deb"), "{last}");
    assert!(Path::new(last).is_file(), "{last}");
}

#[test]
fn control_fields() {
    if skip() {
        return;
    }
    let (_dir, deb) = built("control");
    assert_eq!(field(&deb, "Package"), "drydock");
    assert_eq!(field(&deb, "Version"), "1.2.3");
    assert_eq!(field(&deb, "Architecture"), "amd64");
    assert_eq!(field(&deb, "Section"), "graphics");
    assert_eq!(field(&deb, "Priority"), "optional");
    assert!(field(&deb, "Maintainer").starts_with("Subspace Systems <"));
    assert!(field(&deb, "Homepage").starts_with("https://"));
    assert_eq!(field(&deb, "Recommends"), "mesa-vulkan-drivers");
    let desc = field(&deb, "Description");
    let mut lines = desc.lines();
    assert!(
        !lines.next().unwrap().trim().is_empty(),
        "short description"
    );
    assert!(lines.count() >= 1, "a long description follows");
    let size: u64 = field(&deb, "Installed-Size")
        .parse()
        .expect("Installed-Size is a number");
    assert!(size >= 1);
}

#[test]
fn installed_size_covers_the_binary() {
    if skip() {
        return;
    }
    let (_dir, deb) = built("size");
    let size: u64 = field(&deb, "Installed-Size").parse().unwrap();
    let binary = std::fs::metadata(stand_in()).unwrap().len() / 1024;
    assert!(size >= binary, "{size} KiB < binary {binary} KiB");
}

#[test]
fn depends_has_core_libraries_and_the_run_time_ones() {
    if skip() {
        return;
    }
    let (_dir, deb) = built("depends");
    let depends = field(&deb, "Depends");
    assert!(!depends.contains('\n'), "Depends is one line: {depends}");
    assert!(depends.contains("libc6"), "{depends}");
    assert!(depends.contains("libvulkan1 | libgl1"), "{depends}");
    // Without dpkg-shlibdeps (or when it fails) the fixed list is used.
    if !have("dpkg-shlibdeps") {
        for lib in [
            "libx11-6",
            "libxcb1",
            "libxkbcommon0",
            "libwayland-client0",
            "libfontconfig1",
        ] {
            assert!(
                depends.contains(lib),
                "fallback list lacks {lib}: {depends}"
            );
        }
    }
}

#[test]
fn contents_are_the_staged_tree_owned_by_root() {
    if skip() {
        return;
    }
    let (_dir, deb) = built("contents");
    let listing = dpkg_deb(&["-c"], &deb);
    let mut files = BTreeSet::new();
    for line in listing.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(cols[1], "root/root", "owner in: {line}");
        let path = cols[5].trim_start_matches("./").trim_end_matches('/');
        if !line.starts_with('d') && !path.is_empty() {
            files.insert(path.to_string());
        }
        if line.starts_with('d') {
            assert!(cols[0].starts_with("drwxr-xr-x"), "dir mode: {line}");
        }
    }
    let want: BTreeSet<String> = [
        "usr/bin/drydock",
        "usr/share/applications/com.subspacesystems.Drydock.desktop",
        "usr/share/icons/hicolor/48x48/apps/com.subspacesystems.Drydock.png",
        "usr/share/icons/hicolor/128x128/apps/com.subspacesystems.Drydock.png",
        "usr/share/icons/hicolor/256x256/apps/com.subspacesystems.Drydock.png",
        "usr/share/doc/drydock/guide/index.html",
        "usr/share/doc/drydock/guide/img/x.png",
        "usr/share/doc/drydock/README.md",
        "usr/share/doc/drydock/NOTICE",
        "usr/share/doc/drydock/LICENSE",
        "usr/share/doc/drydock/copyright",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(files, want);
    assert!(
        listing
            .lines()
            .any(|l| l.starts_with("-rwxr-xr-x") && l.contains("usr/bin/drydock")),
        "binary is 0755: {listing}"
    );
    // No DEBIAN or stray staging paths.
    assert!(!listing.contains("DEBIAN"));
}

#[test]
fn without_guide_no_guide_is_packed() {
    if skip() {
        return;
    }
    let dir = temp_dir("noguide");
    let out_dir = dir.join("out");
    let out = build(
        &dir,
        &[
            "--version",
            "1.2.3",
            "--binary",
            stand_in(),
            "--out",
            out_dir.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let listing = dpkg_deb(&["-c"], &out_dir.join("drydock_1.2.3_amd64.deb"));
    assert!(!listing.contains("doc/drydock/guide"));
    assert!(listing.contains("usr/bin/drydock"));
}

#[test]
fn maintainer_scripts_are_executable_posix_sh() {
    if skip() {
        return;
    }
    let (dir, deb) = built("scripts");
    let ctl = extract_control(&dir, &deb);
    for name in ["postinst", "postrm"] {
        let path = ctl.join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("#!/bin/sh\n"), "{name} shebang");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert!(text.contains("command -v update-desktop-database"));
        assert!(text.contains("command -v gtk-update-icon-cache"));
        assert!(
            text.trim_end().ends_with("exit 0"),
            "{name} ends with exit 0"
        );
        let ok = Command::new("sh").arg("-n").arg(&path).status().unwrap();
        assert!(ok.success(), "{name} parses");
    }
}

/// Run a maintainer script with `PATH` = a directory of fake tools (or empty) and return what
/// the tools logged.
fn run_script(dir: &Path, script: &Path, arg: &str, fakes: bool) -> String {
    let bin = dir.join(format!("fakebin-{arg}-{fakes}"));
    std::fs::create_dir_all(&bin).unwrap();
    let log = dir.join(format!("log-{arg}-{fakes}"));
    let _ = std::fs::remove_file(&log);
    if fakes {
        for tool in ["update-desktop-database", "gtk-update-icon-cache"] {
            let p = bin.join(tool);
            std::fs::write(
                &p,
                format!(
                    "#!/bin/sh\necho \"{tool} $*\" >> '{}'\nexit 1\n",
                    log.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&p, PermissionsExt::from_mode(0o755)).unwrap();
        }
    }
    let status = Command::new("/bin/sh")
        .arg(script)
        .arg(arg)
        .env("PATH", &bin)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "{} {arg} must exit 0 (fakes: {fakes})",
        script.display()
    );
    std::fs::read_to_string(&log).unwrap_or_default()
}

#[test]
fn maintainer_scripts_refresh_caches_and_never_fail() {
    if skip() {
        return;
    }
    let (dir, deb) = built("run");
    let ctl = extract_control(&dir, &deb);
    let postinst = ctl.join("postinst");
    let postrm = ctl.join("postrm");

    // Tools missing: still exit 0, nothing to log.
    for arg in ["configure", "remove", "purge", "upgrade"] {
        assert_eq!(run_script(&dir, &postinst, arg, false), "");
        assert_eq!(run_script(&dir, &postrm, arg, false), "");
    }
    // Tools present (and failing): run on the right actions, still exit 0.
    let log = run_script(&dir, &postinst, "configure", true);
    assert!(log.contains("update-desktop-database"), "{log}");
    assert!(log.contains("gtk-update-icon-cache"), "{log}");
    assert!(log.contains("/usr/share/applications"), "{log}");
    assert!(log.contains("/usr/share/icons/hicolor"), "{log}");
    for arg in ["remove", "purge"] {
        let log = run_script(&dir, &postrm, arg, true);
        assert!(log.contains("update-desktop-database"), "{arg}: {log}");
        assert!(log.contains("gtk-update-icon-cache"), "{arg}: {log}");
    }
    for arg in ["upgrade", "abort-upgrade", "failed-upgrade"] {
        assert_eq!(
            run_script(&dir, &postrm, arg, true),
            "",
            "postrm {arg} does nothing"
        );
    }
    for arg in ["abort-upgrade", "abort-remove"] {
        assert_eq!(
            run_script(&dir, &postinst, arg, true),
            "",
            "postinst {arg} does nothing"
        );
    }
}

#[test]
fn relative_paths_and_any_cwd_work() {
    if skip() {
        return;
    }
    let dir = temp_dir("relative");
    std::fs::copy(stand_in(), dir.join("prog")).unwrap();
    std::fs::set_permissions(dir.join("prog"), PermissionsExt::from_mode(0o755)).unwrap();
    let out = build(
        &dir,
        &["--version", "0.9.1", "--binary", "prog", "--out", "pkg/sub"],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.join("pkg/sub/drydock_0.9.1_amd64.deb").is_file());
}

#[test]
fn a_second_build_replaces_the_first() {
    if skip() {
        return;
    }
    let (dir, deb) = built("again");
    let out_dir = dir.join("out");
    let out = build(
        &dir,
        &[
            "--version",
            "1.2.3",
            "--binary",
            stand_in(),
            "--out",
            out_dir.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(deb.is_file());
}

#[test]
fn usage_errors_exit_2_and_write_nothing() {
    if skip() {
        return;
    }
    let dir = temp_dir("usage");
    let out_dir = dir.join("out");
    let o = out_dir.to_str().unwrap();
    let cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["--binary", stand_in(), "--out", o],
        vec!["--version", "1.2.3", "--out", o],
        vec!["--version", "1.2.3", "--binary", stand_in()],
        vec!["--version", "1.2.3", "--binary", stand_in(), "--out"],
        vec![
            "--version",
            "1.2",
            "--binary",
            stand_in(),
            "--out",
            o,
            "--bogus",
        ],
        vec!["--version", "v1.2.3", "--binary", stand_in(), "--out", o],
        vec!["--version", "1.2.3-rc1", "--binary", stand_in(), "--out", o],
    ];
    for args in cases {
        let out = build(&dir, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(stderr(&out).contains("sage"), "{args:?}: usage on stderr");
        assert!(!out_dir.exists(), "{args:?} wrote into --out");
    }
}

#[test]
fn missing_inputs_exit_1_naming_the_path() {
    if skip() {
        return;
    }
    let dir = temp_dir("missing");
    let out_dir = dir.join("out");
    let o = out_dir.to_str().unwrap();
    let no_bin = dir.join("no-such-binary");
    let out = build(
        &dir,
        &[
            "--version",
            "1.2.3",
            "--binary",
            no_bin.to_str().unwrap(),
            "--out",
            o,
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("no-such-binary"), "{}", stderr(&out));

    let no_guide = dir.join("no-such-guide");
    let out = build(
        &dir,
        &[
            "--version",
            "1.2.3",
            "--binary",
            stand_in(),
            "--guide",
            no_guide.to_str().unwrap(),
            "--out",
            o,
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("no-such-guide"), "{}", stderr(&out));
    assert!(
        !out_dir.exists() || std::fs::read_dir(&out_dir).unwrap().next().is_none(),
        "nothing is written to --out on an error"
    );
}
