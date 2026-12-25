# m17-test-nextest: the tests also pass under cargo-nextest

cargo-nextest runs each test in its own process, many at once. The tests that open a real window
share one X display (focus, pointer, window titles) and the user's config directory, and wait fixed
times for the window system. Today cargo runs them one at a time (`RUST_TEST_THREADS=1` in
`app/.cargo/config.toml`, and one test binary after another); nextest ignores both, and in-process
mutexes don't reach across processes.

## What to write

`app/.config/nextest.toml` (new):

- `[test-groups]`: `window = { max-threads = 1 }`.
- One `[[profile.default.overrides]]` with `test-group = "window"` and
  `threads-required = "num-test-threads"` (a window test runs with nothing else beside it).
- Its `filter` is `binary_id(drydock::<file stem>)` terms joined by `|`, one for each test file in
  `app/crates/*/tests` that checks `DRYDOCK_GUI_TESTS`, and no other terms. A TOML multi-line
  string with one term per line reads best.
- A comment at the top: how to run (`cargo nextest run --workspace`), that nextest does not run
  doctests (`cargo test --doc --workspace` does), and that a new window test file goes in the
  filter.
- SPDX and copyright lines as `#` comments, like the other new files.

Put a whole file in the group even when only some of its tests open a window.

`app/crates/drydock/tests/nextest_config.rs` checks all this under plain `cargo test`. Its
`toml` dev-dependency is already added.

## Already checked

- With window tests skipped, the whole workspace passes under cargo-nextest 0.9.154 (6,194 tests).
- Temporary directories carry the process id and ports are chosen by the system, so no other
  shared resource needs a group. `linux_rpm.rs`'s shared package is rebuilt once per process, in
  separate directories.
- Keep `RUST_TEST_THREADS=1`: `cargo test` still needs it.

## Not available to the worker

cargo-nextest is not in the worker or oracle image, and the oracle still uses `cargo test`. Don't
install it and don't try to run it; `nextest_config.rs` is the acceptance test. The orchestrator
runs nextest itself at review.

## Where to look

- `app/crates/drydock/tests/nextest_config.rs`: `window_test_binaries`, `grouped`,
  `window_override`.
- `app/.cargo/config.toml`: why the window tests run one at a time today.
