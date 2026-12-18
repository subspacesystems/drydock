// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The release script `packaging/release.sh` and `packaging/INSTALL.md`
//! (`docs/specs/m8-release.md`), and the signing command `packaging/sign-azure.sh`. The scripts
//! run against stub `cargo`, `makensis`, signer, `az` and `java` programs that log their
//! arguments, so these tests need only bash and coreutils (`sha256sum`, or `shasum` on a Mac), not a Windows toolchain.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn packaging() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging")
}

fn script() -> PathBuf {
    packaging().join("release.sh")
}

/// The workspace version in `app/Cargo.toml` (first `version = "..."` after `[workspace.package]`).
fn workspace_version() -> String {
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"))
            .expect("app/Cargo.toml");
    let rest = text
        .split("[workspace.package]")
        .nth(1)
        .expect("workspace.package");
    let line = rest
        .lines()
        .find(|l| l.trim_start().starts_with("version"))
        .expect("version");
    line.split('"').nth(1).expect("quoted version").to_string()
}

const CARGO_STUB: &str = r#"#!/usr/bin/env bash
echo "cargo $*" >> "$LOG"
case " $* " in
  *" -p drydock-guide "*)
    [ "${STUB_GUIDE_FAIL:-}" = 1 ] && exit 1
    src=${@: -2:1}
    dst=${@: -1}
    [ -d "$src" ] && echo "guide_src_exists" >> "$LOG"
    mkdir -p "$dst"
    printf 'stub-guide' > "$dst/index.html"
    exit 0;;
  *" -p drydock-release "*)
    [ "${STUB_SIGN_FAIL:-}" = 1 ] && exit 1
    dst=${@: -1}
    mkdir -p "$dst"
    printf 'stub-manifest' > "$dst/manifest"
    printf 'stub-signature' > "$dst/manifest.sig"
    exit 0;;
esac
[ "${STUB_CARGO_NO_EXE:-}" = 1 ] && exit 0
d="$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release"
mkdir -p "$d"
printf 'stub-exe' > "$d/drydock.exe"
"#;

const MAKENSIS_STUB: &str = r#"#!/usr/bin/env bash
echo "makensis $*" >> "$LOG"
[ "${STUB_MAKENSIS_FAIL:-}" = 1 ] && exit 1
for a in "$@"; do
  case $a in
    -DOUTFILE=*) out=${a#-DOUTFILE=};;
    -DSTAGE=*) stage=${a#-DSTAGE=};;
    -DVERSION=*) v=${a#-DVERSION=};;
  esac
done
[ -f "$stage/drydock.exe" ] && echo "stage_has_exe" >> "$LOG"
[ -f "$stage/drydock.exe" ] && echo "stage_exe=$(cat "$stage/drydock.exe")" >> "$LOG"
[ -d "$stage/guide" ] && echo "stage_has_guide" >> "$LOG"
[ -f "$stage/guide/index.html" ] && echo "stage_guide=$(cat "$stage/guide/index.html")" >> "$LOG"
# Like !uninstfinalize in drydock.nsi: the signing command runs on the uninstaller first.
for a in "$@"; do
  case $a in
    -DSIGN_COMMAND=*)
      uninst=$(dirname "$out")/uninst-stub.exe
      printf 'stub-uninstaller' > "$uninst"
      "${a#-DSIGN_COMMAND=}" "$uninst" || exit 1
      echo "uninstaller=$(cat "$uninst")" >> "$LOG"
      rm -f "$uninst";;
  esac
done
printf 'stub-installer %s' "$v" > "$out"
"#;

/// A signing command: signs each named file in place (here, appends "-signed").
const SIGN_STUB: &str = r#"#!/usr/bin/env bash
echo "signer $*" >> "$LOG"
for f in "$@"; do printf -- '-signed' >> "$f"; done
"#;

