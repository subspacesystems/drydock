# m18-mac-dmg: the universal `.dmg`

`app/packaging/macos/dmg.sh` takes the two already built Mac programs (Apple silicon and Intel),
joins them with `lipo`, lays out `Drydock.app` with `bundle.sh` (task `m18-mac-bundle`) and packs
it, next to a link to `/Applications`, into a disk image with `hdiutil`. It compiles nothing.

Not in this task: building the programs or the guide, signing, notarization, the icon, CI and
publishing. Each has its own task.

## Command

    dmg.sh DEST [--arm64 PATH] [--x86_64 PATH] [--guide DIR] [--version V]

- `DEST`: the folder the image goes in; created if missing.
- `--arm64`: default `app/target/aarch64-apple-darwin/release/drydock` in this repository, found
  from the script's own location.
- `--x86_64`: default `app/target/x86_64-apple-darwin/release/drydock`.
- `--guide`, `--version`: passed to `bundle.sh`. The version is the one `bundle.sh` puts in
  `Info.plist` (option, then `DRYDOCK_VERSION`, then the workspace version); do not repeat its
  rules here.
- Each option also works as `--option=value`. `-h` / `--help` prints the usage and exits 0.
- Relative paths are relative to the caller's current folder. Paths may contain spaces.

## Steps

Work in a fresh folder `mktemp -d "${TMPDIR:-/tmp}/drydock-dmg.XXXXXX"` (give the template: a
bare `mktemp -d` ignores `TMPDIR` on a Mac), removed on every exit.

1. `lipo -create <arm64> <x86_64> -output <work>/drydock`
2. `lipo <work>/drydock -verify_arch arm64 x86_64` (the architectures come last)
3. `bundle.sh <work>/stage --binary <work>/drydock ...` makes `<work>/stage/Drydock.app`.
4. A symbolic link `<work>/stage/Applications` to `/Applications`.
5. `hdiutil create -volname Drydock -srcfolder <work>/stage -fs HFS+ -format UDZO <work>/<name>`
6. Create `DEST` and move the image to `DEST/<name>`.

`<name>` is `drydock-<version>-macos-universal.dmg`. An existing file of that name is replaced;
nothing else in `DEST` is touched. The last line on stdout is `DEST/<name>`, with `DEST` as it
was given.

`lipo` and `hdiutil` are found on `PATH` (the tests put stand-ins there).

## Errors

Messages go to stderr. After any error `DEST` is as it was (not even created) and the work folder
is gone.

- Exit 2 (usage): no `DEST` or an empty one, a second positional argument, an unknown option, an
  option with a missing or empty value, a bad version (`bundle.sh` rejects it with 2).
- Exit 1: an input program is not a file; `lipo` or `hdiutil` is not on `PATH` (name the missing
  one); `bundle.sh` rejects the guide (it exits 1).
- A failing `lipo`, `verify_arch` or `hdiutil` stops the script with a non-zero status.

## Script rules

Like `bundle.sh`: the SPDX and copyright lines after the `#!/usr/bin/env bash` line,
`set -euo pipefail`, executable, bash 3.2 and BSD tools (with `set -u`, bash 3.2 rejects
`"${x[@]}"` of an empty array).

## Tests

`app/crates/drydock/tests/mac_universal_dmg.rs` (already listed in `tests/it.rs`):

    run-tests -p drydock --test it t_mac_universal_dmg::

## Where to look

- `app/packaging/macos/bundle.sh`: called by this script; also the model for argument parsing.
- `app/packaging/macos/dmg.sh`: the skeleton to fill in.
- `LIPO`, `HDIUTIL`, `rig`, `run`, `calls` in `tests/mac_universal_dmg.rs`.
