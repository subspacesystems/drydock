# m18-mac-sign: the Release workflow signs and verifies the Mac app and `.dmg`

A new job in the Release workflow builds the universal `.dmg` on a Mac, signs `Drydock.app` and
the image with the project's Developer ID certificate, verifies both signatures and keeps the
image as a run artifact.

Not in this task: notarizing, stapling, adding the `.dmg` to the release or `SHA256SUMS`, update
settings (`DRYDOCK_UPDATE_*`) in the Mac build, the macOS workflow (`macos.yml`, which stays
without secrets and signing).

All scripts are bash with `set -euo pipefail`, run on a Mac's bash 3.2 and BSD tools, work with
spaces in every path, and never use `set -x` or print a password or the certificate.

## `app/packaging/macos/dmg.sh`

New optional environment variable `DRYDOCK_MAC_SIGN_COMMAND`: a program (a path, not a shell
line). Unset or empty, nothing changes. Set, it is run with one argument, twice:

1. the staged `Drydock.app`, after `bundle.sh` and before `hdiutil create`;
2. the finished image (already under its final file name), before it is moved into `DEST`.

If it fails, `dmg.sh` fails and nothing appears in `DEST`. The last line on stdout stays the
image's path. Mention the variable in the usage text.

## `app/packaging/macos/sign.sh` (new; a skeleton exists)

    sign.sh PATH

Signs one `.app` folder or one `.dmg` file and verifies the result. It is what
`DRYDOCK_MAC_SIGN_COMMAND` points at. Needs `DRYDOCK_SIGN_IDENTITY`, `DRYDOCK_SIGN_KEYCHAIN`
and `APPLE_TEAM_ID`.

`-h` / `--help` prints a usage text starting `Usage: sign.sh PATH`, exit 0. No argument, an empty
one, a second one, or a name ending in neither `.app` nor `.dmg`: exit 2. A missing variable
(named on stderr), or a `.app` that is not a folder, or a `.dmg` that is not a file: exit 1. All
of this before `codesign` runs.

1. Sign: `codesign --force [--options runtime] --timestamp --keychain <keychain> --sign <identity>
   <path>`. `--options runtime` (hardened runtime) for the `.app` only. No entitlements, and no
   `--deep` when signing.
2. Verify: `codesign --verify --strict --verbose=2 <path>` (for the `.app` also `--deep`).
3. Read back: `codesign --display --verbose=4 <path>` (it writes to stderr). Require all of:
   - a line exactly `TeamIdentifier=<APPLE_TEAM_ID>`;
   - a line starting `Authority=Developer ID Application:`;
   - a line starting `Timestamp=` (a signature without a secure timestamp has `Signed Time=`);
   - for the `.app`, a `flags=` value whose parenthesised list includes `runtime`, as in
     `flags=0x10000(runtime)`.

Any failure: exit 1, saying on stderr what was wrong (`TeamIdentifier`, `Authority`,
`timestamp` or `hardened runtime`).

## `app/packaging/macos/signed-dmg.sh` (new; a skeleton exists)

    signed-dmg.sh DEST [dmg.sh options]

Puts the certificate in a temporary keychain, runs `dmg.sh` with signing on, and removes the
keychain. Needs `MACOS_CERT_P12` (the `.p12` in base64, possibly wrapped over lines),
`MACOS_CERT_PASSWORD` and `APPLE_TEAM_ID`; a missing or empty one is named on stderr, exit 1,
before `security` runs. `-h` / `--help`: usage starting `Usage: signed-dmg.sh DEST`, exit 0.
Other arguments go to `dmg.sh` unchanged.

1. A private work folder (`mktemp -d "${TMPDIR:-/tmp}/drydock-sign.XXXXXX"`, `umask 077` for the
   certificate file). Remember the user's keychain search list
   (`security list-keychains -d user` prints one quoted path per line, indented).
2. `security create-keychain` (a random password made at run time), `set-keychain-settings -lut
   21600`, `unlock-keychain`. The keychain file is inside the work folder.
3. Decode the certificate (`base64 --decode`) into the work folder, then
   `security import <p12> -k <keychain> -P <password> -T /usr/bin/codesign`, and delete the
   decoded file right after.
4. `security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k <keychain password>
   <keychain>` (otherwise `codesign` waits for a dialog).
