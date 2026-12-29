// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `packaging/sign-github-release.sh` against stub `gh`, `cargo`, `curl` and `sleep` programs:
//! it signs the Windows manifest, and the Mac one when the draft release has a `.dmg`. A draft
//! without a `.dmg` is published only with `--without-mac`.
//! See docs/specs/m18-mac-update-manifest.md and docs/specs/m18-mac-release-nodmg.md.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sha2::{Digest, Sha256};

const EXE: &str = "drydock-1.2.3-setup.exe";
const DMG: &str = "drydock-1.2.3-macos-universal.dmg";
const BASE: &str = "https://github.com/subspacesystems/drydock/releases";

/// The draft release is the folder `$ROOT/assets`; uploads also land in `$ROOT/uploaded`.
const GH_STUB: &str = r#"#!/usr/bin/env bash
echo "gh $*" >> "$ROOT/log"
[ "$1" = release ] || exit 9
cmd=$2
shift 3
dir=
patterns=()
files=()
json=
while [ $# -gt 0 ]; do
  case $1 in
    --repo|--jq) shift 2;;
    --json) json=$2; shift 2;;
    --dir) dir=$2; shift 2;;
    --pattern) patterns+=("$2"); shift 2;;
    --*) shift;;
    *) files+=("$1"); shift;;
  esac
done
case $cmd in
  view)
    case $json in
      isDraft) echo true;;
      assets) ls -1 "$ROOT/assets";;
      *) exit 9;;
    esac;;
  download)
    found=0
    for p in "${patterns[@]}"; do
      if [ -f "$ROOT/assets/$p" ]; then cp "$ROOT/assets/$p" "$dir/"; found=1; fi
    done
    [ "$found" = 1 ] || { echo "no assets match" >&2; exit 1; };;
  upload)
    for f in "${files[@]}"; do cp "$f" "$ROOT/uploaded/" || exit 1; done;;
  edit) : > "$ROOT/published";;
  *) exit 9;;
esac
"#;

/// Stands in for `cargo run -p drydock-release -- sign [--mac] ... INSTALLER OUT_DIR`.
const CARGO_STUB: &str = r#"#!/usr/bin/env bash
echo "cargo $*" >> "$ROOT/log"
name=manifest
url=
prev=
for a in "$@"; do
  [ "$a" = --mac ] && name=manifest-mac
  [ "$prev" = --installer-url ] && url=$a
  prev=$a
done
[ "${STUB_SIGN_FAIL:-}" = "$name" ] && exit 1
installer=${@: -2:1}
out=${@: -1}
[ -f "$installer" ] || exit 1
mkdir -p "$out"
printf '%s for %s url=%s\n' "$name" "${installer##*/}" "$url" > "$out/$name"
printf 'signature of %s' "$name" > "$out/$name.sig"
"#;

/// Serves uploaded files once the release is published.
const CURL_STUB: &str = r#"#!/usr/bin/env bash
echo "curl $*" >> "$ROOT/log"
out=
url=
while [ $# -gt 0 ]; do
  case $1 in
    --output|-o) out=$2; shift 2;;
    -*) shift;;
    *) url=$1; shift;;
  esac
