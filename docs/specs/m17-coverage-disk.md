# m17-coverage-disk: the coverage job fits on a GitHub runner's disk

The `Coverage` workflow dies part way through its `coverage` step with "No space left on device".
The runner itself stops, so there is no report, no artifact and no annotation. The job must build
less and have more room.

The only file to change is `.github/workflows/coverage.yml`. `app/packaging/coverage.sh` stays as
it is, including `--failure-mode all`.

## Build less

- Add to the workflow-level `env:`, written exactly like this: `CARGO_PROFILE_DEV_DEBUG: "0"`
  (source-based coverage needs no debuginfo) and `CARGO_INCREMENTAL: "0"`.
- Set each only there. The test profile takes `debug` from the dev profile, so add no
  `CARGO_PROFILE_TEST_*` variable and no `[profile.test]` in `app/Cargo.toml`.
- Remove the `Swatinem/rust-cache` step. Restoring and saving the cache costs disk, and a weekly
  job gains little from it. The job then uses only GitHub's own `actions/*`.

## Make room

A step named `Free disk space`, right after the checkout, removes these preinstalled SDKs, which
the job does not use, with one plain `sudo rm -rf` (no third-party action):

- `/usr/share/dotnet`
- `/usr/local/lib/android`
- `/opt/ghc`
- `/usr/local/share/boost`
- `/opt/hostedtoolcache/CodeQL`

The script names no other absolute path (the test reads every word that starts with `/`).

## Show the disk

- `Disk before coverage`, the step just before `coverage`: `df -h`.
- `Disk after coverage`, the step just after `coverage`, with `if: ${{ !cancelled() }}`: `df -h`,
  then exactly one `::notice::` line holding the last line of `df -h /`. The job's log needs a
  login and its annotations don't, so this shows how much room was left.

## Unchanged

The step names `coverage` and `Coverage summary`, what those two steps do (the log in
`$RUNNER_TEMP`, the one `::error::` annotation without a report), the upload, the triggers, and
actions pinned to commit hashes.

## Tests

`app/crates/drydock/tests/coverage_script.rs`: `run-tests -p drydock --test coverage_script`.
The push that changes the workflow starts a real run; nothing here needs to run it.

## Where to look

In `app/crates/drydock/tests/coverage_script.rs`: `workflow`, `step_script` (a step is found by
its `- name:` line and its `run`), `Steps`, `step_heads`, `step_at`.
