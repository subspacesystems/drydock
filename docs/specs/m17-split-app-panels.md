# m17-split-app-panels: toolbar, panel and status bar code out of `app.rs`

A move with no change in behaviour, file format or UI (M17 tech debt). Paths are under
`app/crates/drydock/`.

## 1. Move the `App` glue into child modules

Next to `src/app/windows.rs`, and set up like it (`mod x;` in `app.rs`, a `//!` line naming
this spec, `use super::...`, its own `impl App`). Both new files start with

```
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems
```

- `src/app/status_bar.rs`: `status_bar`, and the `ERROR_COLOR` constant only it uses.
- `src/app/panels.rs`: `draw_toolbars`, `save_toolbars`, `save_panels`, `reveal_panel`,
  `draw_panels`, `panel_body`, `apply_info_action`, `apply_shadow_event` and the
  `PanelAction` enum.

A method that `app.rs` or `app/windows.rs` calls becomes `pub(super)`; the rest stay private.
`menu_state` and all the viewport and overlay painting stay in `app.rs` (a later task moves
the painting). Bodies move as they are, apart from the calls in section 2. Remove the
imports `app.rs` no longer needs. `app.rs` ends at 2,550 lines or fewer.

## 2. Move the pure parts to the library

Fill in these skeletons (already in the library, with their rules in the doc comments) with
the logic now inline in `app.rs`, and call them from the moved code instead of repeating it:

| Library function | Replaces, in the moved code |
| --- | --- |
| `dock::sync_stack_rows` | the row reset and `collapsed` sync in `draw_panels` |
| `dock::float_changed` | the 0.5 point moved-or-resized test for a floating panel |
| `dock::drop_tint_rect` | the rectangle tinted while a panel is dragged near an edge |
| `dock::drop_middles` | `middles` in the `PanelEvent::Dropped` arm |
| `toolbars::edge_rects` | the whole of `App::edge_toolbar_rects` (delete that method) |
| `chrome::measurement_label` | the "Distance (copy)" choice in `status_bar` |
| `chrome::texture_warnings_label` | the "N texture warning(s)" text in `status_bar` |

`draw_toolbars` moves to `panels.rs`, but `app.rs` also calls `edge_toolbar_rects`: that call
becomes `toolbars::edge_rects` too.

## Tests

- `tests/panel_glue.rs`: the library functions.
- `tests/app_panels_layout.rs`: what lives where and the line limit.
- Every existing test stays green. Do not edit tests.

## Where to look

`show` these: `App::status_bar`, `App::draw_toolbars`, `App::edge_toolbar_rects`,
`App::draw_panels`, `App::panel_body`, `App::apply_info_action`, `App::apply_shadow_event`,
`App::reveal_panel`, `PanelAction`. For the module shape: the top of `src/app/windows.rs`.
Library: `DockLayout::drop_side`, `DockLayout::docked`, `StackRow`, `ToolbarLayout::docked`,
`status_measurement`.