/// A scratch folder with the three stub programs, a log file and an output folder.
struct Rig {
    root: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Rig {
        let root =
            std::env::temp_dir().join(format!("drydock-release-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        for (file, body) in [
            ("cargo", CARGO_STUB),
            ("makensis", MAKENSIS_STUB),
            ("signer", SIGN_STUB),
        ] {
            let p = root.join("bin").join(file);
            std::fs::write(&p, body).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        Rig { root }
    }

    fn out(&self) -> PathBuf {
        self.root.join("out")
    }

    fn log(&self) -> PathBuf {
        self.root.join("log.txt")
    }

    fn log_lines(&self) -> Vec<String> {
        std::fs::read_to_string(self.log())
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn pos(&self, prefix: &str) -> Option<usize> {
        self.log_lines().iter().position(|l| l.starts_with(prefix))
    }

    /// Runs the script with the stubs; `env` adds or overrides variables.
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let bin = |n: &str| self.root.join("bin").join(n).to_string_lossy().into_owned();
        let mut cmd = Command::new("bash");
        cmd.arg(script())
            .args(args)
            .env("LOG", self.log())
            .env("CARGO", bin("cargo"))
            .env("MAKENSIS", bin("makensis"))
            .env("CARGO_TARGET_DIR", self.root.join("target"))
            .env_remove("DRYDOCK_SIGN_COMMAND");
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.output().expect("bash runs")
    }

    fn signer(&self) -> String {
        self.root.join("bin/signer").to_string_lossy().into_owned()
    }

    fn release(&self, version: &str) -> Output {
        let out = self.out();
        self.run(&["--version", version, "--out", out.to_str().unwrap()], &[])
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

fn ok(o: &Output) {
    assert!(o.status.success(), "script failed: {}", text(o));
}

/// `sha256sum -c SHA256SUMS` in `out`; macOS has `shasum -a 256` instead.
fn check_sums(out: &Path) -> Output {
    let (tool, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("shasum", &["-a", "256", "-c", "SHA256SUMS"])
    } else {
        ("sha256sum", &["-c", "SHA256SUMS"])
    };
    Command::new(tool)
        .args(args)
        .current_dir(out)
        .output()
        .unwrap()
}

fn checksum_names(out: &Path) -> Vec<String> {
    let sums = std::fs::read_to_string(out.join("SHA256SUMS")).expect("SHA256SUMS");
    let mut names: Vec<String> = sums
        .lines()
        .map(|l| {
            let (hash, name) = l
                .split_once("  ")
                .unwrap_or_else(|| panic!("bad line {l:?}"));
            assert_eq!(hash.len(), 64, "hash in {l:?}");
            assert!(
                hash.chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
                "hash in {l:?}"
            );
            name.to_string()
        })
        .collect();
    names.sort();
    names
}

// ---- the script file ----

#[test]
fn script_has_header_and_runs_strict() {
    let s = std::fs::read_to_string(script()).expect("app/packaging/release.sh exists");
    let lines: Vec<&str> = s.lines().take(4).collect();
    assert!(
        lines[0].starts_with("#!") && lines[0].contains("bash"),
        "shebang: {:?}",
        lines[0]
    );
    assert_eq!(lines[1], "# SPDX-License-Identifier: GPL-3.0-or-later");
    assert_eq!(lines[2], "# Copyright (C) 2026 Subspace Systems");
    assert!(s.contains("set -euo pipefail"), "strict mode");
    assert!(
        !s.to_lowercase().contains("modeler"),
        "no codename in the script"
    );
}

#[cfg(unix)]
#[test]
fn script_is_executable() {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(script())
        .expect("release.sh")
        .permissions()
        .mode();
    assert!(
        mode & 0o111 != 0,
        "release.sh must be executable (mode {mode:o})"
    );
}

// ---- build ----

#[test]
fn builds_the_windows_target_with_cargo() {
    let rig = Rig::new("cargo");
    ok(&rig.release("1.2.3"));
    let line = rig
        .log_lines()
        .into_iter()
        .find(|l| l.starts_with("cargo ") && l.contains("x86_64-pc-windows-gnu"))
        .expect("cargo was run");
    for want in [
        "build",
        "--release",
        "--locked",
        "--target x86_64-pc-windows-gnu",
        "-p drydock",
    ] {
        assert!(line.contains(want), "cargo line {line:?} lacks {want:?}");
    }
}

#[test]
fn missing_exe_after_build_fails() {
    let rig = Rig::new("noexe");
    let out = rig.out();
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("STUB_CARGO_NO_EXE", "1")],
    );
    assert!(!o.status.success());
    assert!(
        text(&o).contains("drydock.exe"),
        "message names the file: {}",
        text(&o)
    );
    assert!(
        rig.pos("makensis").is_none(),
        "no installer is built without the program"
    );
    assert!(!out.join("SHA256SUMS").exists());
}

// ---- installer ----

#[test]
fn makensis_gets_version_stage_and_outfile() {
    let rig = Rig::new("nsis");
    ok(&rig.release("1.2.3"));
    let line = rig
        .log_lines()
        .into_iter()
        .find(|l| l.starts_with("makensis "))
        .expect("makensis ran");
    let args: Vec<&str> = line.split(' ').skip(1).collect();
    assert!(args.contains(&"-DVERSION=1.2.3"), "{line}");
    let outfile = format!(
        "-DOUTFILE={}",
        rig.out().join("drydock-1.2.3-setup.exe").display()
    );
    assert!(args.contains(&outfile.as_str()), "{line} lacks {outfile}");
    let stage = args
        .iter()
        .find_map(|a| a.strip_prefix("-DSTAGE="))
        .expect("-DSTAGE");
    assert!(Path::new(stage).is_absolute(), "STAGE is absolute: {stage}");
    let last = args.last().unwrap();
    assert!(
        last.ends_with("packaging/windows/drydock.nsi"),
        "script path last: {last}"
    );
    assert!(Path::new(last).exists(), "installer script exists: {last}");
    assert!(
        rig.pos("stage_has_exe").is_some(),
        "stage held drydock.exe when makensis ran"
    );
}

#[test]
fn makensis_failure_stops_the_release() {
    let rig = Rig::new("nsisfail");
    let out = rig.out();
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("STUB_MAKENSIS_FAIL", "1")],
    );
    assert!(!o.status.success());
    assert!(!out.join("SHA256SUMS").exists());
}