5. `security list-keychains -d user -s <keychain> <the earlier list...>`.
6. `security find-identity -v -p codesigning <keychain>`. Lines look like
   `  1) <40 hex> "Developer ID Application: Name (TEAMID)"`. Take the hash of the first line
   that is a `Developer ID Application` identity of `APPLE_TEAM_ID`. None: exit 1, the message
   containing `Developer ID Application`.
7. Unset `MACOS_CERT_P12` and `MACOS_CERT_PASSWORD` (no later program needs them), export
   `DRYDOCK_SIGN_IDENTITY` (the hash), `DRYDOCK_SIGN_KEYCHAIN`, `APPLE_TEAM_ID` and
   `DRYDOCK_MAC_SIGN_COMMAND` (the `sign.sh` next to this script), and run the `dmg.sh` next to
   this script.

On every exit once it has been created: restore the earlier search list,
`security delete-keychain <keychain>`, remove the work folder. The exit status stays the one of
whatever failed. `dmg.sh` must therefore be run as a child, not with `exec`.

## `.github/workflows/release.yml`

A new job `mac`, placed before `draft`:

- `needs: check`, `if: needs.check.outputs.skip != 'true'`, `runs-on: macos-15`,
  `timeout-minutes: 90`, `environment: release`, `permissions: contents: read`;
- job `env`: `VERSION` and `DRYDOCK_VERSION`, both `${{ needs.check.outputs.version }}`.

Steps:

1. checkout (the pinned SHA), toolchain with `rustup target add aarch64-apple-darwin
   x86_64-apple-darwin`, `cargo fetch --locked`. No build cache in this workflow.
2. Build: export `DRYDOCK_GIT_HASH` as the `linux` job does; build the guide
   (`cargo run --release --locked -p drydock-guide -- "$GITHUB_WORKSPACE/docs/guide"
   "$RUNNER_TEMP/guide"`) and `cargo build --release --locked -p drydock --target <target>` for
   both targets. This step sees no secrets.
3. Sign: the only step whose `env` holds `MACOS_CERT_P12`, `MACOS_CERT_PASSWORD` and
   `APPLE_TEAM_ID` (each `${{ secrets.<same name> }}`):
   `packaging/macos/signed-dmg.sh "$RUNNER_TEMP/dmg" --guide "$RUNNER_TEMP/guide"`.
4. `packaging/macos/check-dmg.sh "$RUNNER_TEMP/dmg/"*.dmg` (from `m18-mac-ci-dmg`; it also
   shows the signed program still starts).
5. `upload-artifact` (the pinned SHA): `name: mac`, `path: ${{ runner.temp }}/dmg/*.dmg`,
   `if-no-files-found: error`.
6. Last, `if: failure()`: the last lines of `$RUNNER_TEMP/dmg.log` as one `::error title=dmg::`
   annotation, as the `dmg` job in `macos.yml` does. Steps 2 to 4 start with `set -o pipefail`
   and pipe `2>&1 | tee -a "$RUNNER_TEMP/dmg.log"`.

No `continue-on-error`. **`draft` does not change and does not list `mac` in `needs`**: a Mac
failure must not hold back the Windows and Linux files. Update the header comment (the Mac job,
its three secrets, not yet part of the release). The existing workflow tests
(`linux_pkg_ci.rs`) still apply: pinned actions, even indentation, no comment that names another
job's runner image.

## `docs/releasing.md`

A short subsection under "Code signing": the `mac` job signs with the Developer ID certificate
from the `release` environment's secrets (the three names, and what each holds: no values), the
signed `.dmg` is downloaded from the run page as artifact `mac`, it is not yet notarized so
Gatekeeper still warns, and a failure of this job leaves the draft release as it is. The README
does not change.

## Tests

`tests/mac_sign.rs` (stand-ins for `security`, `codesign`, `lipo`, `hdiutil`; the workflow as
text). Run with `run-tests -p drydock --test it t_mac_`. Do not edit the tests or `tests/it.rs`.
The real certificate is first used by the next tagged draft release.

## Where to look

- `app/packaging/macos/dmg.sh`: argument loop, `cleanup`, where `bundle.sh` and `hdiutil` run.
- `.github/workflows/release.yml`: jobs `check`, `windows` (environment), `linux` (build,
  guide, upload), `draft`.
- `.github/workflows/macos.yml`: job `dmg`, its build and annotation steps.
- `mac_sign.rs`: `Rig`, `SECURITY`, `CODESIGN`, `job`, `sign_step`.
