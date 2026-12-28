# m18-mac-ci-open-fix: open the model from an app outside the temporary folder

The first run of `check-open.sh` on a real Mac runner failed. `lsregister -f` returned 0, then
`open closed.drydock` said `No application knows how to open URL ... Code=-10814
kLSApplicationNotFoundErr`.

**Likely cause:** the app is in the temporary folder. macOS registers an app there without an error
but never chooses it to open anything. Another project tried the same app in both places: macOS
picked the copy under the home folder and not the one under a temporary folder
(<https://github.com/levelcodeai/levelcode/pull/99>). This is not proved for our app, and each merge
gives one run on a Mac, so the task also retries a failed `open` and prints what the system knows
about the app when it still fails.

Only `app/packaging/macos/check-open.sh` changes. `docs/specs/m18-mac-ci-open.md` still holds
except where this spec says otherwise. No Rust, `bundle.sh`, workflow, README or guide change. It
must run on a Mac's bash 3.2 and BSD tools.

## 1. The work folder is in `~/Applications`

- Make `$HOME/Applications` if it is missing, and remember that this run made it.
- `mktemp -d "$HOME/Applications/drydock-open-check.XXXXXX"` replaces the folder under `TMPDIR`.
  Everything stays in that one folder as now (mount point, app, models, `app.log`), so there is
  still one tag. Nothing goes in `TMPDIR` any more.
- On every exit, in this order: stop the apps; if `lsregister -f` was called,
  `"$lsregister" -u <work>/Drydock.app` while the app is still there (output hidden, failure
  ignored); detach and remove the work folder as now; if this run made `$HOME/Applications`,
  `rmdir` it (ignore a failure, never `rm -r`).
- This is the one exception to "never delete anything under `$HOME`": only this run's own work
  folder and an empty `Applications` it made. The recent files stay untouched.

## 2. A failed `open` is tried again

Both opens: when `open` exits non-zero, wait a second and run the same command again, for up to
`DRYDOCK_OPEN_RETRY_SECONDS` seconds (default 30). Then fail as now (`open failed`). Do not run
`open` again after it returned 0. Still no `-a`, `-b` or `--args`. Keep the stderr of the last try
for the findings. If it took more than one try, print a line saying how many: that tells us
registration is slow.

## 3. Findings, last

The workflow's annotation keeps only the last 20 lines. After the present diagnostics (recent
files, `app.log`, system log) and just before the final `check-open: ...` line, print a compact
block on stderr: at most 16 lines, each cut to 300 characters. In this order:

| Line | From |
| --- | --- |
| `--- findings ---` | |
| `open:` | the last line of the last try's stderr |
| `plist:` | last line of `plutil -lint <app>/Contents/Info.plist` |
| `mdls:` | last line of `mdls -name kMDItemContentType <file>` |
| `system:` | last line of the `osascript` call below: the file's type and the app the system would use |
| `signature:` | from `codesign -dv <app>` (it writes to stderr), the `Identifier=`, `Signature=`, `Info.plist=` and `TeamIdentifier=` lines, joined with spaces |
| `register:` (up to 6 lines) | our app's record in `"$lsregister" -dump`, as below; `register: no record of <app>` if there is none |

The `osascript` call, with the file as its argument:

```
osascript -l JavaScript -e 'ObjC.import("AppKit");
function run(args) {
  const ws = $.NSWorkspace.sharedWorkspace;
  const type = ObjC.unwrap(ws.typeOfFileError(args[0], null));
  const app = ws.URLForApplicationToOpenURL($.NSURL.fileURLWithPath(args[0]));
  return "type " + type + ", opens with " + (app.isNil() ? "no app" : ObjC.unwrap(app.path));
}' <file>
```

The register dump is many megabytes of records separated by lines of dashes. Write it to a file in
the work folder, then use `awk` to find the record whose `path:` line contains
`/<tag>/Drydock.app`, and print that record's lines whose key ends in `flags:` or is
`claimed UTIs:`, with runs of blanks squeezed to one. Print nothing from other records.

**None of this may fail the script or hide the failure.** Any tool may be missing, exit non-zero or
print nothing; its line then says whatever there is. Mind `set -e` and `pipefail`, and a `head` that
closes a pipe early. Each tool is run once. The last line on stderr stays
`check-open: <closed|running> open failed for <file>: <why>`, and the exit code stays 1.

## Also

Update the script's header comment and `usage` text: the app is copied to a folder of its own in
`~/Applications`, removed afterwards. Name this spec next to the old one.

## Tests

`app/crates/drydock/tests/mac_script_open.rs` (do not edit it), run with
`run-tests -p drydock --test mac_script_open`. Its stand-in `open` now refuses an app registered
from `TMPDIR`, as a Mac does, so most of the old tests fail until part 1 is done. A green test run
does not prove the fix: the `dmg` job's next run on `main` does.

## Where to look

- `app/packaging/macos/check-open.sh`: `cleanup`, `stop_apps`, `diagnostics`, `fail_open`, and the
  two `open` calls at the end.
- `mac_script_open.rs`: `Rig` (`calls`, `is_clean`), the stand-ins `LSREGISTER`, `OPEN`, `TOOL`,
  and `fails_at`.
- `.github/workflows/macos.yml`: the `dmg` job's last two steps (read only).
