# m18-mac-ci-schedule: run macOS CI less often, and retry when there was no runner

GitHub is short of macOS runners: a job that gets none within 15 minutes is cancelled and its run
fails. Ask for fewer Macs, and ask again when we got none.

## `.github/workflows/macos.yml`: fewer runs

- `push` to `main` only when `app/packaging/macos/**` or `.github/workflows/macos.yml` changed
  (`paths:`, those two entries in that order), plus `workflow_dispatch`.
- No `schedule`, and no "did anything change" check or new job `if:` here: a run whose Mac job was
  skipped ends as a success and would read as macOS being green.
- Update the header comment: when it runs, that `macos-retry.yml` starts it otherwise, and how to
  start it by hand. Change nothing else in this file.

## New `.github/workflows/macos-retry.yml`

- `schedule` every 30 minutes (`*/30 * * * *`, or `7,37 * * * *` to avoid the busy minutes), and
  `workflow_dispatch`.
- Top-level `permissions`: exactly `actions: write`, `contents: read`, `checks: read`.
- A top-level `concurrency` group of its own with `cancel-in-progress: false`.
- One job on `ubuntu-latest` with a short `timeout-minutes`: checkout (the same pin as `ci.yml`),
  then `python3 -I app/packaging/macos/ci-retry.py` with `GH_TOKEN: ${{ github.token }}`.
- A header comment saying what it does and why it is a separate workflow.

## New `app/packaging/macos/ci-retry.py`

Python 3, standard library only, SPDX and copyright lines. It reads `GITHUB_REPOSITORY`
(`owner/name`, set by Actions) and talks to GitHub only through `gh`, found on `PATH`. The tests
stand in for `gh`, so use exactly these calls (no `--jq`, no other flags), with `R` =
`repos/<GITHUB_REPOSITORY>`:

| Call | Answer |
| --- | --- |
| `gh api R/commits/main` | `sha` |
| `gh api R/actions/workflows/macos.yml/runs?branch=main&per_page=20` | `workflow_runs`, newest first: `id`, `head_sha`, `status`, `conclusion`, `run_attempt`, `run_started_at` |
| `gh api R/actions/runs/<run id>/jobs?filter=latest&per_page=100` | `jobs`: `id`, `conclusion`, `steps[].conclusion` |
| `gh api R/check-runs/<job id>/annotations` | a list: `message` |
| `gh api --method POST R/actions/runs/<run id>/rerun` | |
| `gh api --method POST R/actions/workflows/macos.yml/dispatches -f ref=main` | |

Pass each path as one argument (no shell).

It prints exactly one line on stdout and then does what the line says. First match wins:

1. Any listed run has a `status` other than `completed`: `nothing: <reason>`.
2. The newest run's `head_sha` is main's `sha`:
   - `rerun: <reason>` and re-run it, when all of these hold: its conclusion is `failure` or
     `cancelled`; `run_attempt` is below 5; and **every** job that did not end `success` or
     `skipped` got no runner, with at least one such job.
   - otherwise `nothing: <reason>`.
3. No listed run has main's `sha`, and there is no run at all or the newest run's `run_started_at`
   is more than 6 hours ago: `dispatch: <reason>` and start `macos.yml`.
4. Otherwise `nothing: <reason>`.

A job **got no runner** when none of its steps concluded `failure` and one of its annotation
messages contains `was not acquired by Runner` or `lost communication with the server`. A cancel by
hand has neither, so it is never retried.

The whole run is re-run (`/rerun`), not `/rerun-failed-jobs`: `macos.yml` has one job, and this
works for a cancelled run too.

"Now" is the clock in UTC, or `RETRY_NOW` (`2026-12-28T12:00:00Z`) when that is set. If any `gh`
call fails, exit non-zero; a failed read must not lead to a POST.

## Docs

`docs/releasing.md`, the paragraph about the macOS job: it runs on pushes to `main` that change
the Mac packaging or `macos.yml`; otherwise `macos-retry.yml` starts it about every 6 hours if
main's current commit has not been run, and re-runs a run that got no runner, up to 5 attempts in
total. Say how to start one by hand: `gh workflow run macos.yml`, or "Run workflow" on the Actions
tab. Keep the rest of the file.

## Tests

In the spec commit: `tests/mac_ci_retry.rs` (module of `it`) with its stand-in
`tests/fixtures/mac_ci_retry/gh`, and the new trigger test in `tests/macos_workflow.rs`.

    run-tests -p drydock --test it t_mac_ci_retry::
    run-tests -p drydock --test it t_macos_workflow::

## Where to look

- `.github/workflows/macos.yml` (`on:` and the header comment), `.github/workflows/ci.yml`
  (checkout pin), `docs/releasing.md` (`## CI`).
- `app/crates/drydock/tests/mac_ci_retry.rs`: `Api::jobs`, `Api::decide`, `no_runner` (the shape
  of the API answers).
