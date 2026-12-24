# m17-bench: repeatable timings on large generated models

Tech debt. No change to the app: only an example, its tests and a page of recorded timings.
`m17-infer-speed` and `m17-sticky-speed` will use the numbers as their "before".

## What

An example, `app/crates/drydock/examples/speed/`, that generates large models, times the slow
paths on them and prints a Markdown table. From `app/`:

```sh
cargo run --release -p drydock --example speed -- [--quick] [--samples N] [infer|draw|scene]...
```

The skeleton has every type, signature and doc comment. Fill in the `unimplemented!()` bodies
and delete the `#![allow(unused)]` at the top of `models.rs` and `cases.rs`; the doc comments
are part of this spec. No new crates, and no edits outside
`examples/speed/` and `docs/performance.md`. `main.rs` is already complete.

The test file compiles `models.rs` and `cases.rs` into itself with `#[path]`, so those two may
refer to each other as `crate::models` and `crate::cases` but to nothing in `main.rs`.

## Models (`models.rs`)

- `fill` puts the stack into a context: `layers` flat grids of `squares` × `squares` unit
  squares, `LAYER_GAP` apart from z = 0 up. Neighboring squares share their edge and corners;
  layers share nothing. Faces look up in layers 0, 2, 4… and down in the others, which gives the
  overhang tint something to do. Per layer: (n+1)² vertices, 2n(n+1) edges, n² faces. Build it with
  `insert_vertex`, `insert_edge` and `insert_face`; `add_edge` is far too slow here.
- `stacked` has the stack as loose geometry in the root body. `placed` has it in one component
  with `copies` instances along x, `squares + 1` meters apart, and an empty root body. The
  kernel has separate inference code for these two cases, so both are timed.
- `probe` looks straight down (parallel view, `PIXELS_PER_METER`), so the corners of every layer
  fall on the same pixel and inference has to check each of them for being hidden. With `m` =
  `squares / 2` (whole number), the cursor is at x, y =
  - `Corner`: (m, m)
  - `Edge`: (m + 0.25, m)
  - `Face`: (m + 0.5, m + 0.5)
  - `Ground`: (-2, -2)

  The ray starts above the top layer, on the cursor. The radius is `SNAP_RADIUS_PX`; no anchor,
  lock or centers.
- `short_line` and `long_line` lie in the top layer.

## Cases (`cases.rs`)

`measure` does one untimed warm-up round, then `samples` timed ones. Every round calls `setup`
again. Only `run` is inside the clock: `setup`, dropping the state and dropping the result are
outside it. Pass results through `std::hint::black_box`.

Case names, in this order:

| Function | Names | What is timed |
| --- | --- | --- |
| `infer_timings` | `infer stacked corner`, `edge`, `face`, `ground` | `infer_in` at the root path, `rest` true |
| | `infer placed corner`, `edge`, `face`, `ground` | the same on `placed`, with the kernel's flattened copy already cached |
| | `infer placed first` | the first `infer_in` (`Corner`) on a fresh clone; a clone has a new `cache_key`, so this includes flattening |
| `draw_timings` | `add_edge short` | `Context::add_edge` of `short_line` through `Model::edit_geometry` |
| | `draw_segments short` | the whole tool step, including validation |
| | `add_edge long`, `draw_segments long` | the same with `long_line` |
| `scene_timings` | `scene rebuild` | `Document::refresh_editing` at the root path with `RestView::Faded` |
| | `scene tint` | `display_scene` with overhangs on at 45° and no fit check |
| | `scene upload` | `Renderer::upload` of the rebuilt scene; only with a `Gpu` |

- Every name is written in full in the output (`infer stacked edge`).
- The draw cases start each round from a fresh clone of `stacked`, cloned in `setup`.
- The scene cases use `placed`. They repeat what the app's `show_scene` does after an edit;
  `show_scene` itself needs a window.
- `Renderer::upload` queues work without submitting it. Before each upload round, submit an
  empty list and wait for the device in `setup`, so that buffers don't pile up over the rounds.
- `Gpu::open` returns `None` without a usable adapter; it never panics.

No test asserts a speed: the shared machines are too uneven for that.

## The record (`docs/performance.md`)

A short public page:

- what the example measures, and the command above
- a "Before" section dated with the day of the run: the CPU model, the adapter the example
  printed, the size line it printed, and the full table it printed for all three groups, at full
  size, from a release build, with the default 5 samples
- one line saying that timings compare only between runs on the same machine

Paste the real output; never write numbers by hand. Leave out host names, user names and paths.
The whole run takes about half a minute in a release build. If yours takes minutes, check that
`fill` doesn't use `add_edge` and that it is a release build; do not change `Size::FULL`.

## Acceptance

- `app/crates/drydock/tests/speed_bench.rs` passes: model counts and validity, what each hover
  snaps to, what each line splits, the timing helpers, the case names, the table and the record.
- `cargo clippy -p drydock --all-targets -- -D warnings` is clean.

## Where to look

- `Probe`, `infer_in`, `Snap` (`drydock_kernel::infer`); `EditPath::root`
- `Model::edit_geometry`, `Model::add_definition`, `Model::add_instance`, `DefinitionInfo`,
  `Instance`, `BodyId`, `ModelEdit`, `UndoStack` (`drydock_kernel::model`)
- `Context::insert_vertex`, `Context::insert_edge`, `Context::insert_face`, `Face`, `Loop`,
  `EdgeUse::forward`, `EdgeUse::backward` (`drydock_kernel::topology`)
- `Context::add_edge`, `draw_segments`, `Target`, `Unit::Meter`
- `grid` in `drydock-kernel/tests/validate_speed.rs`: one layer, built the same way
- `gpu` in `drydock-render/tests/texture_cache.rs`: opening a device without a window
- `Document::new_empty`, `Document::refresh_editing`, `RestView`, `display_scene`,
  `Renderer::upload`, `SNAP_RADIUS_PX`
