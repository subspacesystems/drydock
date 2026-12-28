# m18-mac-ci-one-job: one Mac job for the tests, the screenshots and the `.dmg`

GitHub is short of macOS runners, and each push asks for three. `.github/workflows/macos.yml` gets
one job that does the work of all three, and `.github/workflows/macos-screenshots.yml` is deleted.

## What to change

- `.github/workflows/macos.yml`: merge the steps of the `dmg` job into the `macos` job and add the
  screenshot steps. One job, key `macos`, `runs-on: macos-15`, `timeout-minutes: 150`. Set up once
  (checkout, toolchain with both `rustup target add` targets, rust-cache, `cargo fetch --locked`).
- Delete `.github/workflows/macos-screenshots.yml`.
- `docs/releasing.md`: the paragraph about the macOS jobs describes the one job. Keep both artifact
  names, keep the warning that the image is unsigned, and keep the rest of the file as it is.
- Do **not** change the triggers (`on:`); a later task does. No secrets. Keep the action pins and
  the workflow's `env`, `defaults`, `permissions` and `concurrency`.

Update the workflow's header comment (it must still name `gpu-tests.txt` and Metal, and now covers
the screenshots).

## Step order

1. Set-up.
2. GPU report (`id: gpu`).
3. `test` (`ci-test.sh`, unchanged, output to `test.log`).
4. `Failed tests as annotations` (script unchanged).
5. `Render screenshots` (as in the old workflow, with `SHOT_DIR`), `List screenshots`, upload
   `macos-screenshots`. These use the debug build, so they come before step 6.
6. `Free disk space`.
7. `Build the user guide`, the arm64 and x86_64 release builds, `Pack the universal dmg`,
   `Check the dmg`, upload `drydock-macos-universal-dmg`, `Open a model through macOS` (keeps its
   `timeout-minutes: 10`), `dmg log as annotation`.

## Conditions

A failure in one part must not hide the others, and the job must still end red: use `if:`
conditions, never `continue-on-error`. Write each condition exactly in this form (step ids are your
choice; `<x>` is the id of step x):

| Step | `if:` |
| --- | --- |
| Failed tests as annotations | `failure() && steps.<test>.outcome == 'failure'` |
| Render screenshots, List screenshots, screenshots upload, Free disk space, user guide | `${{ !cancelled() }}` |
| arm64 build | `${{ !cancelled() && steps.<guide>.outcome == 'success' }}` |
| x86_64 build | the same, after `<arm64>` |
| Pack | the same, after `<x86_64>` |
| Check | the same, after `<pack>` |
| dmg upload, Open a model | the same, after `<check>` |
| dmg log as annotation | `failure() && (steps.<guide>.outcome == 'failure' \|\| ...)`, naming exactly the six steps that write `dmg.log`: guide, arm64, x86_64, pack, check, open |

A step skipped by its condition has the outcome `skipped`, so a failed build skips everything after
it in the `.dmg` part, as today, and the log annotation still ends with the real error.

## Free disk space

Debug tests and two release builds now share one disk. The step is a `run: |` block (working
directory `app`) that removes what the rust cache would not save anyway, so the next run does not
start cold:

- `target/debug/incremental` and `target/debug/examples`;
- the executable files directly in `target/debug/deps` (the test programs), **except** `*.dylib`
  (proc macros).

Keep `.rlib`, `.rmeta`, `target/debug/build` and `target/release`. It must succeed when there is no
`target` directory, and use only options that both BSD and GNU tools have (the test runs it on
Linux, and on macOS in this very job). Ending with `df -h .` is useful in the log.

## Tests

In the spec commit, already reshaped: `tests/macos_workflow.rs` (module of `it`),
`tests/mac_screenshots.rs` and `tests/mac_script_open.rs`. `tests/mac_scripts.rs` also reads the
workflow and needs no change.

    run-tests -p drydock --test it t_macos_workflow::
    run-tests -p drydock --test it t_mac_scripts::
    run-tests -p drydock --test mac_screenshots
    run-tests -p drydock --test mac_script_open

## Where to look

- `.github/workflows/macos.yml`, `.github/workflows/macos-screenshots.yml`, `docs/releasing.md`.
- `app/crates/drydock/tests/macos_workflow.rs`: `steps`, `mac_step`, `step_key`, `condition`,
  `run_block` (how the tests read the workflow).
