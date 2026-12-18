# m15-mac-ci: the macOS CI job

Nobody on the project has a Mac, so macOS builds and tests run on GitHub's macOS runners (#55). This task adds
that job: build both Apple targets, run the tests natively on the runner, and report whether wgpu finds a Metal
device in the runner's VM. The loop cannot see GitHub results, so the Linux oracle checks what it can (the
workflow text, the test runner script, the GPU test list, the report code); the real proof is the job on main
after merge, which sign-off reads with `gh run list` / `gh run view`. Builds on `m15-mac-compile` (main merged
into this branch: the code must already compile for macOS).

## Decision: a separate workflow file

`ci.yml` has one shared `on:` block (push to main and `pull_request`), and macOS minutes cost 10x on a private
repo. So the job is its own workflow, `.github/workflows/macos.yml` (`name: macOS`), triggered by
`push` to `main` and `workflow_dispatch` only. Do not touch `ci.yml`.

## Files

1. **`.github/workflows/macos.yml`**: header comment saying what it checks and why it is separate. Then
   - `permissions: contents: read`; the same `concurrency` pattern as `ci.yml` (group `macos-${{ github.ref }}`);
     `env` with `CARGO_TERM_COLOR: always` and `CARGO_PROFILE_DEV_DEBUG: line-tables-only`;
     `defaults.run.working-directory: app`.
   - One job `macos`, `runs-on: macos-15` (Apple silicon, arm64; never an Intel or `-large` label), `timeout-minutes: 90`.
   - Steps, in order, each action pinned to the exact SHAs `ci.yml` uses (`actions/checkout`,
     `Swatinem/rust-cache`, with `workspaces: app`):
     1. checkout;
     2. Rust toolchain from `app/rust-toolchain.toml`: `rustup show active-toolchain || rustup toolchain install`, then
        `rustup target add aarch64-apple-darwin x86_64-apple-darwin` as two lines or one (each target name must
        appear on a `rustup target add` line);
     3. rust-cache;
     4. `cargo fetch --locked`;
     5. build, one step per target: `cargo build --locked -p drydock --target aarch64-apple-darwin` and the same
        for `x86_64-apple-darwin` (the x86_64 one is a cross-compile within macOS, which is allowed; the SDK stays
        on Apple hardware, never cross-compile from Linux);
     6. **GPU report** (`id: gpu`): `cargo run --locked -p drydock-render --example adapters` (see below). It
        must not fail the job when there is no adapter. The example writes `gpu=true|false` to `$GITHUB_OUTPUT`
        and its text to the log and the job summary;
     7. **test**: `HAS_GPU: ${{ steps.gpu.outputs.gpu }}` in `env`, runs `packaging/macos/ci-test.sh` with
        `set -o pipefail` and `| tee "$RUNNER_TEMP/test.log"`;
     8. **Failed tests as annotations**, `if: failure()`, the same awk step as the Linux and Windows jobs.
   - A comment above the test step: tests that need a graphics adapter are listed in
     `app/packaging/macos/gpu-tests.txt`; the job skips them only when the report finds no usable Metal adapter,
     and says so in the log and the summary; Linux never skips them.
   - No `pull_request`, no `schedule`, no Linux runner, no cross-tools (`osxcross`, `zigbuild`, `cargo-xwin`).
2. **`app/packaging/macos/ci-test.sh`** (bash, `set -euo pipefail`; the `CARGO` environment variable names the cargo
   program, default `cargo`; run from any directory: it `cd`s to `app/` relative to itself). Needs `HAS_GPU` =
   `true` or `false`; anything else (unset included) prints an error and exits 2 before running cargo.
   - `true`: one run, `cargo test --workspace --locked --no-fail-fast`, nothing skipped, no "skipp" in the output.
   - `false`: print `no usable Metal adapter: skipping the tests that need a graphics adapter:` and each
     `crate/target` entry of `gpu-tests.txt` (comments and blank lines ignored), and append the same text (as
     Markdown) to `$GITHUB_STEP_SUMMARY` when it is set. Then run, in this order, (a)
     `cargo test --workspace --locked --no-fail-fast --lib --bins` plus `--test NAME` for every test file
     `crates/*/tests/NAME.rs` (top-level files only) whose `crate/NAME` is not in the list, and (b)
     `cargo test --workspace --locked --no-fail-fast --doc`. The script's exit status is non-zero if either run failed
     (run both, then exit with the first failure's code).
   - Unit tests inside `src/` that need a GPU are not covered by this list: if any exist (check with
     `grep -rn "request_adapter\|render_headless" crates/*/src` under `#[cfg(test)]`), make them skip with a printed
     reason when `render_headless` returns `RenderError::NoDevice` on macOS only, not elsewhere. If there are none,
     say so in the commit message.
3. **`app/packaging/macos/gpu-tests.txt`**: already on the branch (one `crate/target` per line). Keep it
   current when you add GPU tests; the test below fails when one is missing.
4. **`drydock_render::gpu_report`** (skeleton on the branch): `GpuReport { adapters, usable }`, `text()`,
   `github_output()`, `adapter_line(name, backend, device_type)`, `probe_gpu()`. Formats are in
   `tests/gpu_report.rs`: `adapter: NAME [BACKEND, TYPE]` lines (or `no adapters found`), then
   `usable adapter: yes|no`; every line ends with a newline. `probe_gpu` makes a `wgpu::Instance` the way
   `render_headless` does (`new_without_display_handle_from_env`), lists `enumerate_adapters(Backends::all())` with
   `get_info()` (the backend and device type through `{:?}`), then `request_adapter` and `request_device` with the
   defaults: `usable` is true only if both succeed. It never panics.
5. **`drydock-render/examples/adapters.rs`**: calls `probe_gpu()`, prints `text()`, appends `github_output()` to the
   file `$GITHUB_OUTPUT` and `text()` (under a `### Graphics adapters` heading) to `$GITHUB_STEP_SUMMARY` when those
   are set, and exits 0 either way. Run it by hand on Linux once: it should list lavapipe and say `usable adapter: yes`.

## Acceptance

- `cargo test -p drydock --test macos_workflow` and `cargo test -p drydock-render --test gpu_report` pass.
- The usual gates pass on Linux (fmt, clippy `-D warnings` on `--all-targets`, tests, the Windows clippy gate).
- `ci.yml` is unchanged. `bash -n` and `shellcheck` (if present) are clean on the script.
- The proof comes after merge, from the job on main (sign-off reads it); the spec's author does not expect it
  green on the first run. The commit message says what the example printed on Linux.

## Where to look

- `.github/workflows/ci.yml`: the `windows` job (toolchain, rust-cache, the annotations step) and the pinned SHAs.
- `crates/drydock-render/src/lib.rs`: `render_headless_with_lines` (instance, adapter and device setup),
  `RenderError::NoDevice`; `crates/drydock-render/tests/display_view.rs` `device()` (the existing skip pattern).
- `crates/drydock/tests/release_script.rs`: `Rig`, the stub programs (the pattern for `macos_workflow.rs`);
  `packaging/release.sh` (script style).
- `packaging/macos/gpu-tests.txt`, `crates/drydock/tests/macos_workflow.rs` (what the workflow, script and list must
  satisfy), `crates/drydock-render/tests/gpu_report.rs`.
- `show drydock_render::gpu_report::probe_gpu`, `show Instance::enumerate_adapters drydock-render` is wgpu's
  (`show enumerate_adapters wgpu`).
