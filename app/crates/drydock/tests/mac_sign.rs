// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-sign: `signed-dmg.sh`, `sign.sh` and `dmg.sh`'s signing hook, with stand-ins for
//! `security`, `codesign`, `lipo` and `hdiutil` at the front of `PATH`; and the `mac` job of the
//! Release workflow. See docs/specs/m18-mac-sign.md.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TEAM: &str = "TEAM123456";
const HASH: &str = "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC";
const PASSWORD: &str = "p12 pass $word";
const CERT: &[u8] = b"stand-in certificate bytes\x00\x01\x02\xff and some more to wrap";
/// `CERT` in base64, wrapped over two lines.
const CERT_B64: &str =
    "c3RhbmQtaW4gY2VydGlmaWNhdGUgYnl0ZXMAAQL/IGFuZCBz\nb21lIG1vcmUgdG8gd3JhcA==\n";
const LOGIN: &str = "/Users/some one/Library/Keychains/login.keychain-db";

/// Common to every stand-in: log the call, and note any secret that reached it.
macro_rules! stub {
    ($body:literal) => {
        concat!(
            r#"#!/usr/bin/env bash
set -eu
tool=${0##*/}
{ printf '@%s\n' "$tool"; printf '%s\n' "$@"; } >> "$LOG"
if [ "$tool" != security ] && { [ -n "${MACOS_CERT_P12:-}" ] || [ -n "${MACOS_CERT_PASSWORD:-}" ]; }; then
  echo "$tool" >> "$LOG.leak"
fi
"#,
            $body
        )
    };
}

const SECURITY: &str = stub!(
    r#"last=${!#}
case $1 in
  create-keychain) : > "$last" ;;
  delete-keychain) rm -f "$last" ;;
  import)
    [ "${STUB_IMPORT_FAIL:-}" = 1 ] && exit 1
    cp "$2" "$LOG.cert" ;;
  list-keychains)
    case " $* " in *" -s "*) ;; *) printf '    "%s"\n' "$STUB_LOGIN" ;; esac ;;
  find-identity)
    echo '  1) AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA "Apple Development: A (TEAM123456)"'
    echo '  2) BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB "Developer ID Application: B (OTHER99999)"'
    if [ "${STUB_NO_IDENTITY:-}" != 1 ]; then
      echo '  3) CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC "Developer ID Application: C (TEAM123456)"'
    fi
    echo '     3 valid identities found' ;;
esac
"#
);

/// Signing marks the file (or the bundle) so the image shows what was signed before packing.
const CODESIGN: &str = stub!(
    r#"path=${!#}
case " $* " in
  *" --sign "*)
    [ "${STUB_SIGN_FAIL:-}" = 1 ] && exit 1
    case $path in
      *.app) mkdir -p "$path/Contents/_CodeSignature"; echo seal > "$path/Contents/_CodeSignature/CodeResources" ;;
      *) echo "signature" >> "$path" ;;
    esac ;;
  *" --verify "*) [ "${STUB_CHECK_FAIL:-}" = 1 ] && exit 1 ;;
  *" --display "*)
    {
      echo "Executable=$path"
      flags='0x10000(runtime)'
      [ "${STUB_NO_RUNTIME:-}" = 1 ] && flags='0x0(none)'
      case $path in *.dmg) flags='0x0(none)' ;; esac
      echo "CodeDirectory v=20500 size=100 flags=$flags hashes=3+7 location=embedded"
      echo "Authority=${STUB_AUTHORITY:-Developer ID Application: C (TEAM123456)}"
      echo "Authority=Developer ID Certification Authority"
      if [ "${STUB_NO_TIMESTAMP:-}" = 1 ]; then
        echo "Signed Time=Dec 28, 2026"
      else
        echo "Timestamp=Dec 28, 2026"
      fi
      echo "TeamIdentifier=${STUB_TEAM:-TEAM123456}"
    } >&2 ;;
esac
exit 0
"#
);

