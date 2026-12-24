# m17-coverage-report: line coverage per file

So tests go where coverage is lowest: a script that runs the workspace tests under
`cargo llvm-cov` and lists every source file's line coverage, lowest first, and a GitHub Actions
workflow that runs it and uploads the result. No coverage threshold: nothing fails for being low.

No new Cargo dependency. `cargo-llvm-cov` (MIT/Apache-2.0) is a tool the workflow installs. You
don't need it to do this task: the tests use a stand-in `cargo`.

**This task does add CI.** It is the one exception to the "never edit CI" worker rule: create
`.github/workflows/coverage.yml`. Don't touch the other workflows.

## 1. `app/packaging/coverage.sh` (new, executable)

Lines 1 to 3: `#!/usr/bin/env bash`, the SPDX line, the copyright line. `set -euo pipefail`. It
must work with bash 3.2 and BSD tools (the tests also run on macOS): use `awk`, `sort` and `cut`,
with `LC_ALL=C`; no `jq`, Python or GNU-only flags.

Usage: `coverage.sh [--out DIR]`. Anything else (an unknown argument, `--out` without a value)
prints usage and exits 2 before running cargo. The default `DIR` is `app/target/coverage`; a
relative `DIR` is relative to the caller's directory.

`app` is found from the script's own location (physical path, `pwd -P`); every cargo call runs
there. `cargo=${CARGO:-cargo}`.

Steps:

1. Create `DIR` and remove any old `DIR/lcov.info` and `DIR/report.txt`.
2. `cargo llvm-cov clean --workspace`
3. `cargo llvm-cov --no-report --workspace --no-fail-fast`. If it fails, remember the status and
   carry on, so there is still a report.
4. `cargo llvm-cov report --lcov --output-path DIR/lcov.info --ignore-filename-regex /vendor/`
   (`DIR` absolute; arguments in exactly this order). A failure of step 2 or 4 exits with that
   status.
5. From `lcov.info`, write `DIR/report.txt` and print the same text to stdout.
6. Exit with step 3's status.

In the LCOV file each source file is a record: `SF:<absolute path>`, ..., `LF:<instrumented
lines>`, `LH:<lines hit>`, `end_of_record`.

`report.txt` has one line per file: percentage with one decimal and `%`, then `hit/instrumented`,
then the path relative to `app/`, separated by spaces (pad as you like), for example
`  9.1%          1/11  crates/a/src/tenth.rs`.

- Sorted by the exact share covered, lowest first (not by the rounded text); equal shares by path.
- Left out: files with no instrumented lines, and files under `app/vendor/`.
- The last line is the same three columns for all listed files together, with `TOTAL` as the path.
- No listed file at all: print a message to stderr, write no `report.txt`, exit 1.

## 2. `.github/workflows/coverage.yml` (new)

A workflow of its own, so pull requests don't pay for a second build. Model it on the `linux`
job in `ci.yml`.

- `on:` `workflow_dispatch`; a weekly `schedule`; and `push` with `branches: [main]` and `paths:`
  limited to `.github/workflows/coverage.yml` and `app/packaging/coverage.sh`. No `pull_request`.
  Put `on:` before `permissions:`.
- `permissions: contents: read`, a `concurrency` group, `defaults.run.working-directory: app`,
  one job on `ubuntu-24.04` with a timeout of 120 minutes.
- Steps: checkout; the same system packages, lavapipe environment and toolchain step as `ci.yml`
  (the Windows cross tools and target aren't needed); `rustup component add llvm-tools-preview`;
  `Swatinem/rust-cache` with `workspaces: app`;
  `cargo install --locked cargo-llvm-cov --version "$CARGO_LLVM_COV_VERSION"` (set it in
  workflow `env`, `"0.9.4"`; skip the install if that version is already there, as `ci.yml` does
  for cargo-deny); `cargo fetch --locked`; then run `packaging/coverage.sh` under
  `xvfb-run -a -s "-screen 0 1280x800x24"` with `DRYDOCK_GUI_TESTS: "1"`.
- Upload `app/target/coverage/` with `actions/upload-artifact`, `if: ${{ !cancelled() }}`, so a
  failing test still leaves the report.
- Also add `report.txt` to the run's summary page (`$GITHUB_STEP_SUMMARY`), in a code block,
  when the file exists.
- Every `uses:` pinned to a full commit hash with a version comment: copy the checkout and cache
  pins from `ci.yml`; upload-artifact is
  `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2`.

## 3. `CONTRIBUTING.md`

Under "Tests", one or two sentences: `packaging/coverage.sh` (needs `cargo-llvm-cov` and the
`llvm-tools-preview` component) lists line coverage per file in `target/coverage/report.txt`.

## Tests (frozen): `app/crates/drydock/tests/coverage_script.rs`

Run with `run-tests -p drydock --test coverage_script`.

## Where to look

- `.github/workflows/ci.yml`: job `linux` (packages, lavapipe, toolchain, cargo-deny install).
- `app/packaging/macos/ci-test.sh`: script style (`script_dir`, `cargo=${CARGO:-cargo}`).
- `CONTRIBUTING.md`: section "Tests".
- `app/crates/drydock/tests/coverage_script.rs`: `Rig`, `CARGO_STUB`, `rows`.
