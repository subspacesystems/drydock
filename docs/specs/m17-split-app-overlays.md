# m17-split-app-overlays: viewport and overlay painting out of `app.rs`

A move with no change in behaviour, file format or UI (M17 tech debt). Paths are under
`app/crates/drydock/`.

## Move into `src/app/overlays.rs`

A new child module next to `src/app/panels.rs`, set up like it: `mod overlays;` in `app.rs`,
a `//!` line naming this spec, its own `use` lines (from `super`, only what `app.rs` itself
defines, such as `App`) and its own `impl App`. The file starts with

```
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems
```

Move these out of `app.rs`:

- methods: `paint_viewport`, `open_transform`, `paint_overlays`;
- functions: `overlay_style`, `protractor_radius`, `paint_primitives`, `preview_color`;
- constants only they use: `ACCENT_COLOR`, `PREVIEW_COLOR`, `PROTRACTOR_PX`.

`paint_viewport` and `paint_overlays` are called from `app.rs`, so they become `pub(super)`;
everything else stays private. Bodies and doc comments move as they are, with one fix: the
line "Paint overlay primitives, projecting world points into the viewport." sits above
`protractor_radius` but describes `paint_primitives`; put it there.

`startup_title_pending`, `clipboard_text`, `Gpu` and the `#[cfg(test)]` module stay in
`app.rs`. Remove the imports `app.rs` no longer needs. `app.rs` ends at 2,200 lines or fewer.

## Tests

- `tests/app_overlays_layout.rs`: what lives where and the line limit.
- The painted geometry and colour helpers are library code and already covered
  (`tests/overlay.rs`, `tests/edit_overlays.rs`, `tests/axes.rs` and others).
- Every existing test stays green. Do not edit tests.

## Where to look

`show` these: `App::paint_viewport`, `App::open_transform`, `App::paint_overlays`,
`overlay_style`, `protractor_radius`, `paint_primitives`, `preview_color`. For the module
shape: the top of `src/app/panels.rs`. The layout test: `tests/app_overlays_layout.rs`.
