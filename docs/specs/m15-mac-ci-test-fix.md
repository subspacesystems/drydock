# m15-mac-ci-test-fix: make the macOS job's tests pass

The macOS job (`.github/workflows/macos.yml`) failed at its test step on main: nine `-p drydock`
test targets (mac_shortcuts, macos_workflow, menus_fit, menus_items, popup_order, publish_script,
recent, release_script, version_everywhere). The log had no panic messages. Reading the code found
these causes; they are fixed in two places.

## Already done in this task's commit (frozen tests; don't edit)

- `recent.rs`: the two tests of the Linux config layout now run on Linux only.
- `mac_shortcuts.rs`, `menus_items.rs`, `menus_fit.rs`: the menu harnesses pin the OS (Linux), or
  skip the "machine default" case on a Mac, so they no longer see ⌘ labels or the Mac row bounds.
- `popup_order.rs`: the "no Wayland, closes in one frame" test returns where pop-up windows aren't
  supported (macOS keeps menus in the window).
- `publish_script.rs`, `release_script.rs`: their test helpers use `stat -f %Lp` and `shasum -a 256`
  where GNU tools are missing.
- `mac_scripts.rs` (new): the acceptance tests for your part below.

## Your part

macOS has BSD tools and bash 3.2, so make the scripts work with both them and GNU/Linux. Don't weaken
the tests, don't change behaviour on Linux.

1. `packaging/release.sh`, `packaging/publish.sh`: no `realpath` at all. Add a small function that
   makes a path absolute without resolving symlinks and without requiring it to exist (its parent
   may not exist yet either for `--out`: create nothing; join with `$PWD` when the path is relative
   and collapse nothing else). The three uses are `sign_command`, `out` and `docs_guide`
   (`app_dir/../docs/guide` may stay as written, or go through `cd .. && pwd` when it exists).
   Output paths in messages must stay as they are today on Linux (the tests compare them).
2. `release.sh` and `sign-github-release.sh`: checksum with `sha256sum` when it exists, else
   `shasum -a 256` (same output format, `-c` works the same). Put the choice in a function or variable.
3. `packaging/macos/ci-test.sh`: bash 3.2 treats `"${x[@]}"` of an empty array as unbound under
   `set -u`. Expand every array that can be empty as `${x[@]+"${x[@]}"}` (including `entries`,
   `seen_targets`, `collisions`), keeping the behaviour and the existing `macos_workflow` tests green.
4. `ci-test.sh` readable failures: keep the cargo output going to stdout as now, and keep a copy
   (a temp file removed on exit; `mktemp` without options that BSD lacks). When the final status is
   non-zero, finish by printing a "Failed tests" section: each `panicked at` line with the message
   lines after it (up to 8, until a blank line or a `note:` line), each message once, at most 10,
   plus the `error:` summary lines naming the failed targets. It must be the last output (the
   thread log keeps only the tail), and a passing run prints no such section. Keep the exit status.
5. `.github/workflows/macos.yml`, step "Failed tests as annotations": keep the `::error` annotations
   and also print the same panic blocks to the log with `grep -A8 'panicked at'` (no `-P`, no GNU-only
   options), so the log tail has them too.

Run `cargo test -p drydock --test mac_scripts --test release_script --test publish_script
--test version_everywhere --test macos_workflow` on Linux; all must pass. Watch for `sed -i`, `date -d`,
`readlink -f`, `grep -P` and `mapfile` in anything you touch: macOS has none of them in the GNU form.

## Where to look

- `packaging/release.sh` (`sign_command=`, `out=`, `docs_guide=`, the `SHA256SUMS` line),
  `packaging/publish.sh` (`out=$(realpath -m ...)`), `packaging/sign-github-release.sh` (`sha256sum -c`).
- `packaging/macos/ci-test.sh` (`entries`, `seen_targets`, `collisions`, `run_step`, `first_status`),
  `.github/workflows/macos.yml` (step "Failed tests as annotations").
- Tests: `tests/mac_scripts.rs` (`code`, `run_ci_test`, `PANICKING_CARGO`), `tests/macos_workflow.rs`
  (`Rig`, `CARGO_STUB`), `tests/release_script.rs` (`Rig::run`, `check_sums`), `tests/publish_script.rs`.
