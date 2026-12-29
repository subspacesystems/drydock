// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-notarize: `notarize.sh` with stand-ins for `xcrun` and `spctl` at the front of `PATH`,
//! and the Release workflow's `mac`, `draft` and `mac-attach` jobs, with `attach-dmg.sh` against a
//! stand-in `gh` that holds one release. See docs/specs/m18-mac-notarize.md and
//! docs/specs/m18-mac-release-rerun.md.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A stand-in key file: several lines, with characters a shell would trip over.
const KEY: &str = "-----BEGIN PRIVATE KEY-----\nMIGTsecret$body \\n one\nsecretbodytwo\n-----END PRIVATE KEY-----";
const KEY_ID: &str = "KEYID12345";
const ISSUER: &str = "11111111-2222-3333-4444-555555555555";
const ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

/// Logs each call, keeps a copy of the key file it was given, and notes a key in its environment.
const XCRUN: &str = r#"#!/usr/bin/env bash
set -eu
{ printf '@xcrun\n'; printf '%s\n' "$@"; } >> "$LOG"
if [ -n "${APPLE_API_KEY_P8:-}" ]; then echo xcrun >> "$LOG.leak"; fi
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
  if [ "${args[$i]}" = --key ]; then
    key=${args[$((i + 1))]}
    cp "$key" "$LOG.key"
    ls -l "$key" | cut -c1-10 > "$LOG.mode"
  fi
done
case "$1 $2" in
  "notarytool submit")
    if [ "${STUB_NO_ANSWER:-}" = 1 ]; then echo "Error: could not reach the notary" >&2; exit 1; fi
    printf '{"id":"%s","status":"%s","message":"Processing complete"}\n' "$STUB_ID" "${STUB_STATUS:-Accepted}"
    exit "${STUB_SUBMIT_EXIT:-0}" ;;
  "notarytool log") echo '{"issues":[{"message":"STAND-IN NOTARY LOG"}]}' ;;
  "stapler staple")
    [ "${STUB_STAPLE_FAIL:-}" = 1 ] && exit 65
    echo ticket >> "${!#}" ;;
  "stapler validate") [ "${STUB_VALIDATE_FAIL:-}" = 1 ] && exit 65 ;;
  *) echo "unexpected: $*" >&2; exit 99 ;;
esac
exit 0
"#;

const SPCTL: &str = r#"#!/usr/bin/env bash
set -eu
{ printf '@spctl\n'; printf '%s\n' "$@"; } >> "$LOG"
if [ -n "${APPLE_API_KEY_P8:-}" ]; then echo spctl >> "$LOG.leak"; fi
{ echo "${!#}: accepted"; echo "source=${STUB_SOURCE:-Notarized Developer ID}"; } >&2
exit "${STUB_SPCTL_EXIT:-0}"
"#;

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script() -> PathBuf {
    app_dir().join("packaging/macos/notarize.sh")
}

