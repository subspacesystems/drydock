# m14-cutlist-width: the Cut List window shows every column

Sign-off of M14 found that a mitered board's Ends text ("30° miter one end; 45° miter other end") is cut off at the Cut List window's right edge, with no scroll bar to reach it. The window opens 640 points wide whatever the table needs, and the table sits in a vertical-only `ScrollArea`.

## What to build

1. **Scroll sideways.** In `cut_list_ui` (`cutlist_ui.rs`) the table's `ScrollArea` scrolls both ways (`ScrollArea::both()`), so when the window is narrower than the tables, a horizontal bar appears and the mouse wheel (or shift-wheel) reaches the last column. Vertical behaviour stays as it is. The toolbar row (Selection only, Save as CSV) stays outside the scroll area.
2. **Open wide enough.** In the real-window branch of `dialog_window_impl` (`dialog.rs`), for dialogs that ask for it, the window width becomes `fit_width(content_width, window.size.x, monitor_width)` and is sent with the height in the same `ViewportCommand::InnerSize`. Implement the pure function `fit_width` (skeleton present, tests in `tests/dialog_fit_width.rs`): the larger of the content width and the default width, at most `monitor_width - SCREEN_MARGIN` when the monitor width is known and above `SCREEN_MARGIN`; otherwise no cap.
3. **Measure the natural width.** Like the height measurement (`FIT_CONTENT_HEIGHT`), lay the content out with a large finite width (for example 10000 points, a `FIT_CONTENT_WIDTH` const) instead of `ui.available_width()`, so the grids report their natural width. Take the widest of the content and the panel's horizontal margins as the content width. It must not feed back: the window must not grow every frame (use `needs_resize` on the width too; the content must not stretch to fill the measuring width, e.g. make the scroll area `auto_shrink([true, true])` while measuring, or measure with the scope's used rect, whichever settles). The outer scroll path (when the content is taller than the screen) also keeps the width fit.
4. **Opt-in.** Only the Cut List fits its width: add a new entry point (for example `dialog_window_fit_width`, same arguments as `dialog_window`) that calls `dialog_window_impl` with a width-fit flag, and use it in `cut_list_window`. `dialog_window`, `modal_dialog_window` and every other dialog keep their fixed width and sizes. The default `size` of the Cut List stays 640 x 480. The embedded path (`ctx.embed_viewports()`) is unchanged.
5. When the table is wider than the screen allows, the window takes the capped width and the horizontal scroll bar from (1) reaches the rest.

## Tests (already written, do not edit)

- `tests/dialog_fit_width.rs`: `fit_width` cases (default kept, widened, capped at the monitor less `SCREEN_MARGIN`, unusable monitor widths, negative content).
- `tests/cutlist_ui.rs` (new tests at the end): in a 1600-wide kittest window the Ends text is inside the window; in a 400-wide window it starts beyond the right edge, a horizontal mouse-wheel scroll brings it inside, and scrolling back returns the Name column to view.
- `tests/dialog_fit_scroll_x11.rs`: the probe table now has a long Ends cell; `cut_list_window_is_wide_enough_for_every_column` (real X11 window, needs DRYDOCK_GUI_TESTS=1, xdotool, xwininfo; skips otherwise) requires the settled width to be more than 700 px. The existing height tests there must stay green. Run the x11 tests under `xvfb-run` in the worker image or leave them to the oracle; this host has neither.
- The existing dialog tests (`dialog_fit*`, `dialog_*_x11`, `cutlist_ui`, `cutlist_table`) stay green.

## Where to look

- `show cut_list_ui`, `show cut_list_window` in `app/crates/drydock/src/cutlist_ui.rs`
- `show dialog_window_impl`, `show dialog_window`, `show fit_height`, `show fit_width` (skeleton), `show needs_resize`, `show DialogWindow`, and the consts `SCREEN_MARGIN`, `FIT_CONTENT_HEIGHT` in `app/crates/drydock/src/dialog.rs`
- `egui::ScrollArea::both`, `auto_shrink`, `ScrollAreaOutput::content_size` (`show ScrollArea egui`)
- Test helpers: `sized_harness` and `State` in `tests/cutlist_ui.rs`; `dialog_size`, `size`, `table`, `LONG_ENDS` in `tests/dialog_fit_scroll_x11.rs`