done
name=${url##*/}
[ -f "$ROOT/published" ] && [ -f "$ROOT/uploaded/$name" ] || exit 22
if [ "${STUB_STALE:-}" = "$name" ]; then echo old > "$out"; else cp "$ROOT/uploaded/$name" "$out"; fi
"#;

const SLEEP_STUB: &str = "#!/bin/sh\nexit 0\n";

struct Rig {
    root: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn sums_line(name: &str, bytes: &[u8]) -> String {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{hex}  {name}\n")
}

impl Rig {
    /// A draft with the Windows installer and, if `dmg`, the Mac image, both in `SHA256SUMS`.
    fn new(name: &str, dmg: bool) -> Rig {
        let root = std::env::temp_dir().join(format!(
            "drydock-sign-release-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["bin", "assets", "uploaded", "tmp"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for (file, body) in [
            ("gh", GH_STUB),
            ("cargo", CARGO_STUB),
            ("curl", CURL_STUB),
            ("sleep", SLEEP_STUB),
        ] {
            let path = root.join("bin").join(file);
            std::fs::write(&path, body).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let rig = Rig { root };
        rig.asset(EXE, b"windows installer");
        let mut sums = sums_line(EXE, b"windows installer");
        if dmg {
            rig.asset(DMG, b"mac image");
            sums.push_str(&sums_line(DMG, b"mac image"));
        }
        rig.asset("SHA256SUMS", sums.as_bytes());
        rig
    }

    fn asset(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.root.join("assets").join(name), bytes).unwrap();
    }

    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/sign-github-release.sh");
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        Command::new("bash")
            .arg(script)
            .args(args)
            .arg("1.2.3")
            .env("PATH", path)
            .env("ROOT", &self.root)
            .env("TMPDIR", self.root.join("tmp"))
            .env("DRYDOCK_UPDATE_SIGNING_KEY", "SECRET-KEY-VALUE")
            .envs(env.iter().copied())
            .output()
            .unwrap()
    }

    fn uploaded(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.root.join("uploaded"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn read_uploaded(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join("uploaded").join(name)).unwrap()
    }

    fn published(&self) -> bool {
        self.root.join("published").exists()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.root.join("log")).unwrap_or_default()
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

const ALL: [&str; 4] = [
    "manifest",
    "manifest-mac",
    "manifest-mac.sig",
    "manifest.sig",
];

fn untouched(rig: &Rig, o: &Output) {
    assert!(!o.status.success(), "{}", text(o));
    assert!(rig.uploaded().is_empty(), "{:?}", rig.uploaded());
    assert!(!rig.published(), "{}", rig.log());
}

#[test]
fn with_a_dmg_both_manifests_are_uploaded_and_published() {
    let rig = Rig::new("both", true);
    let o = rig.run(&[], &[]);
    assert!(o.status.success(), "{}\n{}", text(&o), rig.log());
    assert_eq!(rig.uploaded(), ALL);
    assert!(rig.published());
    assert_eq!(
        rig.read_uploaded("manifest"),
        format!("manifest for {EXE} url={BASE}/download/v1.2.3/{EXE}\n")
    );
    assert_eq!(
        rig.read_uploaded("manifest-mac"),
        format!("manifest-mac for {DMG} url={BASE}/download/v1.2.3/{DMG}\n")
    );
    let log = rig.log();
    for name in ["manifest", "manifest-mac"] {
        assert!(
            log.contains(&format!("{BASE}/latest/download/{name}\n")),
            "{log}"
        );
    }
    assert!(
        log.contains(&format!("--notes-url {BASE}/tag/v1.2.3")),
        "{log}"
    );
    assert!(!text(&o).contains("SECRET-KEY-VALUE") && !log.contains("SECRET-KEY-VALUE"));
    let last_sign = log.rfind("cargo ").unwrap();
    let first_upload = log.find("gh release upload").unwrap();
    assert!(last_sign < first_upload, "sign everything first: {log}");
}

#[test]
fn a_draft_without_a_dmg_is_refused() {
    let rig = Rig::new("nodmg", false);
    let o = rig.run(&[], &[]);
    untouched(&rig, &o);
    let said = text(&o);
    for part in ["no .dmg", "Re-run failed jobs", "--without-mac"] {
        assert!(said.contains(part), "say {part:?}: {said}");
    }
    let log = rig.log();
    assert!(!log.contains("cargo "), "nothing to sign: {log}");
    assert!(!log.contains("gh release upload"), "{log}");
    assert!(!log.contains("gh release edit"), "{log}");
}

#[test]
fn a_dry_run_of_a_draft_without_a_dmg_is_refused_too() {
    let rig = Rig::new("nodmg-dry", false);
    let o = rig.run(&["--dry-run"], &[]);
    untouched(&rig, &o);
    assert!(text(&o).contains("--without-mac"), "{}", text(&o));
}

#[test]
fn without_mac_publishes_the_windows_manifest_alone() {
    let rig = Rig::new("without-mac", false);
    let o = rig.run(&["--without-mac"], &[]);
    assert!(o.status.success(), "{}\n{}", text(&o), rig.log());
    assert_eq!(rig.uploaded(), ["manifest", "manifest.sig"]);
    assert!(rig.published());
    assert!(!rig.log().contains("--mac"), "{}", rig.log());
    assert!(!rig.log().contains("latest/download/manifest-mac"));
    assert!(
        text(&o).contains("no .dmg"),
        "say that Mac updates get nothing: {}",
        text(&o)
    );
}

#[test]
fn without_mac_still_signs_a_dmg_that_is_there() {
    let rig = Rig::new("without-mac-dmg", true);
    let o = rig.run(&["--without-mac"], &[]);
    assert!(o.status.success(), "{}\n{}", text(&o), rig.log());
    assert_eq!(rig.uploaded(), ALL);
    assert!(rig.published());
}

#[test]
fn without_mac_does_not_excuse_a_listed_dmg_that_is_not_on_the_release() {
    let rig = Rig::new("without-mac-lost", true);
    std::fs::remove_file(rig.root.join("assets").join(DMG)).unwrap();
    let o = rig.run(&["--without-mac"], &[]);
    untouched(&rig, &o);
}

#[test]
fn without_mac_does_not_excuse_an_unlisted_dmg() {
    let rig = Rig::new("without-mac-unlisted", true);
    rig.asset(
        "SHA256SUMS",
        sums_line(EXE, b"windows installer").as_bytes(),
    );
    let o = rig.run(&["--without-mac"], &[]);
    untouched(&rig, &o);
}

#[test]
fn the_help_and_the_release_guide_name_without_mac() {
    let rig = Rig::new("help", false);
    let o = rig.run(&["--help"], &[]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("--without-mac"), "{}", text(&o));

    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/releasing.md");
    let guide = std::fs::read_to_string(guide).unwrap();
    assert!(
        guide.contains("--without-mac"),
        "docs/releasing.md does not say how to publish without the Mac"
    );
}

#[test]
fn a_dry_run_signs_both_and_changes_nothing() {
    let rig = Rig::new("dry", true);
    let o = rig.run(&["--dry-run"], &[]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(rig.uploaded().is_empty() && !rig.published());
    let printed = text(&o);
    assert!(
        printed.contains(&format!("manifest for {EXE}")),
        "{printed}"
    );
    assert!(
        printed.contains(&format!("manifest-mac for {DMG}")),
        "{printed}"
    );
}

#[test]
fn a_dmg_that_does_not_match_its_checksum_stops_everything() {
    let rig = Rig::new("badsum", true);
    rig.asset(DMG, b"something else");
    let o = rig.run(&[], &[]);
    untouched(&rig, &o);
}

#[test]
fn a_dmg_missing_from_the_checksums_stops_everything() {
    let rig = Rig::new("unlisted", true);
    rig.asset(
        "SHA256SUMS",
        sums_line(EXE, b"windows installer").as_bytes(),
    );
    let o = rig.run(&[], &[]);
    untouched(&rig, &o);
}

#[test]
fn a_listed_dmg_that_is_not_on_the_release_stops_everything() {
    let rig = Rig::new("lost", true);
    std::fs::remove_file(rig.root.join("assets").join(DMG)).unwrap();
    let o = rig.run(&[], &[]);
    untouched(&rig, &o);
}

#[test]
fn a_failed_mac_signing_stops_everything() {
    let rig = Rig::new("signfail", true);
    let o = rig.run(&[], &[("STUB_SIGN_FAIL", "manifest-mac")]);
    untouched(&rig, &o);
}

#[test]
fn a_stale_mac_manifest_after_publishing_is_an_error() {
    let rig = Rig::new("stale", true);
    let o = rig.run(&[], &[("STUB_STALE", "manifest-mac")]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(rig.published());
    assert!(text(&o).contains("manifest-mac"), "{}", text(&o));
}
