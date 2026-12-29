// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-ci-open: `packaging/macos/check-open.sh` opens a model through macOS with the app from
//! the `.dmg`, closed and then running, and the macOS workflow runs it. Runs on Linux and macOS:
//! the system tools are stand-ins and the "app" is a `sleep` process.
//! See docs/specs/m18-mac-ci-open.md and docs/specs/m18-mac-ci-open-fix.md.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `attach ... -mountpoint MNT IMAGE` copies `$FIXTURE` into MNT; `detach` empties it again.
const HDIUTIL: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' "hdiutil $*" >> "$LOG"
case $1 in
  attach)
    mnt=
    prev=
    for a in "$@"; do
      [ "$prev" = -mountpoint ] && mnt=$a
      prev=$a
    done
    [ -d "$mnt" ] || exit 64
    cp -R "$FIXTURE"/. "$mnt"/
    ;;
  detach) find "${@: -1}" -mindepth 1 -delete ;;
  *) exit 64 ;;
esac
"#;

/// `-f APP` records the registered app; `open` starts that one, as LaunchServices would. `-dump`
/// prints a long register with another program's record and ours.
const LSREGISTER: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' "lsregister $*" >> "$LOG"
rule=--------------------------------------------------------------------------------
case $1 in
  -f)
    [ -x "${@: -1}/Contents/MacOS/drydock" ] || exit 1
    printf '%s\n' "${@: -1}" > "$STATE/registered"
    ;;
  -u) [ -d "${@: -1}" ] || exit 1 ;;
  -dump)
    [ "${STUB_TOOLS_FAIL:-}" = 1 ] && exit 1
    echo "$rule"
    echo "bundle id:                  Other (0x10)"
    echo "path:                       /Applications/Other.app (0x11)"
    echo "flags:                      other-app-flag"
    echo "$rule"
    echo "bundle id:                  Drydock (0x20)"
    echo "path:                       $(cat "$STATE/registered") (0x21)"
    echo "flags:                      launch-disabled  in-temp-dir"
    echo "claimed UTIs:               com.subspacesystems.drydock.model"
    echo "$rule"
    for ((i = 0; i < 20000; i++)); do echo "filler:                     $i"; done
    ;;
  *) exit 64 ;;
esac
"#;

/// Opens the file named last: starts the app if none runs and adds the file to the recent files.
/// As on a Mac, an app registered from the temporary folder is never chosen.
const OPEN: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' "open $*" >> "$LOG"
file=${@: -1}
[ -f "$file" ] || exit 1
name=${file##*/}
no_app() {
  echo "No application knows how to open URL file://$file (Code=-10814)." >&2
  exit 1
}
[ "${STUB_OPEN_FAILS:-}" = "$name" ] && no_app
if [ "${STUB_LATE:-}" = "$name" ] && [ "$(grep -c "^open .*/$name\$" "$LOG")" -le 2 ]; then
  no_app
fi
registered=$(cat "$STATE/registered")
case $registered in
  "$TMPDIR"/* | "$(cd "$TMPDIR" && pwd -P)"/*) no_app ;;
esac
app=$registered/Contents/MacOS/drydock
[ "${STUB_OTHER_APP:-}" = 1 ] && app=/Applications/Drydock.app/Contents/MacOS/drydock
start() {
  sleep 60 </dev/null >/dev/null 2>&1 &
  printf '%s %s\n' "$!" "$app" >> "$STATE/procs"
}
if [ ! -s "$STATE/procs" ]; then
  start
elif [ "${STUB_SECOND_INSTANCE:-}" = 1 ]; then
  start
fi
[ "${STUB_IGNORES:-}" = "$name" ] && exit 0
list="$HOME/Library/Application Support/Drydock"
mkdir -p "$list"
printf '%s\n' "$file" >> "$list/recent-files"
"#;

/// `-x drydock` lists the live stand-in apps, `-f PATTERN` those whose command has PATTERN.
const PGREP: &str = r#"#!/usr/bin/env bash
set -eu
found=1
[ -f "$STATE/procs" ] || exit 1
while read -r pid cmd; do
  kill -0 "$pid" 2>/dev/null || continue
  grep -q '^State:.*Z' "/proc/$pid/status" 2>/dev/null && continue
  case $1 in
    -x) ;;
    -f) printf '%s\n' "$cmd" | grep -q -- "$2" || continue ;;
    *) exit 64 ;;
  esac
  echo "$pid"
  found=0
done < "$STATE/procs"
exit $found
"#;

/// 60 lines, so the findings are only in the end of the output if they come after it.
const SYSTEM_LOG: &str =
    "#!/usr/bin/env bash\nfor ((i = 0; i < 60; i++)); do echo 'system log line'; done\n";

/// The other tools the findings use: prints what the real one might, or fails.
const TOOL: &str = r#"#!/usr/bin/env bash
printf '%s\n' "${0##*/} $*" >> "$LOG"
if [ "${STUB_TOOLS_FAIL:-}" = 1 ]; then
  echo "${0##*/} is broken" >&2
  exit 1