const LIPO: &str = stub!(
    r#"case " $* " in *" -verify_arch "*) exit 0 ;; esac
out=
while [ $# -gt 0 ]; do
  [ "$1" = -output ] && out=$2
  shift
done
echo universal > "$out"
"#
);

const HDIUTIL: &str = stub!(
    r#"src=
while [ $# -gt 1 ]; do
  [ "$1" = -srcfolder ] && src=$2
  shift
done
rm -rf "$CAPTURE"
cp -R -P "$src" "$CAPTURE"
echo image > "$1"
"#
);

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn packaging(name: &str) -> PathBuf {
    app_dir().join("packaging/macos").join(name)
}

fn write(path: &Path, bytes: &[u8], mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

struct Rig {
    dir: PathBuf,
}

impl Rig {
    fn new(test: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("drydock sign-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scratch dir")).unwrap();
        write(&dir.join("arm drydock"), b"arm64\n", 0o755);
        write(&dir.join("intel drydock"), b"x86_64\n", 0o755);
        for (name, body) in [
            ("security", SECURITY),
            ("codesign", CODESIGN),
            ("lipo", LIPO),
            ("hdiutil", HDIUTIL),
        ] {
            write(&dir.join("bin").join(name), body.as_bytes(), 0o755);
        }
        Rig { dir }
    }

    fn command(&self, script: &str, env: &[(&str, &str)]) -> Command {
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut command = Command::new("bash");
        command
            .arg(packaging(script))
            .current_dir(&self.dir)
            .env_remove("DRYDOCK_VERSION")
            .env_remove("DRYDOCK_MAC_SIGN_COMMAND")
            .env_remove("DRYDOCK_SIGN_IDENTITY")
            .env_remove("DRYDOCK_SIGN_KEYCHAIN")
            .env("PATH", path)
            .env("TMPDIR", self.dir.join("scratch dir"))
            .env("LOG", self.dir.join("log"))
            .env("CAPTURE", self.dir.join("capture"))
            .env("STUB_LOGIN", LOGIN)
            .env("APPLE_TEAM_ID", TEAM);
        for (key, value) in env {
            command.env(key, value);
        }
        command
    }

    fn signed_dmg(&self, env: &[(&str, &str)]) -> Output {
        self.command("signed-dmg.sh", &[])
            .env("MACOS_CERT_P12", CERT_B64)
            .env("MACOS_CERT_PASSWORD", PASSWORD)
            .envs(env.iter().copied())
            .args(["out dir", "--arm64", "arm drydock"])
            .args(["--x86_64", "intel drydock", "--version", "1.2.3"])
            .output()
            .unwrap()
    }

    fn sign(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        self.command("sign.sh", &[])
            .env("DRYDOCK_SIGN_IDENTITY", HASH)
            .env("DRYDOCK_SIGN_KEYCHAIN", "key chain")
            .envs(env.iter().copied())
            .args(args)
            .output()
            .unwrap()
    }

    /// The logged arguments of each call of `tool`.
    fn calls(&self, tool: &str) -> Vec<Vec<String>> {
        let mut calls: Vec<(String, Vec<String>)> = Vec::new();
        let log = std::fs::read_to_string(self.dir.join("log")).unwrap_or_default();
        for line in log.lines() {
            match line.strip_prefix('@') {
                Some(name) => calls.push((name.to_string(), Vec::new())),
                None => calls.last_mut().unwrap().1.push(line.to_string()),
            }
        }
        calls
            .into_iter()
            .filter(|(name, _)| name == tool)
            .map(|(_, args)| args)
            .collect()
    }

    fn security(&self, command: &str) -> Vec<Vec<String>> {
        let mut calls = self.calls("security");
        calls.retain(|c| c[0] == command);
        calls
    }

    /// The keychain is gone, the search list is back and nothing is left in `TMPDIR`.
    fn assert_cleaned_up(&self) {
        let created = self.security("create-keychain");
        assert_eq!(created.len(), 1);
        let keychain = created[0].last().unwrap();
        let deleted = self.security("delete-keychain");
        assert_eq!(deleted.len(), 1, "the keychain is deleted");
        assert_eq!(deleted[0].last().unwrap(), keychain);
        let lists = self.security("list-keychains");
        let last = lists.last().unwrap();
        let after_s = &last[last.iter().position(|a| a == "-s").unwrap() + 1..];
        assert_eq!(after_s, [LOGIN], "the search list is restored");
        let left: Vec<_> = std::fs::read_dir(self.dir.join("scratch dir"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert!(left.is_empty(), "left in TMPDIR: {left:?}");
    }

    fn dmg(&self) -> PathBuf {
        self.dir.join("out dir/drydock-1.2.3-macos-universal.dmg")
    }
}

fn text_of(out: &Output) -> String {
    format!(
        "{}\n{}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn has(args: &[String], value: &str) -> bool {
    args.iter().any(|a| a == value)
}

fn value_after<'a>(args: &'a [String], option: &str) -> &'a str {
    let at = args.iter().position(|a| a == option).unwrap();
    &args[at + 1]
}

#[test]
fn the_app_and_the_image_are_signed_and_verified_and_the_keychain_removed() {
    let rig = Rig::new("signed");
    let out = rig.signed_dmg(&[]);
    assert!(out.status.success(), "{}", text_of(&out));
    let image = std::fs::read_to_string(rig.dmg()).unwrap();
    assert!(image.contains("signature"), "the image is signed: {image}");
    assert!(
        rig.dir
            .join("capture/Drydock.app/Contents/_CodeSignature/CodeResources")
            .is_file(),
        "the app is signed before it is packed"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout
            .lines()
            .last()
            .unwrap()
            .ends_with("drydock-1.2.3-macos-universal.dmg"),
        "{stdout}"
    );

    let calls = rig.calls("codesign");
    let signs: Vec<_> = calls.iter().filter(|c| has(c, "--sign")).collect();
    assert_eq!(signs.len(), 2);
    for sign in &signs {
        assert_eq!(value_after(sign, "--sign"), HASH);
        assert!(has(sign, "--timestamp") && has(sign, "--force"), "{sign:?}");
        assert!(!has(sign, "--deep"), "{sign:?}");
    }
    assert!(signs[0].last().unwrap().ends_with("/Drydock.app"));
    assert_eq!(value_after(signs[0], "--options"), "runtime");
    assert!(signs[1].last().unwrap().ends_with(".dmg"));
    assert!(!has(signs[1], "--options"));
    let verifies: Vec<_> = calls.iter().filter(|c| has(c, "--verify")).collect();
    assert_eq!(verifies.len(), 2);
    assert!(verifies.iter().all(|c| has(c, "--strict")));
    assert!(has(verifies[0], "--deep"));
    assert_eq!(calls.iter().filter(|c| has(c, "--display")).count(), 2);

    assert_eq!(std::fs::read(rig.dir.join("log.cert")).unwrap(), CERT);
    let import = &rig.security("import")[0];
    assert_eq!(value_after(import, "-P"), PASSWORD);
    assert_eq!(value_after(import, "-T"), "/usr/bin/codesign");
    let partition = rig.security("set-key-partition-list");
    assert_eq!(
        value_after(&partition[0], "-S"),
        "apple-tool:,apple:,codesign:"
    );
    let lists = rig.security("list-keychains");
    assert!(
        lists
            .iter()
            .any(|c| has(c, LOGIN) && c.iter().any(|a| a.contains("drydock-sign."))),
        "the new keychain joins the search list: {lists:?}"
    );
    rig.assert_cleaned_up();
    assert!(
        !rig.dir.join("log.leak").exists(),
        "the certificate and password reach only `security`"
    );
    assert!(!text_of(&out).contains(PASSWORD));
}

#[test]
fn a_failure_leaves_no_image_and_no_keychain() {
    for (name, key) in [
        ("import", "STUB_IMPORT_FAIL"),
        ("identity", "STUB_NO_IDENTITY"),
        ("sign", "STUB_SIGN_FAIL"),
        ("verify", "STUB_CHECK_FAIL"),
    ] {
        let rig = Rig::new(&format!("fail-{name}"));
        let out = rig.signed_dmg(&[(key, "1")]);
        assert!(!out.status.success(), "{name}: {}", text_of(&out));
        assert_ne!(out.status.code(), Some(70), "{name}: {}", text_of(&out));
        assert!(!rig.dmg().exists(), "{name}");
        assert!(!text_of(&out).contains(PASSWORD), "{name}");
        rig.assert_cleaned_up();
        if name == "identity" {
            assert!(text_of(&out).contains("Developer ID Application"));
            assert!(rig.calls("codesign").is_empty());
        }
    }
}

#[test]
fn a_missing_secret_is_named_before_anything_happens() {
    for missing in ["MACOS_CERT_P12", "MACOS_CERT_PASSWORD", "APPLE_TEAM_ID"] {
        let rig = Rig::new(&format!("missing-{missing}"));
        let out = rig.signed_dmg(&[(missing, "")]);
        assert_eq!(out.status.code(), Some(1), "{missing}: {}", text_of(&out));
        assert!(String::from_utf8_lossy(&out.stderr).contains(missing));
        assert!(rig.calls("security").is_empty(), "{missing}");
    }
}

#[test]
fn sign_checks_its_arguments_before_codesign() {
    let rig = Rig::new("args");
    write(&rig.dir.join("plain"), b"x", 0o644);
    for args in [&[][..], &[""], &["a.dmg", "b.dmg"], &["plain"]] {
        let out = rig.sign(&[], args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", text_of(&out));
    }
    for args in [["no such.app"], ["no such.dmg"]] {
        let out = rig.sign(&[], &args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text_of(&out));
    }
    write(&rig.dir.join("a.dmg"), b"x", 0o644);
    for missing in [
        "DRYDOCK_SIGN_IDENTITY",
        "DRYDOCK_SIGN_KEYCHAIN",
        "APPLE_TEAM_ID",
    ] {
        let out = rig.sign(&[(missing, "")], &["a.dmg"]);
        assert_eq!(out.status.code(), Some(1), "{missing}: {}", text_of(&out));
        assert!(String::from_utf8_lossy(&out.stderr).contains(missing));
    }
    let help = rig.sign(&[], &["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).starts_with("Usage: sign.sh PATH"));
    assert!(rig.calls("codesign").is_empty());
}

#[test]
fn sign_rejects_a_signature_that_is_not_what_it_asked_for() {
    for (name, key, value, says) in [
        ("team", "STUB_TEAM", "OTHER99999", "TeamIdentifier"),
        ("team-prefix", "STUB_TEAM", "TEAM123456X", "TeamIdentifier"),
        (
            "authority",
            "STUB_AUTHORITY",
            "Apple Development: A",
            "Authority",
        ),
        ("time", "STUB_NO_TIMESTAMP", "1", "timestamp"),
        ("runtime", "STUB_NO_RUNTIME", "1", "hardened runtime"),
    ] {
        let rig = Rig::new(&format!("reject-{name}"));
        std::fs::create_dir_all(rig.dir.join("Some.app")).unwrap();
        let good = rig.sign(&[], &["Some.app"]);
        assert!(good.status.success(), "{}", text_of(&good));
        let out = rig.sign(&[(key, value)], &["Some.app"]);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", text_of(&out));
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(says),
            "{name}: {}",
            text_of(&out)
        );
    }
}

#[test]
fn the_scripts_are_licensed_strict_and_executable() {
    for name in ["sign.sh", "signed-dmg.sh"] {
        let path = packaging(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().take(3).collect();
        assert_eq!(
            lines,
            [
                "#!/usr/bin/env bash",
                "# SPDX-License-Identifier: GPL-3.0-or-later",
                "# Copyright (C) 2026 Subspace Systems"
            ]
        );
        assert!(text.contains("set -euo pipefail"));
        assert!(!text.contains("set -x"));
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "{name} is executable");
    }
}

fn workflow() -> String {
    std::fs::read_to_string(app_dir().join("../.github/workflows/release.yml")).unwrap()
}

/// The lines of one job, comments left out.
fn job(name: &str) -> Vec<String> {
    let start = format!("  {name}:");
    let lines: Vec<String> = workflow()
        .lines()
        .skip_while(|l| l.trim_end() != start)
        .skip(1)
        .take_while(|l| l.is_empty() || l.starts_with("   ") || l.trim_start().starts_with('#'))
        .filter(|l| !l.trim_start().starts_with('#'))
        .map(str::to_string)
        .collect();
    assert!(!lines.is_empty(), "job `{name}` not found in release.yml");
    lines
}

/// The steps of the `mac` job, each as one text.
fn steps() -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for line in job("mac")
        .iter()
        .skip_while(|l| l.trim_end() != "    steps:")
    {
        if line.starts_with("      - ") {
            steps.push(String::new());
        }
        if let Some(step) = steps.last_mut() {
            step.push_str(line);
            step.push('\n');
        }
    }
    steps
}

fn sign_step() -> String {
    let mut found = steps();
    found.retain(|s| s.contains("packaging/macos/signed-dmg.sh"));
    assert_eq!(found.len(), 1, "one signing step");
    found.remove(0)
}

#[test]
fn the_release_workflow_has_a_mac_job_behind_the_release_environment() {
    let lines = job("mac");
    for wanted in [
        "needs: check",
        "if: needs.check.outputs.skip != 'true'",
        "runs-on: macos-15",
        "timeout-minutes: 90",
        "environment: release",
        "contents: read",
    ] {
        assert!(lines.iter().any(|l| l.trim() == wanted), "{wanted}");
    }
    let text = lines.join("\n");
    assert!(!text.contains("continue-on-error"));
    assert!(!text.contains("rust-cache"));
    assert!(!text.contains("DRYDOCK_UPDATE"));
    for wanted in [
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "cargo fetch --locked",
        "DRYDOCK_VERSION: ${{ needs.check.outputs.version }}",
        "DRYDOCK_GIT_HASH",
        "-p drydock-guide",
        "name: mac",
        "${{ runner.temp }}/dmg/*.dmg",
        "if-no-files-found: error",
        "::error title=dmg::",
    ] {
        assert!(text.contains(wanted), "{wanted}");
    }
}

#[test]
fn only_the_signing_step_sees_the_secrets() {
    let step = sign_step();
    for name in ["MACOS_CERT_P12", "MACOS_CERT_PASSWORD", "APPLE_TEAM_ID"] {
        let line = format!("{name}: ${{{{ secrets.{name} }}}}");
        assert!(step.contains(&line), "{line}");
    }
    assert!(step.contains(r#"signed-dmg.sh "$RUNNER_TEMP/dmg" --guide "$RUNNER_TEMP/guide""#));
    assert!(!step.contains("cargo "));
    // These three and the notary key's three (m18-mac-notarize).
    assert_eq!(workflow().matches("secrets.").count(), 6);
    let order: Vec<usize> = [
        "cargo build --release",
        "signed-dmg.sh",
        "packaging/macos/check-dmg.sh",
        "actions/upload-artifact@",
    ]
    .iter()
    .map(|w| {
        steps()
            .iter()
            .position(|s| s.contains(w))
            .unwrap_or_else(|| panic!("{w}"))
    })
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
}

#[test]
fn a_mac_failure_does_not_hold_back_the_draft_release() {
    let draft = job("draft");
    let needs = draft
        .iter()
        .find(|l| l.trim().starts_with("needs:"))
        .unwrap();
    assert_eq!(
        needs.trim(),
        "needs: [check, windows, linux, packages, install-test, mac]"
    );
    job("mac");
}