fn write(path: &Path, bytes: &[u8], mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn fresh(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock notary-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scratch dir")).unwrap();
    dir
}

fn path_with(bin: &Path) -> String {
    format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

fn text_of(out: &Output) -> String {
    format!(
        "{}\n{}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

struct Rig {
    dir: PathBuf,
}

impl Rig {
    fn new(test: &str) -> Rig {
        let dir = fresh(test);
        write(&dir.join("bin/xcrun"), XCRUN.as_bytes(), 0o755);
        write(&dir.join("bin/spctl"), SPCTL.as_bytes(), 0o755);
        write(&dir.join("out dir/drydock 1.dmg"), b"image\n", 0o644);
        Rig { dir }
    }

    fn run(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        Command::new("bash")
            .arg(script())
            .args(args)
            .current_dir(&self.dir)
            .env("PATH", path_with(&self.dir.join("bin")))
            .env("TMPDIR", self.dir.join("scratch dir"))
            .env("LOG", self.dir.join("log"))
            .env("STUB_ID", ID)
            .env("APPLE_API_KEY_P8", KEY)
            .env("APPLE_API_KEY_ID", KEY_ID)
            .env("APPLE_API_ISSUER_ID", ISSUER)
            .envs(env.iter().copied())
            .output()
            .unwrap()
    }

    fn notarize(&self, env: &[(&str, &str)]) -> Output {
        self.run(env, &["out dir/drydock 1.dmg"])
    }

    /// Every call as the tool's name followed by its arguments.
    fn calls(&self) -> Vec<Vec<String>> {
        let mut calls: Vec<Vec<String>> = Vec::new();
        let log = std::fs::read_to_string(self.dir.join("log")).unwrap_or_default();
        for line in log.lines() {
            match line.strip_prefix('@') {
                Some(name) => calls.push(vec![name.to_string()]),
                None => calls.last_mut().unwrap().push(line.to_string()),
            }
        }
        calls
    }

    /// The first words of each call: `submit`, `log`, `staple`, `validate`, `spctl`.
    fn done(&self) -> Vec<String> {
        self.calls()
            .iter()
            .map(|c| if c[0] == "spctl" { &c[0] } else { &c[2] }.clone())
            .collect()
    }

    /// Nothing is left in `TMPDIR` (the key file is gone), and no tool had the key in its
    /// environment or its arguments.
    fn assert_key_kept_private(&self, out: &Output) {
        let left: Vec<_> = std::fs::read_dir(self.dir.join("scratch dir"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert!(left.is_empty(), "left in TMPDIR: {left:?}");
        assert!(!self.dir.join("log.leak").exists(), "the key was exported");
        for call in self.calls() {
            assert!(!call.join("\n").contains("secret"), "{call:?}");
        }
        assert!(!text_of(out).contains("secret"), "{}", text_of(out));
    }
}

fn value_after<'a>(args: &'a [String], option: &str) -> &'a str {
    let at = args
        .iter()
        .position(|a| a == option)
        .unwrap_or_else(|| panic!("no {option} in {args:?}"));
    &args[at + 1]
}

#[test]
fn an_accepted_image_is_stapled_validated_and_assessed() {
    let rig = Rig::new("accepted");
    let out = rig.notarize(&[]);
    assert!(out.status.success(), "{}", text_of(&out));
    assert_eq!(rig.done(), ["submit", "staple", "validate", "spctl"]);
    let calls = rig.calls();

    let submit = &calls[0];
    assert_eq!(
        submit[..4],
        ["xcrun", "notarytool", "submit", "out dir/drydock 1.dmg"]
    );
    assert!(submit.iter().any(|a| a == "--wait"));
    assert_eq!(value_after(submit, "--timeout"), "45m");
    assert_eq!(value_after(submit, "--output-format"), "json");
    assert_eq!(value_after(submit, "--key-id"), KEY_ID);
    assert_eq!(value_after(submit, "--issuer"), ISSUER);
    let key = std::fs::read_to_string(rig.dir.join("log.key")).unwrap();
    assert_eq!(key, format!("{KEY}\n"));
    let mode = std::fs::read_to_string(rig.dir.join("log.mode")).unwrap();
    assert_eq!(mode.trim(), "-rw-------");

    for call in &calls[1..3] {
        assert_eq!(call[1], "stapler");
        assert_eq!(call.last().unwrap(), "out dir/drydock 1.dmg");
    }
    assert_eq!(
        calls[3],
        [
            "spctl",
            "--assess",
            "--type",
            "open",
            "--context",
            "context:primary-signature",
            "--verbose=4",
            "out dir/drydock 1.dmg"
        ]
    );
    let text = text_of(&out);
    assert!(text.contains(ID), "the submission id is in the log: {text}");
    assert!(text.contains("source=Notarized Developer ID"), "{text}");
    rig.assert_key_kept_private(&out);
}

#[test]
fn a_rejected_image_prints_the_notary_log_and_is_not_stapled() {
    for (name, status, exit) in [
        ("invalid", "Invalid", "0"),
        ("invalid-exit", "Invalid", "1"),
        ("unfinished", "In Progress", "0"),
    ] {
        let rig = Rig::new(name);
        let out = rig.notarize(&[("STUB_STATUS", status), ("STUB_SUBMIT_EXIT", exit)]);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", text_of(&out));
        assert_eq!(rig.done(), ["submit", "log"], "{name}");
        let log = &rig.calls()[1];
        assert_eq!(log[3], ID);
        assert_eq!(value_after(log, "--key-id"), KEY_ID);
        assert_eq!(value_after(log, "--issuer"), ISSUER);
        assert!(text_of(&out).contains("STAND-IN NOTARY LOG"), "{name}");
        rig.assert_key_kept_private(&out);
    }
}

#[test]
fn a_failed_submission_stops_there() {
    let rig = Rig::new("no-answer");
    let out = rig.notarize(&[("STUB_NO_ANSWER", "1")]);
    assert_eq!(out.status.code(), Some(1), "{}", text_of(&out));
    assert_eq!(rig.done(), ["submit"], "there is no id to ask the log of");
    assert!(text_of(&out).contains("could not reach the notary"));
    rig.assert_key_kept_private(&out);

    // Accepted in the answer, but notarytool itself failed.
    let rig = Rig::new("submit-exit");
    let out = rig.notarize(&[("STUB_SUBMIT_EXIT", "1")]);
    assert!(!out.status.success(), "{}", text_of(&out));
    assert!(!rig.done().iter().any(|c| c == "staple"));
    rig.assert_key_kept_private(&out);
}

#[test]
fn a_failed_staple_or_assessment_fails_the_script() {
    for (name, env) in [
        ("staple", ("STUB_STAPLE_FAIL", "1")),
        ("validate", ("STUB_VALIDATE_FAIL", "1")),
        ("assess", ("STUB_SPCTL_EXIT", "3")),
        ("source", ("STUB_SOURCE", "Developer ID")),
        ("unnotarized", ("STUB_SOURCE", "Unnotarized Developer ID")),
    ] {
        let rig = Rig::new(name);
        let out = rig.notarize(&[env]);
        assert!(!out.status.success(), "{name}: {}", text_of(&out));
        assert!(rig.done().iter().any(|c| c == "staple"), "{name}");
        rig.assert_key_kept_private(&out);
    }
}

#[test]
fn nothing_is_submitted_without_the_key_or_an_image() {
    let rig = Rig::new("refused");
    for name in [
        "APPLE_API_KEY_P8",
        "APPLE_API_KEY_ID",
        "APPLE_API_ISSUER_ID",
    ] {
        let out = rig.notarize(&[(name, "")]);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", text_of(&out));
        assert!(String::from_utf8_lossy(&out.stderr).contains(name));
    }
    let out = rig.run(&[], &["out dir/missing.dmg"]);
    assert_eq!(out.status.code(), Some(1), "{}", text_of(&out));
    for args in [
        &[][..],
        &[""][..],
        &["out dir/drydock 1.dmg", "second.dmg"][..],
        &["bin/xcrun"][..],
    ] {
        let out = rig.run(&[], args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", text_of(&out));
    }
    let help = rig.run(&[], &["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage: notarize.sh"));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());
}

#[test]
fn the_script_is_licensed_strict_and_executable() {
    let text = std::fs::read_to_string(script()).unwrap();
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
    let mode = std::fs::metadata(script()).unwrap().permissions().mode();
    assert_ne!(mode & 0o111, 0, "notarize.sh is executable");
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

/// The steps of a job, each as one text.
fn steps(name: &str) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for line in job(name)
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

#[test]
fn the_mac_job_notarizes_before_it_keeps_the_image() {
    let steps = steps("mac");
    let at = |what: &str| {
        let found: Vec<usize> = (0..steps.len())
            .filter(|&i| steps[i].contains(what))
            .collect();
        assert_eq!(found.len(), 1, "one step with {what}");
        found[0]
    };
    let notarize = at("packaging/macos/notarize.sh");
    assert!(at("packaging/macos/signed-dmg.sh") < notarize);
    assert!(at("packaging/macos/check-dmg.sh") < notarize);
    assert!(notarize < at("actions/upload-artifact@"));
    let step = &steps[notarize];
    for name in [
        "APPLE_API_KEY_P8",
        "APPLE_API_KEY_ID",
        "APPLE_API_ISSUER_ID",
    ] {
        let line = format!("{name}: ${{{{ secrets.{name} }}}}");
        assert!(step.contains(&line), "{line}");
        assert_eq!(workflow().matches(&format!("secrets.{name}")).count(), 1);
    }
    assert!(
        step.contains("set -o pipefail"),
        "tee must not hide a failure"
    );
    assert!(step.contains(r#"notarize.sh "$RUNNER_TEMP/dmg/"*.dmg"#));
    assert!(step.contains("$RUNNER_TEMP/dmg.log"));
    assert!(!step.contains("if:"));
}

fn line_of(job_name: &str, start: &str) -> String {
    job(job_name)
        .iter()
        .find(|l| l.starts_with(start))
        .unwrap_or_else(|| panic!("{job_name} has no `{start}`"))
        .trim()
        .to_string()
}

#[test]
fn the_draft_release_does_not_need_the_mac_job() {
    // A job that needs `mac` runs again with "Re-run failed jobs" and fails on the release.
    assert_eq!(
        line_of("draft", "    needs:"),
        "needs: [check, windows, linux, packages, install-test]"
    );
    assert_eq!(
        line_of("draft", "    if:"),
        "if: ${{ !cancelled() && needs.check.result == 'success' && \
         needs.windows.result == 'success' && needs.linux.result == 'success' && \
         needs.packages.result == 'success' && needs.install-test.result == 'success' }}"
    );
    let draft = job("draft").join("\n");
    assert!(!draft.contains("dmg"), "{draft}");
    assert!(!draft.contains("macOS"), "{draft}");
}

#[test]
fn a_job_of_its_own_adds_the_image_to_the_draft() {
    assert_eq!(
        line_of("mac-attach", "    needs:"),
        "needs: [check, draft, mac]"
    );
    // No status function, so it runs only when `draft` and `mac` both succeeded.
    assert_eq!(
        line_of("mac-attach", "    if:"),
        "if: needs.check.outputs.skip != 'true'"
    );
    assert!(line_of("mac-attach", "    runs-on:").contains("ubuntu-"));
    let text = job("mac-attach").join("\n");
    assert!(text.contains("      contents: write"), "{text}");
    assert!(!text.contains("environment:"), "no approval: {text}");
    assert!(!text.contains("secrets."), "{text}");
    assert!(!text.contains("continue-on-error"), "{text}");
    for line in [
        "VERSION: ${{ needs.check.outputs.version }}",
        "GH_TOKEN: ${{ github.token }}",
        "GH_REPO: ${{ github.repository }}",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    let steps = steps("mac-attach");
    let at = |what: &str| {
        steps
            .iter()
            .position(|s| s.contains(what))
            .unwrap_or_else(|| panic!("mac-attach has no step with {what}"))
    };
    let download = at("actions/download-artifact@");
    assert!(
        steps[download].lines().any(|l| l.trim() == "name: mac"),
        "only the mac artifact: {}",
        steps[download]
    );
    let run = at("packaging/macos/attach-dmg.sh");
    assert!(at("actions/checkout@") < run);
    assert!(download < run);
    assert!(steps[run].contains("drydock-$VERSION-macos-universal.dmg"));
}

#[test]
fn the_workflow_comments_no_longer_say_a_rerun_cannot_add_the_image() {
    let text = workflow().replace("\n  # ", " ").replace("\n# ", " ");
    assert!(!text.contains("does not add it"));
    assert!(!text.contains("Waits for mac"));
}

/// The shell text of the `Draft release` step.
#[cfg(target_os = "linux")]
fn draft_script() -> String {
    let step = steps("draft")
        .into_iter()
        .find(|s| s.contains("- name: Draft release"))
        .expect("the Draft release step");
    let lines: Vec<&str> = step
        .lines()
        .skip_while(|l| l.trim() != "run: |")
        .skip(1)
        .map(|l| l.get(10..).unwrap_or(""))
        .collect();
    lines.join("\n")
}

/// Runs the step over a folder of downloaded artifacts with a stand-in `gh`; returns the files of
/// `SHA256SUMS` and `gh release create`'s arguments.
#[cfg(target_os = "linux")]
fn draft_release(test: &str, extra: &[&str]) -> (Vec<String>, Vec<String>) {
    let dir = fresh(test);
    write(
        &dir.join("bin/gh"),
        b"#!/usr/bin/env bash\ncase \"$1 $2\" in\n  \"release view\") exit 1 ;;\n  \"release create\") printf '%s\\n' \"${@:3}\" > \"$LOG\" ;;\n  *) exit 99 ;;\nesac\n",
        0o755,
    );
    let usual = [
        "INSTALL.txt",
        "drydock-1.2.3-setup.exe",
        "drydock-1.2.3-linux-x86_64.tar.gz",
        "drydock_1.2.3_amd64.deb",
        "drydock-1.2.3-1.x86_64.rpm",
    ];
    for name in usual.iter().chain(extra) {
        write(&dir.join("dist").join(name), name.as_bytes(), 0o644);
    }
    let out = Command::new("bash")
        .args(["-eo", "pipefail", "-c", &draft_script()])
        .current_dir(&dir)
        .env("PATH", path_with(&dir.join("bin")))
        .env("LOG", dir.join("log"))
        .env("VERSION", "1.2.3")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text_of(&out));
    let checked = Command::new("sha256sum")
        .args(["-c", "SHA256SUMS"])
        .current_dir(dir.join("dist"))
        .output()
        .unwrap();
    assert!(checked.status.success(), "{}", text_of(&checked));
    let mut hashed: Vec<String> = std::fs::read_to_string(dir.join("dist/SHA256SUMS"))
        .unwrap()
        .lines()
        .map(|l| l.split_once("  ").unwrap().1.to_string())
        .collect();
    hashed.sort();
    let args = std::fs::read_to_string(dir.join("log"))
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    (hashed, args)
}

#[cfg(target_os = "linux")]
#[test]
fn the_draft_release_leaves_the_image_to_the_later_job() {
    // `download-artifact` may or may not have the image, depending on which job ended first.
    let both: [&[&str]; 2] = [&[], &["drydock-1.2.3-macos-universal.dmg"]];
    for (i, extra) in both.into_iter().enumerate() {
        let (hashed, args) = draft_release(&format!("draft-{i}"), extra);
        assert_eq!(hashed.len(), 5, "{hashed:?}");
        for file in &hashed {
            assert!(args.contains(file), "{file}: {args:?}");
        }
        assert!(args.iter().any(|a| a == "--draft"));
        assert!(args.iter().any(|a| a == "SHA256SUMS"));
        assert!(args.iter().all(|a| !a.is_empty()), "{args:?}");
        assert!(args.iter().all(|a| !a.contains(".dmg")), "{args:?}");
        assert!(!value_after(&args, "--notes").contains("macOS"), "{args:?}");
    }
}

#[test]
fn releasing_docs_name_the_notary_secrets() {
    let docs = std::fs::read_to_string(app_dir().join("../docs/releasing.md")).unwrap();
    for name in [
        "APPLE_API_KEY_P8",
        "APPLE_API_KEY_ID",
        "APPLE_API_ISSUER_ID",
    ] {
        assert!(
            docs.contains(name),
            "docs/releasing.md does not name {name}"
        );
    }
    assert!(!docs.contains("TODO(m18-mac-notarize)"));
}

#[test]
fn releasing_docs_say_how_to_add_the_image_after_the_draft() {
    let docs = std::fs::read_to_string(app_dir().join("../docs/releasing.md")).unwrap();
    let docs = docs.split_whitespace().collect::<Vec<_>>().join(" ");
    for words in ["Re-run failed jobs", "Re-run all jobs", "15 minutes"] {
        assert!(docs.contains(words), "docs/releasing.md lacks `{words}`");
    }
    for stale in [
        "does not add it",
        "draft waits for the mac job",
        "draft waits for mac",
        "goes out without the image",
    ] {
        assert!(
            !docs.contains(stale),
            "docs/releasing.md still says `{stale}`"
        );
    }
}

/// `gh` over one release kept in `$REL`: `assets/`, `notes` and `draft`. Only the calls the spec
/// lists work. `FAIL_UPLOAD=name` fails that upload after removing the old asset, as `--clobber`
/// does.
#[cfg(target_os = "linux")]
const GH: &str = r#"#!/usr/bin/env bash
set -eu
{ printf '%s ' "$@" | tr '\n' ' '; echo; } >> "$LOG"
[ "${GH_REPO:-}" = owner/repo ] || { echo "no GH_REPO" >&2; exit 99; }
[ "$1" = release ] || exit 99
verb=$2
[ "$3" = v1.2.3 ] || exit 99
shift 3
[ -f "$REL/draft" ] || { echo "release not found" >&2; exit 1; }
case $verb in
  view)
    case "$*" in
      "--json isDraft --jq .isDraft") cat "$REL/draft" ;;
      "--json body --jq .body") cat "$REL/notes"; echo ;;
      "--json assets --jq .assets[].name") ls "$REL/assets" ;;
      *) echo "unexpected view: $*" >&2; exit 99 ;;
    esac ;;
  download)
    pattern= dir=. clobber=
    while [ $# -gt 0 ]; do
      case $1 in
        --pattern) pattern=$2; shift 2 ;;
        --dir) dir=$2; shift 2 ;;
        --clobber) clobber=1; shift ;;
        *) echo "unexpected download: $1" >&2; exit 99 ;;
      esac
    done
    [ -n "$pattern" ] || exit 99
    [ -f "$REL/assets/$pattern" ] || { echo "no assets match" >&2; exit 1; }
    mkdir -p "$dir"
    if [ -z "$clobber" ] && [ -e "$dir/$pattern" ]; then echo "$pattern exists" >&2; exit 1; fi
    cp "$REL/assets/$pattern" "$dir/$pattern" ;;
  upload)
    clobber= files=()
    for a in "$@"; do
      case $a in
        --clobber) clobber=1 ;;
        -*) echo "unexpected upload: $a" >&2; exit 99 ;;
        *) files+=("$a") ;;
      esac
    done
    for f in "${files[@]}"; do
      name=$(basename "$f")
      if [ -z "$clobber" ] && [ -e "$REL/assets/$name" ]; then echo "$name exists" >&2; exit 1; fi
      rm -f "$REL/assets/$name"
      if [ "${FAIL_UPLOAD:-}" = "$name" ]; then echo "upload failed" >&2; exit 1; fi
      cp "$f" "$REL/assets/$name"
    done ;;
  edit)
    case "${1:-} $#" in
      "--notes 2") printf '%s' "$2" > "$REL/notes" ;;
      "--notes-file 2") if [ "$2" = - ]; then cat > "$REL/notes"; else cat "$2" > "$REL/notes"; fi ;;
      *) echo "unexpected edit: $*" >&2; exit 99 ;;
    esac ;;
  *) echo "unexpected: $verb" >&2; exit 99 ;;
