# m17-test-merge-app: the app's tests as one program

## Goal

Most files in `app/crates/drydock/tests/` link as one integration test program instead of one
each (#72). No file moves, no test is lost. It is the same shape as `m17-test-merge-kernel`.

## Already in the spec commit (frozen)

- `tests/it.rs`: lists every merged test file as `#[path = "x.rs"] mod t_x;`.
- `tests/test_programs.rs`: says which `[[test]]` targets the app has.
- `tests/library_common/mod.rs`, `tests/pkg_common/mod.rs`: temporary folder names that stay
  apart when several files share one program.
- `tests/macos_workflow.rs`, and the run commands in a few test file headers.

Until `Cargo.toml` changes, Cargo still finds every file by itself (and `it.rs` too), so the
only failing test is the one in `test_programs.rs`.

## What to change

1. `app/crates/drydock/Cargo.toml`: in `[package]` add `autotests = false`, and add one
   `[[test]]` for each of these:
   - `it`, with `path = "tests/it.rs"`.
   - Each of the 20 files in the window group of `app/.config/nextest.toml`, with `name` the
     file's name and no `path`. The names must not change.
   - `face_speed_bench`, `mac_screenshots`, `print_setup_render`, `speed_bench`,
     `update_ui_hidden`, the same way.

2. `app/.config/nextest.toml`: extend the comment "A new test file that opens a real window goes
   in the filter below" to say it also needs its own `[[test]]` in the crate's `Cargo.toml`, and
   is not listed in `tests/it.rs`.

3. `app/crates/drydock/assets/README.md`: the two commands that use `--test app_icon` and
   `--test cursor_art` become `--test it -- --ignored t_app_icon::write_icon_files` and
   `--test it -- --ignored t_cursor_art::write_cursor_pngs` (same `cargo test -p drydock`).

4. `docs/performance.md`:
   - In "After `m17-textpreview-cache`", the command becomes
     `cargo test --release -p drydock --test it -- --ignored --nocapture t_text_preview_cache::`.
   - Add a section "After `m17-test-merge-app`" with these figures (8-core build host,
     `cargo test -p drydock --no-run` after `cargo clean -p drydock`, dependencies already
     built):

     | | Before | After |
     | --- | --- | --- |
     | Integration test programs | 281 | 26 |
     | Wall time | 179 s | 56 s |
     | CPU time (user) | 524 s | 116 s |
     | Tests in `cargo test -p drydock -- --list` | 3167 | 3168 (the new one in `test_programs.rs`) |

`app/packaging/macos/ci-test.sh` already skips files that a crate's `tests/it.rs` lists (from
`m17-test-merge-kernel`); leave it unless a test in `macos_workflow.rs` fails.

Nothing else: do not edit any file under a `tests/` directory, and add no `build.rs` changes.

## Check

- `run-tests -p drydock` passes, and `cargo test -p drydock -- --list` counts 3168.
- `run-tests -p drydock-kernel --test it t_test_targets::` passes (no app test file is
  forgotten or built twice).
- One file's tests run with `run-tests -p drydock --test it t_cutlist_table::`.
- The window tests need a display; the merge check runs them.
- If `guide_dev.rs` or `guide_help.rs` fail to compile with "`DRYDOCK_DEV_GUIDE` not defined",
  the build script's output is stale: `touch app/crates/drydock/build.rs` and build again.

## Where to look

- `app/crates/drydock/Cargo.toml`
- `app/.config/nextest.toml`: the `window` filter lists the 20 names.
- `tests/test_programs.rs`: `OWN_PROGRAM`, `window_tests`,
  `the_app_tests_are_one_program_but_for_window_and_own_process_tests`.
- `docs/performance.md`: the earlier "After ..." sections, for the form.
