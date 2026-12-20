# m15-library-open-api: open the Library window on a section

The Library window opens only from Tools > Library... and always on whatever section it had. Later tasks
add buttons (toolbar, Materials and Components windows) that must open it on a given section. This task adds
the one action and effect they will all use, and the panel method behind them. No new buttons here.

## Action and effect
- `Action::LibraryAt(LibraryTab)` and `Effect::LibraryAt(LibraryTab)` (skeletons exist). `ViewState::apply` maps
  `Action::LibraryAt(tab)` to `Effect::LibraryAt(tab)`. `Action::Library` and `Effect::Library` stay, and the
  Tools > Library... item keeps sending `Action::Library` ("the last or default section").
- `LibraryTab` now derives `Hash` (so `Action` still can).

## `LibraryPanel::show_on(ctx, tab: Option<LibraryTab>)`
Makes the panel open and shows a section:
- Sets `open = true`.
- `Some(t)` when `t` differs from the current `tab`, or the panel has no listing and is not busy: call
  `set_tab(ctx, t)` (clears category and selection, keeps the query, searches).
- `Some(t)` equal to the current `tab` with a listing already there: change nothing else (query, category,
  selection stay).
- `None`: keep `tab`. Search only when there is no listing and the panel is not busy.

## App handling (`app.rs`)
Both effects go through one private method, `open_library(ctx, tab: Option<LibraryTab>)`; `Effect::Library`
passes `None`, `Effect::LibraryAt(t)` passes `Some(t)`.
- Does nothing without a model (as now).
- When the panel has no listing and is not busy, replace it with `LibraryPanel::new(make_library_source()...)`
  as the current code does, then call `show_on`. Otherwise call `show_on` on the existing panel.
- Focus: when the window was already open, bring it to the front. Embedded (`ctx.embed_viewports()`):
  `ctx.move_to_top` on the window's layer; otherwise `ViewportCommand::Focus` sent to
  `dialog_viewport_id(LIBRARY_TITLE)`. Follow `raise_floating_panel` in `floating.rs`. No test needed for
  the focus part; keep it small.

Tests: `app/crates/drydock/tests/library_open.rs` (frozen). The existing menu test
`the_tools_menu_opens_the_library` must keep passing.

## Where to look
- `LibraryTab`, `LibraryPanel::{new, set_tab, search, busy, listing}` in `library_panel.rs` (`show LibraryPanel`).
- `Effect::Library` arm in `App::handle_effect` area of `app.rs` (search `Effect::Library`).
- `Action::LibraryAt` (`input.rs`), `Effect::LibraryAt` and the `apply` arm (`viewstate.rs`).
- `raise_floating_panel` in `floating.rs`; `dialog_viewport_id`, `LIBRARY_TITLE`.
- Test helpers: `library_common::{world, World::fresh_source}`.
