# m16-rpm: the .rpm package

Milestone M16 (Linux packages, issue #64). `stage.sh` (merged) lays out the installed file
tree. This task packs that tree into an `.rpm` with `rpmbuild`; the `.deb` and CI come in
other tasks. No new Rust crates.

## What to build

1. **`app/packaging/linux/drydock.spec`** (new). Header comment lines with the SPDX line and
   `# Copyright (C) 2026 Subspace Systems`.
2. **`app/packaging/linux/build-rpm.sh`** (new, executable, `#!/usr/bin/env bash`, SPDX and
   copyright lines like `stage.sh`, `set -euo pipefail`).

## build-rpm.sh

```
build-rpm.sh --binary PATH --version X.Y.Z --out DIR [--release N] [--guide DIR]
```

- `--binary`, `--version` and `--out` are required. `--release` defaults to `1` (digits
  only). `--guide` is a built user guide, passed on to `stage.sh`.
- Missing required option, unknown option, an option without value, a version that is not
  digits and dots, a release that is not digits: usage on stderr, exit 2. A `--binary` that
  is not a file or a `--guide` that is not a directory: message naming it, exit 1. All of
  this is checked **before** `rpmbuild` is looked for and before anything is written
  (`DIR` is not created on an error). If `rpmbuild` is missing: say so, exit 1.
- Work in a temporary directory (`mktemp -d`, removed by an EXIT trap), used as `_topdir`;
  never touch `$HOME/rpmbuild` or the cwd. Make every path absolute first (any cwd works).
- Run `rpmbuild -bb` on `drydock.spec` (next to the script), passing everything as
  `--define`: `drydock_version`, `drydock_release`, `drydock_binary`, `drydock_stage`
  (absolute path of `stage.sh`), optionally `drydock_guide`, and `_topdir`. The spec reads
  no environment.
- Create `DIR` (with parents), copy the one built rpm into it (replacing a same-named
  file), print its absolute path as the **last stdout line**. Keep rpmbuild's output off
  stdout (send it to stderr).

## drydock.spec

- `Name: drydock`, `Version: %{drydock_version}`, `Release: %{drydock_release}`,
  `License: GPL-3.0-or-later`, a one-line `Summary`, and a `%description` of two or three
  sentences in our own words (a 3-D modeling program for woodworking and 3-D printing; name
  no other product). No `URL`.
- No `Source`, `%prep` or `%build` (cargo built the binary).
- `%install`: `bash %{drydock_stage} %{buildroot} --binary %{drydock_binary} --version %{version}`
  plus `--guide %{drydock_guide}` only when that macro is defined (`%{?drydock_guide:...}`).
- `%global debug_package %{nil}`; keep the binary byte for byte as staged (no strip:
  `%global __os_install_post %{nil}` or something narrower); `%global _build_id_links none`
  so no `/usr/lib/.build-id/...` files appear. A comment says why for each.
- Dependencies come from rpmbuild's automatic requires (`libc.so.6` and the other
  libraries). No `Requires:` naming Debian packages or paths; no `BuildRequires`.
- `%files`: `/usr/bin/drydock`; the desktop file and the three hicolor icons by exact name
  (`com.subspacesystems.Drydock`); `%dir /usr/share/doc/drydock`; `README.md`, `NOTICE`,
  `copyright` under it; `%license /usr/share/doc/drydock/LICENSE` (if the rpm in use
  rejects an absolute path there, adapt); the `guide` folder only when `drydock_guide` is
  defined. Never list a system directory (`/usr`, `hicolor/...`): the package owns only
  `/usr/share/doc/drydock` and below.
- `%post` and `%postun`: run `gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor` and
  `update-desktop-database -q /usr/share/applications` **only if the tool exists**
  (`command -v X >/dev/null 2>&1 && X ... || :`), never failing the install. Plain shell, no
  Fedora-only macros, so openSUSE builds it too.
- `%changelog` with one entry (`* Mon Dec 22 2026 Subspace Systems - %{version}-%{release}`,
  `- Packaged build.`). No `%{?dist}`: the file is `drydock-<V>-<R>.<arch>.rpm`.

## Tests

`app/crates/drydock/tests/linux_rpm.rs` (written, frozen). The build tests skip themselves
where `rpmbuild` or `rpm` is missing (this host has neither). `bad_calls_...` and
`spec_file_...` run everywhere. Run the build tests in a container with `rpm-build` if you
can; the oracle may skip them too, so read them carefully.

## Where to look

- `app/packaging/linux/stage.sh`: options, tree and modes it writes (`outline` it).
- `app/crates/drydock/tests/linux_stage.rs`: `staged`, `fixture_guide`, the expected file list.
- `app/crates/drydock/tests/linux_rpm.rs`: `build`, `built_with_guide`, `rpm_q`, `dump`.
- `drydock::window_icon::APP_ID`, `desktop_entry::files_for`: desktop and icon file names.
- `app/packaging/release.sh`: script style (usage, option parsing, SPDX header).