#[test]
fn guide_folder_goes_into_the_stage() {
    let rig = Rig::new("guide");
    let guide = rig.root.join("guide-in");
    std::fs::create_dir_all(&guide).unwrap();
    std::fs::write(guide.join("index.html"), "<p>hi</p>").unwrap();
    let out = rig.out();
    let o = rig.run(
        &[
            "--version",
            "1.2.3",
            "--out",
            out.to_str().unwrap(),
            "--guide",
            guide.to_str().unwrap(),
        ],
        &[],
    );
    ok(&o);
    assert!(rig.pos("stage_has_guide").is_some());
}

#[test]
fn guide_folder_given_means_no_guide_build() {
    let rig = Rig::new("guide-given");
    let guide = rig.root.join("guide-in");
    std::fs::create_dir_all(&guide).unwrap();
    std::fs::write(guide.join("index.html"), "<p>mine</p>").unwrap();
    let out = rig.out();
    ok(&rig.run(
        &[
            "--version",
            "1.2.3",
            "--out",
            out.to_str().unwrap(),
            "--guide",
            guide.to_str().unwrap(),
        ],
        &[],
    ));
    assert!(
        !rig.log_lines().iter().any(|l| l.contains("drydock-guide")),
        "no guide build: {:?}",
        rig.log_lines()
    );
    assert!(rig.pos("stage_guide=<p>mine</p>").is_some());
}

#[test]
fn without_guide_folder_the_guide_is_built_into_the_stage() {
    let rig = Rig::new("guide-built");
    let out = rig.out();
    ok(&rig.release("1.2.3"));
    let lines = rig.log_lines();
    let line = lines
        .iter()
        .find(|l| l.starts_with("cargo ") && l.contains("-p drydock-guide"))
        .unwrap_or_else(|| panic!("guide build ran: {lines:?}"));
    for want in ["run", "--release", "--locked"] {
        assert!(line.contains(want), "{line:?} lacks {want:?}");
    }
    assert!(
        !line.contains("--target"),
        "the generator runs on the host: {line:?}"
    );
    let args: Vec<&str> = line.split(' ').collect();
    let n = args.len();
    assert!(
        args[n - 2].ends_with("docs/guide"),
        "input is the repo's docs/guide: {line:?}"
    );
    let stage_guide = out.join("stage").join("guide");
    assert_eq!(args[n - 1], stage_guide.to_str().unwrap(), "{line:?}");
    assert!(rig.pos("guide_src_exists").is_some(), "docs/guide exists");
    assert!(
        rig.pos("stage_guide=stub-guide").is_some(),
        "makensis saw the built guide in the stage: {lines:?}"
    );
}

#[test]
fn guide_build_failure_fails_the_release() {
    let rig = Rig::new("guide-fail");
    let out = rig.out();
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("STUB_GUIDE_FAIL", "1")],
    );
    assert!(!o.status.success());
    assert!(
        rig.pos("makensis").is_none(),
        "no installer without a guide"
    );
    assert!(!out.join("SHA256SUMS").exists());
}

