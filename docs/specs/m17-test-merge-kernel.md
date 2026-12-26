# m17-test-merge-kernel: the kernel's tests as one program

## Goal

The files in `app/crates/drydock-kernel/tests/` link as one integration test program instead of
one each (#72). No file moves, no test changes, no test is lost.

## Already in the spec commit (frozen)

- `app/crates/drydock-kernel/tests/it.rs`: lists every test file as `#[path = "x.rs"] mod t_x;`.
- `app/crates/drydock-kernel/tests/test_targets.rs`: fails when a test file of any crate with
  `tests/it.rs` is neither listed there nor declared as its own `[[test]]`.
- `without_a_gpu_every_target_named_exists` in `app/crates/drydock/tests/macos_workflow.rs`.

Until `Cargo.toml` changes, Cargo also finds `it.rs` by itself and runs everything twice.

## What to change

1. `app/crates/drydock-kernel/Cargo.toml`: in `[package]` add `autotests = false`, and add one
   target:

   ```toml
   [[test]]
   name = "it"
   path = "tests/it.rs"
   ```

2. `app/packaging/macos/ci-test.sh`, the run without a graphics adapter: it builds `--test NAME`
   arguments from the file names in `crates/*/tests/*.rs`. A file that its crate's `tests/it.rs`
   lists (a line containing `#[path = "NAME.rs"]`) is no longer a target: skip it. `it.rs`
   itself stays in the loop, so `--test it` is passed once. Do this for any crate with a
   `tests/it.rs`, not only the kernel. The script must still run under bash 3 with
   `set -euo pipefail` (the existing tests check how arrays are expanded).

3. `docs/performance.md`: add a section "After `m17-test-merge-kernel`" with these figures
   (8-core build host, `cargo test -p drydock-kernel --no-run` after
   `cargo clean -p drydock-kernel`):

   | | Before | After |
   | --- | --- | --- |
   | Test programs (plus the library's unit tests) | 129 | 1 |
   | Wall time | 28.7 s | 29.5 s |
   | CPU time (user) | 137 s | 51 s |
   | Tests in `cargo test -p drydock-kernel -- --list` | 2035 | 2041 (the 6 new ones in `test_targets.rs`) |

   Say in one sentence that building the kernel alone takes as long as before, and that the saving
   is the processor time, which a build of the whole workspace shares with the other crates.

Nothing else: do not edit any file under a `tests/` directory, and add no `build.rs`.

## Check

- `run-tests -p drydock-kernel` passes, and `cargo test -p drydock-kernel -- --list` counts 2041.
- `run-tests -p drydock --test macos_workflow --test mac_scripts` passes.
- One file's tests run with `run-tests -p drydock-kernel --test it t_tess_props::`.

## Where to look

- `app/crates/drydock-kernel/Cargo.toml`
- `app/packaging/macos/ci-test.sh`: the `for path in "$app_dir"/crates/*/tests/*.rs` loop.
- `app/crates/drydock-kernel/tests/test_targets.rs`: `problems`, `modules`.
- `in_one_program`, `without_a_gpu_every_target_named_exists` (in `macos_workflow.rs`).
- `docs/performance.md`: the earlier "After ..." sections, for the form.
