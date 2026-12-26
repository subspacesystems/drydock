# Timings of the slow paths

The `speed` example (`app/crates/drydock/examples/speed/`) generates large models — the stack
of grids of `docs/specs/m17-bench.md` — and times the paths that get slow on them: hover
inference (`infer_in`), the face under the cursor (`ray_face_in`), drawing one line
(`Context::add_edge` and the whole `draw_segments` tool step), and what the app does to the
scene after an edit (rebuild it, tint the overhangs, upload it to the GPU). It prints one row
per case with the median, fastest and slowest of the samples, in milliseconds.

From `app/`:

```sh
cargo run --release -p drydock --example speed -- [--quick] [--samples N] [infer|face|draw|scene]...
```

`--quick` is the smallest useful run (seconds, even in a debug build), `--samples` the number
of timed rounds per case (the default is 5), and the group names run only those groups. The
whole run takes about half a minute in a release build. Timings compare only between runs on
the same machine.

## Before

Run on 2026-12-24, release build, default 5 samples, full size. CPU: QEMU Virtual CPU version
2.5+. Adapter the example printed: llvmpipe (LLVM 19.1.7, 256 bits). Size line the example
printed:

> 30 squares a side, 12 layers, 4 copies, 5 samples

| Case | Median (ms) | Fastest (ms) | Slowest (ms) |
| --- | --: | --: | --: |
| infer stacked corner | 67.696 | 63.743 | 73.881 |
| infer stacked edge | 72.344 | 67.511 | 106.669 |
| infer stacked face | 15.665 | 13.746 | 17.932 |
| infer stacked ground | 14.346 | 14.199 | 15.734 |
| infer placed corner | 10.232 | 9.184 | 17.198 |
| infer placed edge | 13.695 | 13.224 | 13.921 |
| infer placed face | 7.493 | 7.242 | 11.855 |
| infer placed ground | 7.906 | 7.545 | 7.998 |
| infer placed first | 87.555 | 86.712 | 90.085 |
| add_edge short | 584.723 | 573.372 | 593.270 |
| draw_segments short | 859.130 | 762.915 | 1321.979 |
| add_edge long | 1009.130 | 788.350 | 1170.855 |
| draw_segments long | 1083.991 | 996.544 | 1385.802 |
| scene rebuild | 50.923 | 50.379 | 54.007 |
| scene tint | 3.059 | 2.952 | 3.219 |
| scene upload | 4.923 | 4.793 | 5.016 |

## After `m17-sticky-speed`

Run on 2026-12-24, release build, default 5 samples, full size, on the same machine under the
same load: once on `main`'s kernel (before) and once on this branch's (after).

| Case | Before (ms) | After (ms) |
| --- | --: | --: |
| add_edge short | 520.457 | 20.536 |
| draw_segments short | 735.418 | 125.734 |
| add_edge long | 758.153 | 53.200 |
| draw_segments long | 969.827 | 156.488 |

## After `m17-infer-speed`

Run on 2026-12-24, release build, default 5 samples, full size on the same machine:

| Case | Before (ms) | After (ms) |
| --- | --: | --: |
| infer stacked corner | 125.956 | 0.061 |
| infer stacked edge | 130.845 | 0.786 |
| infer stacked face | 26.310 | 0.742 |
| infer stacked ground | 26.875 | 1.925 |
| infer stacked first | 99.147 | 19.079 |
| infer placed corner | 17.529 | 0.464 |
| infer placed edge | 24.826 | 5.066 |
| infer placed face | 11.974 | 5.111 |
| infer placed ground | 12.092 | 5.108 |
| infer placed first | 161.752 | 45.500 |

## After `m17-hover-camera`

Run on 2026-12-25, release build, default 5 samples, full size on the same machine:

| Case | Before (ms) | After (ms) |
| --- | --: | --: |
| infer stacked perspective | 5.777 | 1.999 |
| infer stacked parallel | 5.895 | 1.803 |
| infer placed perspective | 23.157 | 7.214 |
| infer placed parallel | 23.653 | 7.167 |

These four cases include the camera's projection while the other `infer` cases do not.

## After `m17-hover-face`

Run on 2026-12-25, release build, default 5 samples, full size, on the same machine under the
same load: once on `main`'s kernel (before) and once on this branch's (after).

| Case | Before (ms) | After (ms) |
| --- | --: | --: |
| face stacked | 8.832 | 0.003 |
| face stacked first | 7.972 | 13.120 |
| face placed | 7.859 | 0.003 |
| face placed first | 8.090 | 30.147 |

The first move after an edit makes the copy, which inference then shares.

## After `m17-textpreview-cache`

Run on 2026-12-25, release build, on the same machine: the ignored `time_a_repainted_preview`
test (`cargo test --release -p drydock --test it -- --ignored --nocapture t_text_preview_cache::`),
500 painted frames of the 3D text preview over a face, once before the cache and once after:

| Case | Before (ms a frame) | After (ms a frame) |
| --- | --: | --: |
| still | 0.1500 | 0.0013 |
| moving | 0.1302 | 0.0396 |

Moving the cursor re-places the kept outline without tessellating; a repaint with nothing
changed returns the kept segments.

## After `m17-test-merge-kernel`

8-core build host, `cargo test -p drydock-kernel --no-run` after `cargo clean -p drydock-kernel`:

| | Before | After |
| --- | --: | --: |
| Test programs (plus the library's unit tests) | 129 | 1 |
| Wall time | 28.7 s | 29.5 s |
| CPU time (user) | 137 s | 51 s |
| Tests in `cargo test -p drydock-kernel -- --list` | 2035 | 2041 (the 6 new ones in `test_targets.rs`) |

Building the kernel alone takes as long as before; the saving is the processor time, which a
build of the whole workspace shares with the other crates.

## After `m17-test-merge-app`

`cargo test -p drydock --no-run` on an 8-core build host after `cargo clean -p drydock`,
dependencies already built:

| | Before | After |
| --- | --: | --: |
| Integration test programs | 281 | 26 |
| Wall time | 179 s | 56 s |
| CPU time (user) | 524 s | 116 s |
| Tests in `cargo test -p drydock -- --list` | 3167 | 3168 (the new one in `test_programs.rs`) |