#[test]
fn missing_guide_folder_is_an_error() {
    let rig = Rig::new("noguide");
    let out = rig.out();
    let nope = rig.root.join("nope");
    let o = rig.run(
        &[
            "--version",
            "1.2.3",
            "--out",
            out.to_str().unwrap(),
            "--guide",
            nope.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!o.status.success());
    assert!(rig.pos("cargo").is_none(), "checked before building");
}

// ---- artifacts ----

#[test]
fn writes_installer_install_notes_and_checksums() {
    let rig = Rig::new("artifacts");
    ok(&rig.release("1.2.3"));
    let out = rig.out();
    assert_eq!(
        std::fs::read_to_string(out.join("drydock-1.2.3-setup.exe")).unwrap(),
        "stub-installer 1.2.3"
    );
    let notes = std::fs::read(out.join("INSTALL.txt")).expect("INSTALL.txt in the output");
    assert_eq!(
        notes,
        std::fs::read(packaging().join("INSTALL.md")).unwrap(),
        "copy of INSTALL.md"
    );
    assert_eq!(
        checksum_names(&out),
        ["INSTALL.txt", "drydock-1.2.3-setup.exe"]
    );
    let check = check_sums(&out);
    assert!(check.status.success(), "sha256sum -c: {}", text(&check));
}

#[test]
fn version_defaults_to_the_workspace_version() {
    let rig = Rig::new("defver");
    let out = rig.out();
    ok(&rig.run(&["--out", out.to_str().unwrap()], &[]));
    let v = workspace_version();
    assert!(
        out.join(format!("drydock-{v}-setup.exe")).exists(),
        "installer for {v}"
    );
    assert!(
        rig.pos("makensis")
            .is_some_and(|i| rig.log_lines()[i].contains(&format!("-DVERSION={v}")))
    );
}

#[test]
fn bad_version_is_rejected_before_anything_runs() {
    for bad in ["abc", "1.2", "1.2.3.4", "", "1.2.3 beta", "../1.2.3"] {
        let rig = Rig::new("badver");
        let out = rig.out();
        let o = rig.run(&["--version", bad, "--out", out.to_str().unwrap()], &[]);
        assert!(!o.status.success(), "{bad:?} accepted");
        assert!(
            text(&o).to_lowercase().contains("version"),
            "{bad:?}: {}",
            text(&o)
        );
        assert!(!rig.log().exists(), "{bad:?}: nothing may run");
    }
}

#[test]
fn prerelease_versions_are_accepted() {
    let rig = Rig::new("pre");
    ok(&rig.release("1.2.3-beta.1"));
    assert!(rig.out().join("drydock-1.2.3-beta.1-setup.exe").exists());
}

#[test]
fn a_second_run_into_the_same_folder_works_and_lists_each_file_once() {
    let rig = Rig::new("twice");
    ok(&rig.release("1.2.3"));
    ok(&rig.release("1.2.3"));
    assert_eq!(
        checksum_names(&rig.out()),
        ["INSTALL.txt", "drydock-1.2.3-setup.exe"]
    );
}

// ---- signing ----

#[test]
fn unsigned_by_default_and_says_so() {
    let rig = Rig::new("unsigned");
    let o = rig.release("1.2.3");
    ok(&o);
    assert!(
        rig.pos("signer").is_none(),
        "no signer call without a signing command"
    );
    assert!(
        !rig.log_lines().iter().any(|l| l.contains("-DSIGN_COMMAND")),
        "makensis isn't asked to sign"
    );
    assert!(
        text(&o).to_lowercase().contains("signing skipped"),
        "{}",
        text(&o)
    );
}

#[test]
fn signs_the_program_uninstaller_and_installer_when_a_signing_command_is_configured() {
    let rig = Rig::new("signed");
    let out = rig.out();
    let signer = rig.signer();
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("DRYDOCK_SIGN_COMMAND", signer.as_str())],
    );
    ok(&o);
    let lines = rig.log_lines();
    let signs: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("signer "))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(signs.len(), 3, "three signer calls: {lines:?}");
    let nsis = rig.pos("makensis").unwrap();
    assert!(
        signs[0] < nsis && nsis < signs[1] && signs[1] < signs[2],
        "program, then the uninstaller inside makensis, then the installer: {lines:?}"
    );
    assert!(
        lines[signs[0]].ends_with("/stage/drydock.exe"),
        "{}",
        lines[signs[0]]
    );
    assert!(
        lines[signs[1]].ends_with("uninst-stub.exe"),
        "{}",
        lines[signs[1]]
    );
    assert!(
        lines[signs[2]].ends_with("drydock-1.2.3-setup.exe"),
        "{}",
        lines[signs[2]]
    );
    assert!(
        lines[nsis].contains(&format!("-DSIGN_COMMAND={signer}")),
        "makensis gets the signing command: {}",
        lines[nsis]
    );
    assert!(
        lines[nsis].ends_with("drydock.nsi"),
        "the .nsi path stays last: {}",
        lines[nsis]
    );
    assert!(
        lines.contains(&"stage_exe=stub-exe-signed".to_string()),
        "installer packs the signed program"
    );
    assert!(
        lines.contains(&"uninstaller=stub-uninstaller-signed".to_string()),
        "the uninstaller is signed before it's packed"
    );
    assert_eq!(
        std::fs::read_to_string(out.join("drydock-1.2.3-setup.exe")).unwrap(),
        "stub-installer 1.2.3-signed"
    );
    let check = check_sums(&out);
    assert!(
        check.status.success(),
        "checksums are of the signed installer: {}",
        text(&check)
    );
    assert!(!text(&o).to_lowercase().contains("signing skipped"));
}