esac
"#;

#[cfg(target_os = "linux")]
const IMAGE: &str = "drydock-1.2.3-macos-universal.dmg";
#[cfg(target_os = "linux")]
const MAC_NOTE: &str =
    "macOS: download drydock-1.2.3-macos-universal.dmg and drag Drydock to Applications.";
/// The notes of a draft, with a maintainer's own text after the workflow's.
#[cfg(target_os = "linux")]
const NOTES: &str = "Windows: run drydock-1.2.3-setup.exe.\n\n## What's new\n\n- \"Quoted\" $things and `ticks`, 100% \\n kept.";
#[cfg(target_os = "linux")]
const OTHERS: [&str; 3] = [
    "INSTALL.txt",
    "drydock-1.2.3-setup.exe",
    "drydock-1.2.3-linux-x86_64.tar.gz",
];

#[cfg(target_os = "linux")]
fn hash_line(dir: &Path, name: &str) -> String {
    let out = Command::new("sha256sum")
        .arg(name)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text_of(&out));
    String::from_utf8(out.stdout).unwrap()
}

/// A draft release as the `draft` job leaves it, and the `mac` job's image next to it.
#[cfg(target_os = "linux")]
struct Release {
    dir: PathBuf,
}

#[cfg(target_os = "linux")]
impl Release {
    fn new(test: &str) -> Release {
        let dir = fresh(test);
        write(&dir.join("bin/gh"), GH.as_bytes(), 0o755);
        let release = Release { dir };
        let assets = release.dir.join("release/assets");
        let mut sums = String::new();
        for name in OTHERS {
            write(&assets.join(name), name.as_bytes(), 0o644);
            sums.push_str(&hash_line(&assets, name));
        }
        write(&assets.join("SHA256SUMS"), sums.as_bytes(), 0o644);
        write(&release.dir.join("release/notes"), NOTES.as_bytes(), 0o644);
        write(&release.dir.join("release/draft"), b"true\n", 0o644);
        release.build(b"image one\n");
        release
    }

