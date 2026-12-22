# m16-deb: build the .deb from the staged tree

Milestone M16 (Linux packages, issue #64). `m16-linux-layout` added `stage.sh`, which lays the
installed file tree into a root directory. This task packs that tree into a Debian package for
Ubuntu 24.04 and newer and current Debian. The rpm and the CI jobs are other tasks.

## What to build

**`app/packaging/linux/build-deb.sh`** (new, executable, `#!/usr/bin/env bash`, SPDX line and
`# Copyright (C) 2026 Subspace Systems`, `set -euo pipefail`; style as `release.sh`).

```
build-deb.sh --version X.Y.Z --binary PATH --out DIR [--guide DIR]
```

- `--version`, `--binary` and `--out` are required. A missing option, a missing option value or
  an unknown option: usage on stderr, exit 2. `--version` must be digits and dots (`X.Y.Z`),
  else exit 2. `--binary` must be an existing file and `--guide` (when given) an existing
  directory, else a message naming the path on stderr and exit 1. `--out` is created if
  missing. Nothing is written to `--out` on any error. Without `dpkg-deb`: message on stderr,
  exit 1.
- Works from any cwd; paths may be relative (make them absolute before changing directory).
- Make a temp root (`mktemp -d`, removed on exit with a `trap`), run
  `stage.sh ROOT --binary PATH --version V [--guide DIR]` from the same folder as the script,
  then add `ROOT/DEBIAN/` and run
  `dpkg-deb --root-owner-group -Zxz --build ROOT OUT/drydock_<version>_amd64.deb`.
  Print the output path as the last line on stdout. The file is the only thing left in `--out`.
- Modes: every directory 0755, `postinst`/`postrm` 0755, `control` 0644. Set them explicitly
  (a caller's umask must not change the package).

### DEBIAN/control

```
Package: drydock
Version: <version>
Architecture: amd64
Section: graphics
Priority: optional
Maintainer: Subspace Systems <support@subspacesystems.com>
Homepage: https://github.com/subspacesystems/drydock
Installed-Size: <KiB of ROOT/usr, `du -sk`, at least 1>
Depends: <see below>
Recommends: mesa-vulkan-drivers
Description: 3D modeling for woodworking, 3D printing and design
 Drydock is a free 3D modeler for drawing, push-pull modelling and
 exporting to 3D printers. It runs on Windows, macOS and Linux.
```

(A long description needs every continuation line to start with one space; no blank lines.)

**Depends** is a single line:

1. If `dpkg-shlibdeps` exists, run it on the staged binary to get the shared-library
   packages: it insists on a `debian/control` in the current directory, so make a throwaway
   `debian/control` (a `Source:`/`Package:` stanza) in a second temp dir, run it there with
   `-O -e<binary>`, and take the `shlibs:Depends=` value. Ignore its failure and any warnings
   (stderr to nowhere); an empty or failed result means "not available".
2. Otherwise (or when that gave nothing) use the fixed list
   `libc6 (>= 2.35), libx11-6, libxcb1, libxkbcommon0, libwayland-client0, libfontconfig1`.
3. Always append the libraries the program loads at run time, which `dpkg-shlibdeps` cannot
   see: `libvulkan1 | libgl1`. (wgpu opens Vulkan, or GL as a fallback, with dlopen.)

### postinst and postrm

Both are POSIX `sh` (`#!/bin/sh`, `set -e`), end with `exit 0`, and are the same shape:

- `postinst`: only for `configure`: if `command -v update-desktop-database` succeeds, run
  `update-desktop-database -q /usr/share/applications || true`; if `command -v gtk-update-icon-cache`
  succeeds, run `gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true`.
- `postrm`: the same two commands, only for `remove` and `purge`.
- Every other argument (`upgrade`, `abort-*`, ...) does nothing and exits 0. Neither script
  fails when the tools are absent or fail.

## Tests (frozen): `app/crates/drydock/tests/linux_deb.rs`

Skip (return with a printed message) when `dpkg-deb` is not on `PATH`. They run the script with
the real `drydock` test binary and a fixture guide, and check the result with `dpkg-deb -f`,
`-I`, `-c` and `-e`: the file name, every control field, the file list (the staged tree plus
nothing else, all owned `root/root`), the maintainer scripts (parse with `sh -n`; run with an
empty `PATH` and with fake tools that log their arguments), and the error cases and exit codes.
Read the test; make it pass without editing it.

## Where to look

`app/packaging/linux/stage.sh` (from `m16-linux-layout`; its usage and error exits);
`app/packaging/release.sh` (`script_dir`, `usage`, `absolute_path`, the argument loop);
`app/crates/drydock/tests/linux_stage.rs` (`script`, `temp_dir`, `fixture_guide` helpers, written
the same way); `.github/workflows/release.yml` job `linux` (how the guide and binary are built;
not changed here). `man dpkg-deb`, `man dpkg-shlibdeps` and `deb-control(5)` for the formats.