#[test]
fn a_failed_signature_fails_the_release() {
    let rig = Rig::new("signfail");
    let failing = rig.root.join("bin/failing-signer");
    std::fs::write(
        &failing,
        "#!/usr/bin/env bash\necho \"signer $*\" >> \"$LOG\"\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&failing, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = rig.out();
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("DRYDOCK_SIGN_COMMAND", failing.to_str().unwrap())],
    );
    assert!(!o.status.success());
    assert!(
        rig.pos("makensis").is_none(),
        "no installer from an unsigned program"
    );
    assert!(!out.join("SHA256SUMS").exists());
}

#[test]
fn configured_but_missing_signing_command_fails_before_building() {
    let rig = Rig::new("nosigner");
    let out = rig.out();
    let nope = rig.root.join("nope.sh");
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("DRYDOCK_SIGN_COMMAND", nope.to_str().unwrap())],
    );
    assert!(!o.status.success());
    assert!(text(&o).contains("nope.sh"), "{}", text(&o));
    assert!(rig.pos("cargo").is_none());
}

#[test]
fn signing_command_that_is_not_executable_fails_before_building() {
    let rig = Rig::new("noexec");
    let out = rig.out();
    let plain = rig.root.join("plain.sh");
    std::fs::write(&plain, "#!/usr/bin/env bash\n").unwrap();
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("DRYDOCK_SIGN_COMMAND", plain.to_str().unwrap())],
    );
    assert!(!o.status.success());
    assert!(text(&o).contains("plain.sh"), "{}", text(&o));
    assert!(rig.pos("cargo").is_none());
}

#[test]
fn empty_signing_variable_counts_as_not_configured() {
    let rig = Rig::new("emptysigner");
    let out = rig.out();
    let o = rig.run(
        &["--version", "1.2.3", "--out", out.to_str().unwrap()],
        &[("DRYDOCK_SIGN_COMMAND", "")],
    );
    ok(&o);
    assert!(rig.pos("signer").is_none());
}

