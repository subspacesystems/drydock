# m16-pkg-ci: release builds the deb and rpm; install tests in distro containers

Milestone M16 (Linux packages, issue #64). `build-deb.sh` (`m16-deb`) and `build-rpm.sh`
(`m16-rpm`) exist; this task runs them in the release workflow and proves the packages install,
start and remove cleanly on the target distributions. Containers cannot run in the oracle, so the
frozen test only reads the workflow and checks the script's argument handling; the real run is
the workflow itself (and `install-test.sh --image` locally with docker).

## What to build

### 1. `app/packaging/linux/install-test.sh` (new, executable)

`#!/usr/bin/env bash`, SPDX line and `# Copyright (C) 2026 Subspace Systems`, `set -euo pipefail`,
style as `stage.sh`.

```
install-test.sh --package FILE --version X.Y.Z --image IMAGE     # runs docker, see below
install-test.sh --package FILE --version X.Y.Z --inside          # the test itself (as root)
```

- `--package`, `--version` and exactly one of `--image` / `--inside` are required. A missing
  option, a missing value, an unknown option, both modes, or neither: usage on stderr, exit 2.
  `--version` is digits and dots, else exit 2. Without a mode the script must never touch
  the machine it runs on (it installs software; only `--inside` does that).
- `--package` must be an existing file ending in `.deb` or `.rpm`, else a message naming it on
  stderr and exit 1. Checked before docker is looked for. All of this is checked before
  anything else happens.
- **`--image IMAGE`**: needs `docker` (else message, exit 1). Runs
  `docker run --rm -v <dir of package>:/pkg:ro -v <this script>:/install-test.sh:ro IMAGE
  bash /install-test.sh --inside --package /pkg/<file> --version V` (absolute paths; any cwd
  works). Its exit status is the script's. (Some minimal images lack `bash`: the container
  command is `sh -c` that installs bash first with `apt-get`/`dnf` when `command -v bash`
  fails; the listed images all have it, so keep this to one line or leave it out.)
- **`--inside`**: must run as root (`id -u` is 0), else exit 1. Steps, each printing one line
  `== <step>` first, stopping at the first failure (`set -e`, exit non-zero):
  1. `install`: for `.deb`: copy the file to `/tmp`, `apt-get update`, then
     `DEBIAN_FRONTEND=noninteractive apt-get install -y /tmp/<file>` (not `dpkg -i` alone, so
     dependencies resolve). For `.rpm`: `dnf install -y FILE`; when `dnf` is missing but
     `zypper` is there, `zypper --non-interactive install --allow-unsigned-rpm FILE`.
  2. `run`: `drydock --version` (from `PATH`, so `/usr/bin/drydock`) exits 0 and its output
     contains the version given.
  3. `files`: these exist and are non-empty: `/usr/bin/drydock` (executable),
     `/usr/share/applications/com.subspacesystems.Drydock.desktop` (contains an `Exec=` line),
     `/usr/share/icons/hicolor/{48x48,128x128,256x256}/apps/com.subspacesystems.Drydock.png`,
     `/usr/share/doc/drydock/LICENSE`, `/usr/share/doc/drydock/guide/index.html`.
  4. `remove`: `apt-get remove -y drydock` (deb) or `dnf remove -y drydock` (zypper:
     `zypper --non-interactive remove drydock`).
  5. `gone`: every path from step 3 no longer exists, nor does `/usr/share/doc/drydock`
     (a message naming each leftover; non-zero exit).
  Last line on success: `install test passed: <file> in <PRETTY_NAME from /etc/os-release>`.

### 2. `.github/workflows/release.yml`

Edit the existing workflow (keep `check`, `windows`, `linux` as they are; every `uses:` is
pinned to a full commit hash with a version comment, as now; reuse the hashes already in the file):

- New job **`packages`**: `needs: check`, same `if: needs.check.outputs.skip != 'true'`,
  `runs-on: ubuntu-24.04` (a clean runner; the deb's dependencies are derived from this
  binary), `timeout-minutes: 60`, `env` `VERSION` and `DRYDOCK_VERSION` from `check`. Steps:
  checkout; system packages (`apt-get install` of the build libraries the `linux` job
  installs, plus `rpm` and `dpkg-dev`); the Rust toolchain; build the release binary and the
  guide (`cargo build --release --locked -p drydock`, then the guide tool, exactly as the
  `linux` job does, with `DRYDOCK_GIT_HASH`); run
  `packaging/linux/build-deb.sh --version "$VERSION" --binary target/release/drydock --guide <guide dir> --out "$RUNNER_TEMP/pkg"`
  and `packaging/linux/build-rpm.sh` with the same options; upload artifact `packages` holding
  both files (`if-no-files-found: error`).
- New job **`install-test`**: `needs: [check, packages]`, `runs-on: ubuntu-24.04`,
  `timeout-minutes: 30`, `strategy: fail-fast: false` and a `matrix` with the images
  `ubuntu:24.04`, `debian:stable`, `fedora:latest` and `fedora:<N-1>` (the numbered release
  before latest; a comment says to bump it when Fedora releases; at the time of writing latest
  is 45, so `fedora:44`). Steps: checkout; download artifact `packages`; run
  `packaging/linux/install-test.sh --image ${{ matrix.image }} --package <the deb for the
  Debian-family images, the rpm for fedora> --version "$VERSION"` (choose with a matrix field
  `kind: deb|rpm`, or a shell `case` on the image name; the `.rpm` file name is
  `drydock-<V>-1.x86_64.rpm`, so use a glob and fail if it matches nothing). openSUSE is not
  added (an extra image needs a signing-free install path we have not tried).
- Job **`draft`**: `needs` also lists `packages` and `install-test`, so a package that does not
  install never gets a draft; it downloads the `packages` artifact with the others; its
  `SHA256SUMS` also lists the `.deb` and the `.rpm`; `gh release create` attaches both and the
  release notes mention them in one sentence ("Linux: ... or install the .deb / .rpm").
  Other files and lines stay as they are. (The packages are not signed in this milestone.)
- The header comment of the file mentions the packages in one line.

## Tests (frozen): `app/crates/drydock/tests/linux_pkg_ci.rs`

Reads `.github/workflows/release.yml` and the script; no containers, no docker. Checks the
file is plain YAML-shaped (no tabs, two-space indent), the three jobs above and their
`needs`, runner and script references, the matrix images, hash-pinned actions, the draft job's
changes, the script's syntax (`bash -n`), mode, header and its argument handling (exit 2 and
exit 1 cases, and that no mode never touches the machine). Read the test; make it pass
without editing it. Run `install-test.sh --image ubuntu:24.04 ...` yourself if docker exists
where you work (it does not in the oracle; do not require it).

## Where to look

- `.github/workflows/release.yml`: jobs `linux` (build steps to copy), `draft` (SHA256SUMS,
  `gh release create`), `check` (outputs).
- `app/packaging/linux/stage.sh` (script style, usage/option loop) and the `m16-deb` and
  `m16-rpm` specs in `docs/specs/` (the options of `build-deb.sh` and `build-rpm.sh`, the
  package file names).
- `app/packaging/release.sh`: `absolute_path` helper and usage style.
- `app/crates/drydock/tests/linux_pkg_ci.rs`: `workflow`, `job`, `script`, `run_script`.
