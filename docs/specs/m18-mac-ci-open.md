# m18-mac-ci-open: the macOS job opens a `.drydock` file through the system

The `dmg` job takes the app out of the `.dmg` it built and opens a `.drydock` file with the
system's `open`, as a double-click does: once with Drydock closed, once with it running. There is
no Mac to try this on, so the runner's result is the only proof: the step must fail loudly.

**No Rust source changes.** The signal that a file was really opened already exists: the program
adds a path to its recent files only after the file loaded. The list is
`$HOME/Library/Application Support/Drydock/recent-files`, one absolute path per line.

## `app/packaging/macos/check-open.sh` (new; a skeleton exists)

    check-open.sh DMG MODEL

bash, `set -euo pipefail`, runs on a Mac's bash 3.2 and BSD tools; follow `check-dmg.sh`.
`-h` / `--help` prints a usage text starting `Usage: check-open.sh DMG MODEL` and exits 0. Not
exactly two non-empty arguments, or an unknown option: exit 2. A `DMG` or `MODEL` that is not a
file: exit 1, naming it, before anything is mounted or opened.

Environment:

- `DRYDOCK_OPEN_CHECK_SECONDS`: how long to wait for each file, default 120.
- `LSREGISTER`: default
  `/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister`.

Steps:

1. If `pgrep -x drydock` finds a process, fail: the first open would not test a closed app.
2. Make a work folder, `mktemp -d "${TMPDIR:-/tmp}/drydock-open-check.XXXXXX"`, and take its real
   path (`cd` + `pwd -P`). Its last component is the *tag*.
3. `hdiutil attach -nobrowse -readonly -mountpoint <work>/mnt <DMG>`, `cp -R` the `Drydock.app`
   to `<work>/Drydock.app`, detach (`-force` if the plain detach fails).
4. `"$LSREGISTER" -f <work>/Drydock.app`, so the system knows the file type.
5. Copy `MODEL` to `<work>/closed.drydock` and `<work>/running.drydock`. Two names, because
   opening the file that is already open loads nothing.
6. **Closed:** `open --stderr <work>/app.log <work>/closed.drydock`. No `-a`, `-b` or `--args`:
   the system must pick the app from the file type. Wait (poll about once a second) until a line
   of the recent files contains `/<tag>/closed.drydock` (match only this tail: the program may see
   `/var/...` or `/private/var/...`). Then `pgrep -x drydock` must give exactly one process, and
   it must be among `pgrep -f "/<tag>/Drydock.app/Contents/MacOS/drydock"` (not some other copy).
7. **Running:** `open <work>/running.drydock`. Wait the same way for `/<tag>/running.drydock`.
   Then `pgrep -x drydock` must give the same single process as before (not a second instance,
   and not a restart).
8. Print one line each for the closed and the running open, naming the file, and exit 0.

Failures exit 1. After a failed `open`, wait or process check, print diagnostics first (the recent
files, `<work>/app.log`, the last 20 lines of
`log show --last 5m --predicate 'process == "drydock"'`; none of these may fail the script), and
**last** one line on stderr saying which open failed (`closed` or `running`), naming the file, and
why. The workflow reports only the end of the log.

On every exit (trap): stop the app processes this run started (those matching the `pgrep -f`
pattern; `kill`, then `kill -9` if still there after a few seconds), detach the image if still
mounted, and remove the work folder. Remove the mount point with `rmdir`; if that fails the volume
may still be there, so do not `rm -r` the work folder. Never delete or edit the recent files or
anything else under `$HOME`.

## `.github/workflows/macos.yml`

One new step in the `dmg` job, **after** the upload (so the `.dmg` can be downloaded when this
fails) and **before** the `::error title=dmg::` step (so that step reports it):

- `timeout-minutes: 10`, no `if:`, no `continue-on-error`;
- `set -o pipefail`, then `packaging/macos/check-open.sh "$RUNNER_TEMP/dmg/"*.dmg
  "$GITHUB_WORKSPACE/docs/examples/house.drydock" 2>&1 | tee -a "$RUNNER_TEMP/dmg.log"`.

The existing tests of the workflow still hold.

## `docs/releasing.md`

Where it describes the `dmg` job, add that it also opens a `.drydock` file through the system with
the built app, closed and running. The README does not change.

## Tests

`tests/mac_script_open.rs`: the script with stand-ins for `hdiutil`, `open`, `pgrep`, `log` and
`lsregister`, and the workflow as text. Run with
`run-tests -p drydock --test it t_mac_script_open` and `t_macos_`. Do not edit the tests or
`tests/it.rs`.

## Where to look

- `app/packaging/macos/check-dmg.sh`: argument handling, mounting and cleanup, to follow.
- `.github/workflows/macos.yml`: the `dmg` job's steps.
- `mac_script_open.rs`: `Rig`, `OPEN`, `PGREP`.
- `remember_recent`, `recent_file` (read only: where the signal comes from).