#[test]
fn the_installer_script_signs_the_uninstaller_only_when_given_a_signing_command() {
    let nsi = std::fs::read_to_string(packaging().join("windows/drydock.nsi")).unwrap();
    let block = nsi
        .split("!ifdef SIGN_COMMAND")
        .nth(1)
        .and_then(|rest| rest.split("!endif").next())
        .expect("an !ifdef SIGN_COMMAND block");
    assert!(
        block.contains(r#"!uninstfinalize '"${SIGN_COMMAND}" "%1"' = 0"#),
        "{block}"
    );
}

// ---- dry run ----

#[test]
fn dry_run_prints_the_plan_and_runs_nothing() {
    let rig = Rig::new("dry");
    let out = rig.out();
    let o = rig.run(
        &[
            "--dry-run",
            "--version",
            "1.2.3",
            "--out",
            out.to_str().unwrap(),
        ],
        &[],
    );
    ok(&o);
    let stdout = String::from_utf8_lossy(&o.stdout).into_owned();
    let plan: Vec<&str> = stdout.lines().filter(|l| l.starts_with("+ ")).collect();
    assert!(plan.len() >= 2, "plan lines: {stdout}");
    let cargo = plan
        .iter()
        .position(|l| l.contains("x86_64-pc-windows-gnu"))
        .expect("cargo step");
    let nsis = plan
        .iter()
        .position(|l| l.contains("drydock-1.2.3-setup.exe") && l.contains("-DVERSION=1.2.3"))
        .expect("makensis step");
    assert!(cargo < nsis, "build before installer: {stdout}");
    let guide = plan
        .iter()
        .position(|l| l.contains("-p drydock-guide") && l.contains("docs/guide"))
        .expect("guide step");
    assert!(guide < nsis, "guide before installer: {stdout}");
    assert!(!rig.log().exists(), "no program was run");
    assert!(!out.join("SHA256SUMS").exists() && !out.join("drydock-1.2.3-setup.exe").exists());
}

#[test]
fn dry_run_with_guide_folder_prints_no_guide_build() {
    let rig = Rig::new("dry-guide");
    let out = rig.out();
    let guide = rig.root.join("guide-in");
    std::fs::create_dir_all(&guide).unwrap();
    let o = rig.run(
        &[
            "--dry-run",
            "--version",
            "1.2.3",
            "--out",
            out.to_str().unwrap(),
            "--guide",
            guide.to_str().unwrap(),
        ],
        &[],
    );
    ok(&o);
    assert!(!String::from_utf8_lossy(&o.stdout).contains("drydock-guide"));
}

#[test]
fn dry_run_with_signing_command_lists_the_signing_steps() {
    let rig = Rig::new("drysign");
    let out = rig.out();
    let signer = rig.signer();
    let o = rig.run(
        &[
            "--dry-run",
            "--version",
            "1.2.3",
            "--out",
            out.to_str().unwrap(),
        ],
        &[("DRYDOCK_SIGN_COMMAND", signer.as_str())],
    );
    ok(&o);
    let stdout = String::from_utf8_lossy(&o.stdout).into_owned();
    let plan: Vec<&str> = stdout.lines().filter(|l| l.starts_with("+ ")).collect();
    let signs: Vec<usize> = plan
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with(&format!("+ {signer} ")))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(signs.len(), 2, "{stdout}");
    let nsis = plan
        .iter()
        .position(|l| l.contains("-DSIGN_COMMAND="))
        .expect("makensis step with the signing command");
    assert!(signs[0] < nsis && nsis < signs[1], "{stdout}");
    assert!(!rig.log().exists());
}

// ---- sign-azure.sh ----

const AZ_STUB: &str = r#"#!/usr/bin/env bash
echo "az $*" >> "$LOG"
[ "${STUB_AZ_FAIL:-}" = 1 ] && exit 1
echo "stub-token-123"
"#;

const JAVA_STUB: &str = r#"#!/usr/bin/env bash
echo "java $*" >> "$LOG"
echo "java_env_token=${SIGN_AZURE_TOKEN:-}" >> "$LOG"
"#;

