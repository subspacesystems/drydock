# m18-mac-bundle: lay out `Drydock.app`

`app/packaging/macos/bundle.sh` builds the Mac application bundle from an already built program.
It builds nothing itself, needs no Mac and works with the tools of any Unix.

Not in this task: the icon, the file type, the `.dmg`, signing, notarization, updates, CI, and
finding the user guide from inside the bundle. Each has its own task.

## Command

    bundle.sh DEST [--binary PATH] [--guide DIR] [--version V]

- `DEST`: the folder to put `Drydock.app` in; created if missing.
- `--binary`: the program to bundle. Default: `app/target/release/drydock` in this repository,
  found from the script's own location.
- `--guide`: the **built** user guide (a folder with `index.html` at its top). Without it the
  bundle has no guide.
- `--version`: the version in `Info.plist`. Without it: `DRYDOCK_VERSION` if set and not blank,
  else `version` under `[workspace.package]` in `app/Cargo.toml`.
- Each option also works as `--option=value`. `-h` / `--help` prints the usage and exits 0.
- Relative paths are relative to the caller's current folder. Paths may contain spaces.

## Result

    DEST/Drydock.app/
      Contents/
        Info.plist
        MacOS/drydock            the --binary file, byte for byte
        Resources/LICENSE        the repository's LICENSE
        Resources/NOTICE         app/NOTICE
        Resources/guide/...      a copy of --guide (only with --guide)

- Folders and the program have mode 0755, every other file 0644, whatever the umask and the
  modes of the sources are.
- An existing `DEST/Drydock.app` is replaced as a whole, so no old file stays in it. Nothing else
  in `DEST` is touched.

`Info.plist` is an XML property list (with the usual `<?xml?>` line, Apple `DOCTYPE` and
`<plist version="1.0">`) holding one `dict`, with no key twice:

| Key | Value |
| --- | --- |
| `CFBundleDevelopmentRegion` | `en` |
| `CFBundleDisplayName` | `Drydock` |
| `CFBundleExecutable` | `drydock` |
| `CFBundleIdentifier` | `com.subspacesystems.Drydock` (the app's `APP_ID`) |
| `CFBundleInfoDictionaryVersion` | `6.0` |
| `CFBundleName` | `Drydock` |
| `CFBundlePackageType` | `APPL` |
| `CFBundleShortVersionString` | the version |
| `CFBundleVersion` | the version |
| `LSApplicationCategoryType` | `public.app-category.graphics-design` |
| `LSMinimumSystemVersion` | `11.0` |
| `NSHighResolutionCapable` | `<true/>` |
| `NSHumanReadableCopyright` | `Copyright (C) 2026 Subspace Systems` |

Later tasks add keys and files under `Resources`.

## Errors

Every check happens before anything is written or removed. Messages go to stderr.

- Exit 2 (usage): no `DEST` or an empty one, a second positional argument, an unknown option, an
  option with a missing or empty value, or a version (from `--version` or `DRYDOCK_VERSION`) that
  does not match `^[0-9]+(\.[0-9]+)*$`.
- Exit 1: `--binary` (or the default) is not a file; `--guide` is not a folder with `index.html`.

## Script rules

Like `app/packaging/linux/stage.sh`: the SPDX and copyright lines after the `#!/usr/bin/env bash`
line, `set -euo pipefail`, executable. It also has to run on a Mac: bash 3.2 and BSD tools (no
`realpath` options, `readlink -f`, `mapfile`, associative arrays, `find -printf` or
`install -D`).

## Tests

`app/crates/drydock/tests/mac_bundle.rs` (already listed in `tests/it.rs`) and `mac_scripts.rs`:

    run-tests -p drydock --test it t_mac_bundle::
    run-tests -p drydock --test it t_mac_scripts::

## Where to look

- `app/packaging/linux/stage.sh`: the same kind of script (argument parsing, checks before
  writing, repository root, modes).
- `app/packaging/macos/bundle.sh`: the skeleton to fill in.
- `run`, `bundled`, `plist`, `temp_dir` in `tests/mac_bundle.rs`.
