# m18-mac-ci-dmg: the macOS job builds and checks the universal `.dmg`

The macOS workflow builds release programs for both Apple targets, packs them with
`packaging/macos/dmg.sh`, mounts the image, runs `drydock --version` from the mounted bundle and
keeps the `.dmg` as a run artifact. This is the first place the real `lipo` and `hdiutil` run.

Not in this task: signing, notarization, secrets, the Release workflow and opening files.

## `app/packaging/macos/check-dmg.sh` (new; a skeleton exists)

    check-dmg.sh DMG

bash, `set -euo pipefail`, runs on a Mac's bash 3.2 and BSD tools. `-h` / `--help` prints a usage
text starting `Usage: check-dmg.sh DMG` and exits 0. No argument, an empty one, a second one or an
unknown option: exit 2. A `DMG` that is not a file: exit 1, naming it, before anything is mounted.

1. Make a mount point: `mktemp -d "${TMPDIR:-/tmp}/drydock-dmg-check.XXXXXX"`.
2. `hdiutil attach -nobrowse -readonly -mountpoint <mnt> <DMG>`. If it fails, remove the empty
   mount point and exit 1.
3. Check, in this order, stopping at the first failure with exit 1 and a message on stderr that
   names the path or value:
   - `<mnt>/Drydock.app/Contents/MacOS/drydock` is an executable file;
   - `Contents/Info.plist`, `Contents/Resources/guide/index.html`,
     `Contents/Resources/drydock.icns` and `Contents/Resources/LICENSE` are files;
   - `<mnt>/Applications` is a symbolic link whose target is `/Applications`;
   - `lipo <program> -verify_arch arm64 x86_64` succeeds (the message says `arm64` and `x86_64`);
   - running the mounted program with `--version` exits 0 (message mentions `--version`) and
     prints exactly `Drydock <V>`, where `<V>` is `CFBundleShortVersionString` from `Info.plist`
     (read it as `dmg.sh` does; the message shows what was printed).
4. On success print the DMG's name and the program's version line on stdout, exit 0.

Cleanup, on every exit after a successful attach: `hdiutil detach <mnt>`; if that fails,
`hdiutil detach -force <mnt>`; if that fails too, warn on stderr (the message says `detach`)
without changing the exit status. Remove the mount point with `rmdir` only, never `rm -r`: it may
still hold the volume.

The guide check looks at the file inside the image on purpose. A program built on the runner also
knows the build folder's copy of the guide (`DRYDOCK_DEV_GUIDE`, `guide_help.rs`), so asking the
program where its guide is would prove nothing.

## `.github/workflows/macos.yml`

Two jobs. The existing `macos` job keeps testing; **remove its two debug `cargo build` steps**
(the release builds below cover both targets).

A new job `dmg`, `runs-on: macos-15`, `timeout-minutes: 90`, no `needs:` (a failing test must not
hide the image, and a separate job does not delay the tests: two release builds are slow). Steps:

1. checkout, the toolchain step (with `rustup target add` for both targets), rust-cache
   (`workspaces: app`), `cargo fetch --locked`, as in the `macos` job and with the same pinned SHAs;
2. build the guide:
   `cargo run --release --locked -p drydock-guide -- "$GITHUB_WORKSPACE/docs/guide" "$RUNNER_TEMP/guide"`;
3. one step per target:
   `cargo build --release --locked -p drydock --target aarch64-apple-darwin` (and `x86_64-apple-darwin`);
4. `packaging/macos/dmg.sh "$RUNNER_TEMP/dmg" --guide "$RUNNER_TEMP/guide"`;
5. `packaging/macos/check-dmg.sh "$RUNNER_TEMP/dmg/"*.dmg`;
6. `actions/upload-artifact` (the SHA `release.yml` pins): `name: drydock-macos-universal-dmg`,
   `path: ${{ runner.temp }}/dmg/*.dmg`, `retention-days: 14`, `if-no-files-found: error`, no `if:`;
7. a last step, `if: failure()`, that prints the last lines (about 20) of `$RUNNER_TEMP/dmg.log`
   as one annotation starting `::error title=dmg::`, line breaks written as `%0A` (job logs need a
   sign-in, annotations don't). It must not fail if the log is missing.

Steps 4 and 5 (and, so a build error is in the log, 2 and 3) start with `set -o pipefail` and pipe
`2>&1 | tee -a "$RUNNER_TEMP/dmg.log"`.

No secrets, no `environment:`, no signing, no `continue-on-error`. No `exit 1` and no mention of
Linux runner images anywhere in the file (the existing tests). Update the header comment to name
both jobs.

## `docs/releasing.md`

In the paragraph about the macOS jobs, say that the `dmg` job builds, mounts and checks the
universal `.dmg` and that it can be downloaded from the run page as
`drydock-macos-universal-dmg`. It is unsigned, so Gatekeeper refuses it by default: it is for
testing, not for users. The README does not change.

## Tests

`tests/macos_dmg_check.rs` (the script, with stand-ins for `hdiutil` and `lipo`) and
`tests/macos_workflow.rs` (the workflow as text). Run with
`run-tests -p drydock --test it t_macos_`. Do not edit the tests or `tests/it.rs`.

## Where to look

- `app/packaging/macos/dmg.sh`: its argument handling, `plist_version` and `cleanup`, to follow.
- `.github/workflows/macos.yml`: the `macos` job's steps and its annotation step.
- `.github/workflows/release.yml`: the `drydock-guide` commands and the `upload-artifact` pin.
- `macos_workflow.rs`: `job`, `steps`, `dmg_step`.
- `macos_dmg_check.rs`: `Rig`, `HDIUTIL`, `PROGRAM`.