    fn build(&self, bytes: &[u8]) {
        write(&self.dir.join("mac artifact").join(IMAGE), bytes, 0o644);
    }

    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new("bash")
            .arg(app_dir().join("packaging/macos/attach-dmg.sh"))
            .args(args)
            .current_dir(&self.dir)
            .env("PATH", path_with(&self.dir.join("bin")))
            .env("TMPDIR", self.dir.join("scratch dir"))
            .env("LOG", self.dir.join("log"))
            .env("REL", self.dir.join("release"))
            .env("GH_REPO", "owner/repo")
            .env("GH_TOKEN", "stand-in")
            .envs(env.iter().copied())
            .output()
            .unwrap()
    }

    fn attach(&self, env: &[(&str, &str)]) -> Output {
        self.run(&["1.2.3", &format!("mac artifact/{IMAGE}")], env)
    }

    fn asset(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join("release/assets").join(name))
            .unwrap_or_else(|e| panic!("asset {name}: {e}"))
    }

    fn notes(&self) -> String {
        std::fs::read_to_string(self.dir.join("release/notes")).unwrap()
    }

    /// Every asset's name and text, and the notes.
    fn state(&self) -> (Vec<(String, String)>, String) {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.join("release/assets"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        let assets = names
            .into_iter()
            .map(|n| (n.clone(), self.asset(&n)))
            .collect();
        (assets, self.notes())
    }

    fn assert_complete(&self, image: &str) {
        assert_eq!(self.asset(IMAGE), image);
        let assets = self.dir.join("release/assets");
        let mut want: String = OTHERS.iter().map(|n| hash_line(&assets, n)).collect();
        want.push_str(&hash_line(&assets, IMAGE));
        assert_eq!(self.asset("SHA256SUMS"), want);
        assert_eq!(self.state().0.len(), OTHERS.len() + 2, "{:?}", self.state());
        let notes = self.notes();
        assert!(notes.starts_with(NOTES), "{notes}");
        assert_eq!(notes.matches(MAC_NOTE).count(), 1, "{notes}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_image_its_hash_and_the_note_are_added_to_the_draft() {
    let release = Release::new("attach");
    let out = release.attach(&[]);
    assert!(out.status.success(), "{}", text_of(&out));
    release.assert_complete("image one\n");
}

#[cfg(target_os = "linux")]
#[test]
fn running_again_replaces_the_image_and_adds_nothing_twice() {
    let release = Release::new("attach-twice");
    for image in ["image one\n", "image one\n", "image two, rebuilt\n"] {
        release.build(image.as_bytes());
        let out = release.attach(&[]);
        assert!(out.status.success(), "{}", text_of(&out));
        release.assert_complete(image);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_published_release_is_not_changed() {
    let release = Release::new("attach-published");
    write(&release.dir.join("release/draft"), b"false\n", 0o644);
    let before = release.state();
    let out = release.attach(&[]);
    assert!(!out.status.success(), "{}", text_of(&out));
    assert!(text_of(&out).contains("not a draft"), "{}", text_of(&out));
    assert_eq!(release.state(), before);
}

#[cfg(target_os = "linux")]
#[test]
fn a_missing_release_or_image_changes_nothing() {
    let release = Release::new("attach-nothing");
    let before = release.state();
    for args in [
        &["1.2.3", "mac artifact/absent.dmg"][..],
        &["1.2.3", "release/assets/INSTALL.txt"][..],
        &["1.2.3"][..],
        &[][..],
    ] {
        let out = release.run(args, &[]);
        assert!(!out.status.success(), "{args:?}: {}", text_of(&out));
        assert_eq!(release.state(), before, "{args:?}");
    }
    std::fs::remove_file(release.dir.join("release/draft")).unwrap();
    let out = release.attach(&[]);
    assert!(!out.status.success(), "{}", text_of(&out));
    assert_eq!(release.state(), before);
}

#[cfg(target_os = "linux")]
#[test]
fn a_draft_without_the_other_hashes_is_left_alone() {
    for (test, sums) in [("attach-no-sums", None), ("attach-empty-sums", Some(""))] {
        let release = Release::new(test);
        let path = release.dir.join("release/assets/SHA256SUMS");
        match sums {
            None => std::fs::remove_file(path).unwrap(),
            Some(text) => std::fs::write(path, text).unwrap(),
        }
        let before = release.state();
        let out = release.attach(&[]);
        assert!(!out.status.success(), "{}", text_of(&out));
        let said = text_of(&out);
        assert!(said.contains("SHA256SUMS"), "{said}");
        assert!(said.contains("Re-run all jobs"), "{said}");
        assert_eq!(release.state(), before);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_image_left_without_its_hash_is_finished_by_the_next_run() {
    let release = Release::new("attach-half");
    write(
        &release.dir.join("release/assets").join(IMAGE),
        b"from an earlier run\n",
        0o644,
    );
    let out = release.attach(&[]);
    assert!(out.status.success(), "{}", text_of(&out));
    release.assert_complete("image one\n");
}

#[cfg(target_os = "linux")]
#[test]
fn a_failed_upload_is_reported_and_never_leaves_a_short_hash_list() {
    let release = Release::new("attach-image-fails");
    let sums = release.asset("SHA256SUMS");
    let out = release.attach(&[("FAIL_UPLOAD", IMAGE)]);
    assert!(!out.status.success(), "{}", text_of(&out));
    assert_eq!(release.asset("SHA256SUMS"), sums);
    assert_eq!(release.notes(), NOTES);
    let out = release.attach(&[]);
    assert!(out.status.success(), "{}", text_of(&out));
    release.assert_complete("image one\n");

    let release = Release::new("attach-sums-fails");
    let out = release.attach(&[("FAIL_UPLOAD", "SHA256SUMS")]);
    assert!(!out.status.success(), "{}", text_of(&out));
    assert_eq!(release.notes(), NOTES);
    // `--clobber` removed the old list: the next run must not write one with the image alone.
    let before = release.state();
    let out = release.attach(&[]);
    assert!(!out.status.success(), "{}", text_of(&out));
    assert_eq!(release.state(), before);
}

#[cfg(target_os = "linux")]
#[test]
fn the_attach_script_is_licensed_strict_and_executable() {
    let path = app_dir().join("packaging/macos/attach-dmg.sh");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("#!/usr/bin/env bash\n# SPDX-License-Identifier: GPL-3.0-or-later\n"));
    assert!(text.contains("Copyright (C) 2026 Subspace Systems"));
    assert!(text.contains("set -euo pipefail"));
    assert!(!text.contains("set -x"));
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    assert_ne!(mode & 0o111, 0, "attach-dmg.sh is executable");
}