fi
case ${0##*/} in
  plutil) echo "${@: -1}: OK-from-plutil" ;;
  mdls) echo 'kMDItemContentType = "type-from-mdls"' ;;
  osascript) echo "type-from-osascript, opens with no app" ;;
  codesign)
    {
      echo "Executable=/somewhere/drydock"
      echo "Identifier=drydock-from-codesign"
      echo "Signature=adhoc"
      echo "Info.plist=not bound"
      echo "TeamIdentifier=not set"
    } >&2
    ;;
esac
"#;

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn write(path: &Path, text: &str, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn alive(pid: &str) -> bool {
    let kill = Command::new("bash")
        .args(["-c", &format!("kill -0 {pid} 2>/dev/null")])
        .status()
        .expect("bash runs");
    let zombie = std::fs::read_to_string(format!("/proc/{pid}/status")).is_ok_and(|s| {
        s.lines()
            .any(|l| l.starts_with("State:") && l.contains('Z'))
    });
    kill.success() && !zombie
}

/// Stubs, an image's contents, a model, a home folder and a temp folder. The folder name has a
/// space, so every path must be quoted.
struct Rig(PathBuf);

impl Rig {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("drydock open check {} {test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, text) in [
            ("hdiutil", HDIUTIL),
            ("lsregister", LSREGISTER),
            ("open", OPEN),
            ("pgrep", PGREP),
            ("log", SYSTEM_LOG),
            ("plutil", TOOL),
            ("mdls", TOOL),
            ("osascript", TOOL),
            ("codesign", TOOL),
        ] {
            write(&dir.join("bin").join(name), text, 0o755);
        }
        write(
            &dir.join("image/Drydock.app/Contents/MacOS/drydock"),
            "#!/bin/sh\n",
            0o755,
        );
        write(&dir.join("drydock.dmg"), "image", 0o644);
        write(&dir.join("model.drydock"), "model", 0o644);
        for sub in ["tmp", "home", "state"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        Rig(dir)
    }

    fn run_args(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut command = Command::new("bash");
        command
            .arg(app().join("packaging/macos/check-open.sh"))
            .args(args)
            .current_dir(&self.0)
            .env("PATH", path)
            .env("HOME", self.0.join("home"))
            .env("TMPDIR", self.0.join("tmp"))
            .env("LOG", self.0.join("log"))
            .env("STATE", self.0.join("state"))
            .env("FIXTURE", self.0.join("image"))
            .env("LSREGISTER", self.0.join("bin/lsregister"))
            .env("DRYDOCK_OPEN_CHECK_SECONDS", "3")
            .env("DRYDOCK_OPEN_RETRY_SECONDS", "4");
        for (key, value) in env {
            command.env(key, value);
        }
        command.output().expect("bash runs")
    }

    fn run(&self, env: &[(&str, &str)]) -> Output {
        self.run_args(env, &["drydock.dmg", "model.drydock"])
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.join("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The process ids of every stand-in app that was started.
    fn started(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.join("state/procs"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split(' ').next().unwrap().to_string())
            .collect()
    }

    fn recent(&self) -> String {
        std::fs::read_to_string(
            self.0
                .join("home/Library/Application Support/Drydock/recent-files"),
        )
        .unwrap_or_default()
    }

    /// The calls in the log that start with `what`.
    fn calls(&self, what: &str) -> Vec<String> {
        self.log()
            .into_iter()
            .filter(|l| l.starts_with(what))
            .collect()
    }

    /// Nothing is left in the temp folder, nor an `Applications` folder the home did not have.
    fn is_clean(&self) -> bool {
        std::fs::read_dir(self.0.join("tmp")).unwrap().count() == 0
            && !self.0.join("home/Applications").exists()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        for pid in self.started() {
            let _ = Command::new("bash")
                .args(["-c", &format!("kill -9 {pid} 2>/dev/null")])
                .status();
        }
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Exit 1, and the last line of stderr names the open (`closed` or `running`) and its file.
fn fails_at(rig: &Rig, out: &Output, which: &str) {
    let text = stderr(out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    let last = text
        .trim_end()
        .lines()
        .last()
        .unwrap_or_default()
        .to_string();
    assert!(last.contains(which), "{which}: {text}");
    assert!(last.contains(&format!("{which}.drydock")), "{text}");
    let procs = std::fs::read_to_string(rig.0.join("state/procs")).unwrap_or_default();
    for line in procs.lines().filter(|l| l.contains("drydock-open-check.")) {
        let pid = line.split(' ').next().unwrap();
        assert!(!alive(pid), "the app is stopped: {text}");
    }
    assert!(rig.is_clean(), "work folder removed: {text}");
}

#[test]
fn opens_a_file_with_the_app_closed_and_then_running() {
    let rig = Rig::new("both");
    let out = rig.run(&[]);
    assert!(out.status.success(), "{}", stderr(&out));

    let log = rig.log();
    let at = |what: &str| {
        log.iter()
            .position(|l| l.starts_with(what))
            .unwrap_or_else(|| panic!("no {what}: {log:?}"))
    };
    assert!(at("hdiutil attach") < at("hdiutil detach"), "{log:?}");
    assert!(at("lsregister -f") < at("open "), "{log:?}");
    let opens: Vec<&String> = log.iter().filter(|l| l.starts_with("open ")).collect();
    assert_eq!(opens.len(), 2, "{log:?}");
    assert!(opens[0].ends_with("/closed.drydock"), "{log:?}");
    assert!(opens[1].ends_with("/running.drydock"), "{log:?}");
    for line in &opens {
        for flag in [" -a ", " -b ", "--args"] {
            assert!(!line.contains(flag), "the system picks the app: {line}");
        }
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("closed.drydock"), "{stdout}");
    assert!(stdout.contains("running.drydock"), "{stdout}");
    let started = rig.started();
    assert_eq!(started.len(), 1, "{started:?}");
    assert!(!alive(&started[0]), "the app is stopped afterwards");
    assert!(rig.is_clean());
    assert_eq!(rig.recent().lines().count(), 2, "the list is left alone");
}

#[test]
fn an_old_recent_entry_does_not_count() {
    let rig = Rig::new("old");
    write(
        &rig.0
            .join("home/Library/Application Support/Drydock/recent-files"),
        "/elsewhere/closed.drydock\n/elsewhere/running.drydock\n",
        0o644,
    );
    let out = rig.run(&[("STUB_IGNORES", "closed.drydock")]);
    fails_at(&rig, &out, "closed");
}

#[test]
fn fails_when_the_closed_app_does_not_load_the_file() {
    let rig = Rig::new("closed");
    let out = rig.run(&[("STUB_IGNORES", "closed.drydock")]);
    fails_at(&rig, &out, "closed");
    let all = stderr(&out) + &String::from_utf8_lossy(&out.stdout);
    assert!(all.contains("system log line"), "diagnostics: {all}");
}

#[test]
fn fails_when_the_running_app_does_not_load_the_file() {
    let rig = Rig::new("running");
    let out = rig.run(&[("STUB_IGNORES", "running.drydock")]);
    fails_at(&rig, &out, "running");
}

#[test]
fn fails_when_open_itself_fails() {
    let rig = Rig::new("open fails");
    let out = rig.run(&[("STUB_OPEN_FAILS", "closed.drydock")]);
    fails_at(&rig, &out, "closed");
    let tries = rig.calls("open ").len();
    assert!((2..=6).contains(&tries), "a bounded retry: {tries}");
}

#[test]
fn the_app_is_registered_from_the_home_folder_and_unregistered_afterwards() {
    let rig = Rig::new("home");
    // The user's own Applications folder and what is in it stay.
    let own = rig.0.join("home/Applications/Other.app/keep");
    write(&own, "keep", 0o644);
    let out = rig.run(&[]);
    assert!(out.status.success(), "{}", stderr(&out));

    let registered = rig.calls("lsregister -f ");
    assert_eq!(registered.len(), 1, "{registered:?}");
    let app = registered[0].strip_prefix("lsregister -f ").unwrap();
    assert!(
        app.contains("/home/Applications/drydock-open-check.") && app.ends_with("/Drydock.app"),
        "{app}"
    );
    assert_eq!(
        rig.calls("lsregister -u "),
        [format!("lsregister -u {app}")],
        "unregistered while the app is still there"
    );
    let left: Vec<_> = std::fs::read_dir(rig.0.join("home/Applications"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["Other.app"], "only this run's folder is removed");
    assert!(own.is_file());
}

#[test]
fn an_open_that_works_a_little_later_is_enough() {
    for name in ["closed.drydock", "running.drydock"] {
        let rig = Rig::new(&format!("late {name}"));
        let out = rig.run(&[("STUB_LATE", name)]);
        assert!(out.status.success(), "{name}: {}", stderr(&out));
        assert_eq!(rig.calls("open ").len(), 4, "{:?}", rig.log());
        assert_eq!(rig.started().len(), 1);
        for line in rig.calls("open ") {
            for flag in [" -a ", " -b ", "--args"] {
                assert!(!line.contains(flag), "the system picks the app: {line}");
            }
        }
    }
}

/// The workflow's annotation keeps the last 20 lines of the log.
#[test]
fn the_last_lines_of_a_failure_name_the_cause() {
    let rig = Rig::new("findings");
    let out = rig.run(&[("STUB_OPEN_FAILS", "closed.drydock")]);
    fails_at(&rig, &out, "closed");
    let text = stderr(&out);
    let lines: Vec<&str> = text.lines().collect();
    let end = lines[lines.len().saturating_sub(20)..].join("\n");
    for part in [
        "Code=-10814",
        "OK-from-plutil",
        "type-from-mdls",
        "type-from-osascript, opens with no app",
        "Identifier=drydock-from-codesign",
        "Signature=adhoc",
        "Info.plist=not bound",
        "in-temp-dir",
        "com.subspacesystems.drydock.model",
    ] {
        assert!(end.contains(part), "{part}: {end}");
    }
    assert!(!text.contains("other-app-flag"), "only our record: {end}");
    assert!(!text.contains("filler:"), "only our record: {end}");
    assert!(text.contains("system log line"), "{text}");
}

#[test]
fn broken_diagnostic_tools_do_not_hide_the_failure() {
    let rig = Rig::new("broken tools");
    let out = rig.run(&[
        ("STUB_OPEN_FAILS", "running.drydock"),
        ("STUB_TOOLS_FAIL", "1"),
    ]);
    fails_at(&rig, &out, "running");
    for tool in [
        "plutil",
        "mdls",
        "osascript",
        "codesign",
        "lsregister -dump",
    ] {
        assert_eq!(rig.calls(tool).len(), 1, "{tool}: {:?}", rig.log());
    }
}

#[test]
fn fails_when_another_copy_of_the_app_opens_the_file() {
    let rig = Rig::new("other");
    let out = rig.run(&[("STUB_OTHER_APP", "1")]);
    fails_at(&rig, &out, "closed");
}

#[test]
fn fails_when_the_second_open_starts_a_second_instance() {
    let rig = Rig::new("second");
    let out = rig.run(&[("STUB_SECOND_INSTANCE", "1")]);
    fails_at(&rig, &out, "running");
}

#[test]
fn fails_before_opening_when_drydock_already_runs() {
    let rig = Rig::new("already");
    // A process somebody else started.
    let mut other = Command::new("sleep").arg("60").spawn().expect("sleep runs");
    write(
        &rig.0.join("state/procs"),
        &format!("{} /Applications/drydock\n", other.id()),
        0o644,
    );
    let out = rig.run(&[]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(!rig.log().iter().any(|l| l.starts_with("open ")));
    let still_running = other.try_wait().unwrap().is_none();
    let _ = other.kill();
    let _ = other.wait();
    assert!(still_running, "an app this run did not start is left alone");
}

#[test]
fn checks_its_arguments_before_touching_anything() {
    let rig = Rig::new("args");
    let help = rig.run_args(&[], &["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).starts_with("Usage: check-open.sh DMG MODEL"));
    for args in [
        &[][..],
        &["drydock.dmg"],
        &["drydock.dmg", ""],
        &["drydock.dmg", "model.drydock", "more"],
        &["--nope", "model.drydock"],
    ] {
        assert_eq!(rig.run_args(&[], args).status.code(), Some(2), "{args:?}");
    }
    for (args, missing) in [
        (["no.dmg", "model.drydock"], "no.dmg"),
        (["drydock.dmg", "no.drydock"], "no.drydock"),
    ] {
        let out = rig.run_args(&[], &args);
        assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
        assert!(stderr(&out).contains(missing), "{}", stderr(&out));
    }
    assert!(rig.log().is_empty(), "{:?}", rig.log());
}

// ---- the workflow --------------------------------------------------------------------------

/// The steps of the `macos` job, without comment lines; a step starts at `      - `.
fn mac_steps() -> Vec<String> {
    let text = std::fs::read_to_string(app().join("../.github/workflows/macos.yml")).unwrap();
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with("  ") && !line.starts_with("   ") {
            inside = line.trim() == "macos:";
        } else if inside && line.starts_with("      - ") {
            out.push(line.to_string());
        } else if inside && let Some(step) = out.last_mut() {
            step.push('\n');
            step.push_str(line);
        }
    }
    out
}

#[test]
fn the_macos_job_opens_a_model_after_the_upload_and_reports_a_failure() {
    let steps = mac_steps();
    let index = |what: &str| {
        steps
            .iter()
            .position(|s| s.contains(what))
            .unwrap_or_else(|| panic!("no step with {what:?}"))
    };
    let open = index("packaging/macos/check-open.sh");
    assert!(index("name: drydock-macos-universal-dmg") < open);
    assert!(open < index("::error title=dmg::"));

    let step = &steps[open];
    for part in [
        "set -o pipefail",
        "tee -a \"$RUNNER_TEMP/dmg.log\"",
        "\"$RUNNER_TEMP/dmg/\"*.dmg",
        "$GITHUB_WORKSPACE/docs/examples/house.drydock",
        "timeout-minutes: 10",
    ] {
        assert!(step.contains(part), "{part}: {step}");
    }
    // Its condition (after a passed check, whatever the tests did) is pinned by
    // macos_workflow.rs.
    assert!(!step.contains("continue-on-error"), "{step}");
    assert!(app().join("../docs/examples/house.drydock").is_file());
}
