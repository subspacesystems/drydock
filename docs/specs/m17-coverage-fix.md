# m17-coverage-fix: the coverage report survives a cut-short profile

The first run of the Coverage workflow failed and left `target/coverage/` empty. The window tests
kill the program, which can leave a cut-short `.profraw` file. By default one such file makes the
merge fail ("invalid instrumentation profile data", "no profile can be merged"), so
`cargo llvm-cov report` exits 1 and writes nothing. With `--failure-mode all` the merge fails only
when every profile is bad; bad ones are warned about and skipped.

**This task edits CI.** It is an exception to the "never edit CI" worker rule, for
`.github/workflows/coverage.yml` only. Don't touch the other workflows.

## 1. `app/packaging/coverage.sh`

The report call becomes exactly (this replaces step 4's call in
`docs/specs/m17-coverage-report.md`):

`cargo llvm-cov report --failure-mode all --lcov --output-path DIR/lcov.info --ignore-filename-regex /vendor/`

Add a short comment above it saying why. Everything else stays: a report failure still exits with
its status and leaves no stale report; a failing test run still reports and keeps its status.

## 2. `.github/workflows/coverage.yml`: show a failure without a login

A run's log needs a login; its annotations don't.

Step `coverage` (keep its name, `env` and the `xvfb-run` command): use a `run: |` block that

- starts with `set -o pipefail`,
- runs the command with `2>&1 | tee "$RUNNER_TEMP/coverage.log"` (outside `target/coverage`, so
  it isn't uploaded),
- so the step still exits with the script's status.

Step `Coverage summary` (keep its name and `if: ${{ !cancelled() }}`):

- When `target/coverage/report.txt` exists: add it to `$GITHUB_STEP_SUMMARY` as now, and print
  no `::error` annotation.
- When it doesn't: print **one** `::error::MESSAGE` line to stdout and exit 0. `MESSAGE` holds the
  last 20 lines of the log. A workflow command is a single line, so: remove ANSI colour codes
  (the workflow sets `CARGO_TERM_COLOR: always`), write every `%` as `%25` (first), remove
  carriage returns, and join the lines with `%0A`.
- When there is no log either (an earlier step failed): still print one `::error::` line saying
  there is no coverage output, and exit 0.

Use only bash, `sed`, `awk` and `tail`, with no GNU-only flags or escapes (the tests run the step
scripts on macOS too; write the escape character as bash `$'\033'`). Don't use `${{ }}` inside
either `run` script.

## Tests (frozen): `app/crates/drydock/tests/coverage_script.rs`

Run with `run-tests -p drydock --test coverage_script`. The new tests take the two steps' `run`
scripts out of the workflow and run them with a stand-in `xvfb-run`, the way the runner does
(`bash -e`).

## Where to look

- `app/packaging/coverage.sh`: the `llvm-cov report` call.
- `.github/workflows/coverage.yml`: steps `coverage` and `Coverage summary`.
- `app/crates/drydock/tests/coverage_script.rs`: `cleans_tests_then_reports_the_workspace_without_vendor`,
  `workflow`, `step_script`, `Steps`.