fn sign_azure(rig: &Rig, files: &[&str], env: &[(&str, &str)]) -> Output {
    for (file, body) in [("az", AZ_STUB), ("java", JAVA_STUB)] {
        let p = rig.root.join("bin").join(file);
        std::fs::write(&p, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let path = format!(
        "{}:{}",
        rig.root.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut cmd = Command::new("bash");
    cmd.arg(packaging().join("sign-azure.sh"))
        .args(files)
        .env("PATH", path)
        .env("LOG", rig.log())
        .env("AZURE_SIGNING_ENDPOINT", "wus2.codesigning.azure.net")
        .env("AZURE_SIGNING_ACCOUNT", "acct")
        .env("AZURE_SIGNING_PROFILE", "prof")
        .env("JSIGN_JAR", "/opt/jsign.jar")
        .env_remove("SIGN_AZURE_TOKEN");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().expect("bash runs")
}

#[test]
fn sign_azure_signs_with_artifact_signing_and_keeps_the_token_off_the_command_line() {
    let rig = Rig::new("azure");
    let o = sign_azure(&rig, &["a.exe", "b c.exe"], &[]);
    ok(&o);
    let lines = rig.log_lines();
    let az = &lines[rig.pos("az ").expect("az called")];
    assert!(
        az.contains("account get-access-token")
            && az.contains("--resource https://codesigning.azure.net"),
        "{az}"
    );
    let java = &lines[rig.pos("java ").expect("java called")];
    for want in [
        "-jar /opt/jsign.jar",
        "--storetype TRUSTEDSIGNING",
        "--keystore wus2.codesigning.azure.net",
        "--storepass env:SIGN_AZURE_TOKEN",
        "--alias acct/prof",
        "--tsaurl http://timestamp.acs.microsoft.com",
        "--tsmode RFC3161",
        "a.exe b c.exe",
    ] {
        assert!(java.contains(want), "{java:?} lacks {want:?}");
    }
    assert!(
        !java.contains("stub-token-123"),
        "token on the command line: {java}"
    );
    assert!(
        lines.contains(&"java_env_token=stub-token-123".to_string()),
        "jsign gets the token from the environment: {lines:?}"
    );
    assert!(
        !text(&o).contains("stub-token-123"),
        "token printed: {}",
        text(&o)
    );
}

#[test]
fn sign_azure_needs_its_settings_and_a_file() {
    for missing in [
        "AZURE_SIGNING_ENDPOINT",
        "AZURE_SIGNING_ACCOUNT",
        "AZURE_SIGNING_PROFILE",
        "JSIGN_JAR",
    ] {
        let rig = Rig::new(&format!("azure-{missing}"));
        let o = sign_azure(&rig, &["a.exe"], &[(missing, "")]);
        assert!(!o.status.success(), "{missing}");
        assert!(text(&o).contains(missing), "{}", text(&o));
        assert!(rig.pos("java").is_none(), "{missing}");
    }
    let rig = Rig::new("azure-nofile");
    let o = sign_azure(&rig, &[], &[]);
    assert!(!o.status.success());
    assert!(rig.pos("az").is_none() && rig.pos("java").is_none());
}

#[test]
fn sign_azure_stops_when_it_cannot_get_a_token() {
    let rig = Rig::new("azure-notoken");
    let o = sign_azure(&rig, &["a.exe"], &[("STUB_AZ_FAIL", "1")]);
    assert!(!o.status.success());
    assert!(rig.pos("java").is_none());
}

// ---- install notes ----

fn install_notes() -> String {
    std::fs::read_to_string(packaging().join("INSTALL.md"))
        .expect("app/packaging/INSTALL.md exists")
}

#[test]
fn install_notes_cover_smartscreen_and_smart_app_control() {
    let t = install_notes();
    for want in [
        "Subspace Drydock",
        "SmartScreen",
        "More info",
        "Run anyway",
        "Smart App Control",
        "SHA256SUMS",
        "Uninstall",
    ] {
        assert!(t.contains(want), "INSTALL.md lacks {want:?}");
    }
    assert!(
        t.contains("signed by Subspace Systems LLC"),
        "names who signed the build"
    );
    assert!(
        t.to_lowercase().contains("upgrade") || t.to_lowercase().contains("older version"),
        "mentions upgrading"
    );
}

#[test]
fn install_notes_use_only_the_product_name() {
    let t = install_notes().to_lowercase();
    assert!(!t.contains("modeler"), "codename in INSTALL.md");
    assert!(
        !t.contains("sketchup") && !t.contains("trimble"),
        "other products named"
    );
}

// ---- signed update manifest (m13-release-manifest) ----

const BASE: &str = "https://example.test/dl";
const NOTES: &str = "https://example.test/notes/1.2.3";

fn sign_opts() -> Vec<&'static str> {
    vec![
        "--sign-key-env",
        "MY_RELEASE_KEY",
        "--url-base",
        BASE,
        "--notes-url",
        NOTES,
    ]
}

fn release_with(rig: &Rig, extra: &[&str], env: &[(&str, &str)]) -> Output {
    let out = rig.out();
    let mut args = vec!["--version", "1.2.3", "--out", out.to_str().unwrap()];
    args.extend_from_slice(extra);
    rig.run(&args, env)
}

#[test]
fn dry_run_prints_the_sign_step_after_the_installer_is_built() {
    let rig = Rig::new("dry-sign");
    let o = release_with(
        &rig,
        &[&["--dry-run"], sign_opts().as_slice()].concat(),
        &[],
    );
    ok(&o);
    let t = text(&o);
    let lines: Vec<&str> = t.lines().collect();
    let makensis = lines
        .iter()
        .position(|l| l.contains("makensis"))
        .expect("makensis step");
    let sign = lines
        .iter()
        .position(|l| l.contains("-p drydock-release"))
        .unwrap_or_else(|| panic!("no sign step in: {t}"));
    assert!(sign > makensis, "sign comes after the installer is built");
    let line = lines[sign];
    for want in [
        "sign",
        "--key-env MY_RELEASE_KEY",
        "--version 1.2.3",
        "--notes-url https://example.test/notes/1.2.3",
        "--installer-url https://example.test/dl/drydock-1.2.3-setup.exe",
        "drydock-1.2.3-setup.exe",
    ] {
        assert!(line.contains(want), "sign step lacks {want:?}: {line}");
    }
    assert!(
        !rig.out().join("manifest").exists(),
        "dry run writes nothing"
    );
}

#[test]
fn dry_run_without_sign_options_has_no_sign_step() {
    let rig = Rig::new("dry-nosign");
    let o = release_with(&rig, &["--dry-run"], &[]);
    ok(&o);
    assert!(!text(&o).contains("-p drydock-release"));
}

#[test]
fn a_trailing_slash_on_the_url_base_makes_no_double_slash() {
    let rig = Rig::new("slash");
    let o = release_with(
        &rig,
        &[
            "--dry-run",
            "--sign-key-env",
            "K",
            "--url-base",
            "https://example.test/dl/",
            "--notes-url",
            NOTES,
        ],
        &[],
    );
    ok(&o);
    let t = text(&o);
    assert!(
        t.contains("--installer-url https://example.test/dl/drydock-1.2.3-setup.exe"),
        "{t}"
    );
}

#[test]
fn signing_runs_after_the_installer_and_writes_manifest_files_next_to_it() {
    let rig = Rig::new("sign-real");
    let o = release_with(
        &rig,
        &sign_opts(),
        &[("MY_RELEASE_KEY", "SECRET-KEY-VALUE")],
    );
    ok(&o);
    let makensis = rig.pos("makensis").expect("makensis ran");
    let sign = rig.pos("cargo run").map(|_| ()).and(
        rig.log_lines()
            .iter()
            .position(|l| l.contains("-p drydock-release")),
    );
    let sign = sign.expect("the sign tool ran");
    assert!(sign > makensis);
    assert!(rig.out().join("drydock-1.2.3-setup.exe").exists());
    assert!(rig.out().join("manifest").exists());
    assert!(rig.out().join("manifest.sig").exists());
    let log = rig.log_lines().join("\n");
    assert!(
        !log.contains("SECRET-KEY-VALUE"),
        "only the variable's name is passed"
    );
    assert!(!text(&o).contains("SECRET-KEY-VALUE"));
}

#[test]
fn without_sign_options_no_manifest_is_written() {
    let rig = Rig::new("nosign");
    ok(&rig.release("1.2.3"));
    assert!(
        !rig.log_lines()
            .iter()
            .any(|l| l.contains("-p drydock-release"))
    );
    assert!(!rig.out().join("manifest").exists());
    assert!(!rig.out().join("manifest.sig").exists());
}

#[test]
fn unset_key_variable_stops_the_release_before_building() {
    let rig = Rig::new("sign-nokey");
    let o = release_with(&rig, &sign_opts(), &[]);
    assert!(!o.status.success());
    assert!(
        text(&o).contains("MY_RELEASE_KEY"),
        "names the variable: {}",
        text(&o)
    );
    assert!(rig.pos("makensis").is_none(), "nothing was built");
    assert!(rig.pos("cargo").is_none());
}

#[test]
fn a_failing_sign_tool_fails_the_release() {
    let rig = Rig::new("sign-fail");
    let o = release_with(
        &rig,
        &sign_opts(),
        &[("MY_RELEASE_KEY", "x"), ("STUB_SIGN_FAIL", "1")],
    );
    assert!(!o.status.success());
}

#[test]
fn sign_options_must_come_together() {
    for extra in [
        vec!["--sign-key-env", "K"],
        vec!["--sign-key-env", "K", "--url-base", BASE],
        vec!["--sign-key-env", "K", "--notes-url", NOTES],
        vec!["--url-base", BASE],
        vec!["--notes-url", NOTES],
    ] {
        let rig = Rig::new("sign-opts");
        let o = release_with(&rig, &extra, &[("K", "x")]);
        assert_eq!(o.status.code(), Some(2), "{extra:?}: {}", text(&o));
        assert!(rig.pos("makensis").is_none());
    }
}

#[test]
fn the_script_has_no_hard_coded_host() {
    let s = std::fs::read_to_string(script()).unwrap();
    assert!(!s.contains("https://"), "the URL base is always passed in");
    assert!(!s.contains("http://"));
}

#[test]
fn install_notes_say_dev_builds_use_a_test_key() {
    let t = install_notes().to_lowercase();
    assert!(
        t.contains("test key"),
        "INSTALL.md explains the test update key"
    );
    assert!(t.contains("update"));
}
