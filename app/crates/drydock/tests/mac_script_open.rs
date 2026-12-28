// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-ci-open: `packaging/macos/check-open.sh` opens a model through macOS with the app from
//! the `.dmg`, closed and then running, and the macOS workflow runs it. Runs on Linux and macOS:
//! the system tools are stand-ins and the "app" is a `sleep` process.
//! See docs/specs/m18-mac-ci-open.md.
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

/// Records the registered app; `open` starts that one, as LaunchServices would.
const LSREGISTER: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' "lsregister $*" >> "$LOG"
[ -x "${@: -1}/Contents/MacOS/drydock" ] || exit 1
printf '%s\n' "${@: -1}" > "$STATE/registered"
"#;

/// Opens the file named last: starts the app if none runs and adds the file to the recent files.
const OPEN: &str = r#"#!/usr/bin/env bash
set -eu
printf '%s\n' "open $*" >> "$LOG"
file=${@: -1}
[ -f "$file" ] || exit 1
name=${file##*/}
[ "${STUB_OPEN_FAILS:-}" = "$name" ] && exit 1
app=$(cat "$STATE/registered")/Contents/MacOS/drydock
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

const SYSTEM_LOG: &str = "#!/usr/bin/env bash\necho 'system log line'\n";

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
            .env("DRYDOCK_OPEN_CHECK_SECONDS", "3");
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

    fn temp_is_empty(&self) -> bool {
        std::fs::read_dir(self.0.join("tmp")).unwrap().count() == 0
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
    assert!(rig.temp_is_empty(), "work folder removed: {text}");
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
    assert!(rig.temp_is_empty());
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

/// The steps of the `dmg` job, without comment lines; a step starts at `      - `.
fn dmg_steps() -> Vec<String> {
    let text = std::fs::read_to_string(app().join("../.github/workflows/macos.yml")).unwrap();
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with("  ") && !line.starts_with("   ") {
            inside = line.trim() == "dmg:";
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
fn the_dmg_job_opens_a_model_after_the_upload_and_reports_a_failure() {
    let steps = dmg_steps();
    let index = |what: &str| {
        steps
            .iter()
            .position(|s| s.contains(what))
            .unwrap_or_else(|| panic!("no dmg step with {what:?}"))
    };
    let open = index("packaging/macos/check-open.sh");
    assert!(index("actions/upload-artifact@") < open);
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
    assert!(!step.contains("if:"), "{step}");
    assert!(!step.contains("continue-on-error"), "{step}");
    assert!(app().join("../docs/examples/house.drydock").is_file());
}
