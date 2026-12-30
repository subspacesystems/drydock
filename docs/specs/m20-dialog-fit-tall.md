# m20-dialog-fit-tall: dialogs taller than the screen

A dialog in its own window must open at full height when its content is taller than the screen,
stay there, scroll, and be wholly on the screen. All the work is in
`app/crates/drydock/src/dialog.rs`, the real-window branch of `dialog_window_impl`. The embedded
branch does not change.

## What goes wrong today (800-point screen)

1. **A tall Cut List opens about 110 points tall, header only, and stays so.** egui can run a
   second pass in the same frame (a `Grid`'s first layout asks for one). `content` is an
   `FnOnce` already taken, so that pass draws nothing, measures 0 x 0 and resizes the window to
   almost nothing. The dialog is by then in scroll mode, where the content's `ScrollArea` fills
   the window, so measuring it only gives back the window's own height and it never grows. The
   `dialog-fit-scroll` flag is also never cleared, so reopening does not help.
2. **A dialog that grows hangs off the screen.** It is centred for its initial 640x480 size,
   then only grows downwards.

## Behaviour

- **A pass that did not draw the content sends no resize** (height or width) and does not turn
  scroll mode on. It asks for a repaint so the content is drawn on the next frame.
- **In scroll mode the height is the full allowed height**, `monitor height - SCREEN_MARGIN`,
  not a measurement of itself. Width fitting stays as it is.
- **A new opening starts fresh.** Scroll mode and the stored position are forgotten when the
  dialog closes, however it closes. This includes a caller that sets `open` to false and then
  stops calling the dialog function at all, which is what the app does for the Cut List
  (`tool_windows::cut_list_window` returns early). A way to see this: remember the root
  context's `cumulative_frame_nr()` at each call; a call that does not follow on from the last
  one (or the same frame) is a new opening.
- **A dialog that grows tall is centred again** over the main window for the new size, unless
  the user has moved it. When a pass sends a new size whose height is above `window.size.y`
  (the height it was first centred for), call `refit_position` with the main window's outer
  rectangle, the stored position, the dialog's reported outer position and the new size; if it
  returns a position, store it where `opening_position` reads it, so the viewport builder
  carries it from the next frame. A dialog no taller than `window.size.y` stays where it
  opened (small dialogs shrink to their content and must not move; `dialog_keep_position_x11`
  checks this).
- A dialog still does not follow the main window when only that moves.

Not required: a dialog that is already scrolling shrinking again while it stays open (for
example after ticking Selection only).

## The two functions (skeletons in `dialog.rs`)

- `pass_fit(content_height: Option<f32>, scrolling, monitor_height) -> Option<DialogFit>`:
  `None` content gives `None`. When `scrolling` and the monitor height is known and above
  `SCREEN_MARGIN`, the height is `monitor - SCREEN_MARGIN` with `scroll: true`; when scrolling
  without a usable monitor height, the measured height (at least 0) with `scroll: true`.
  Otherwise `fit_height`.
- `refit_position(root_outer, placed, at, size) -> Option<Pos2>`: `None` when `root_outer` is
  unknown, or when `at` is known and more than `MOVE_SLACK` points from `placed`. Otherwise
  `centered_position(root_outer, size)`.

## Tests

- `tests/dialog_refit.rs` (module of `tests/it.rs`): the two functions.
- `tests/dialog_fit_scroll_x11.rs`: the real window, with a main window covering the screen (80
  rows, reopening with 2 rows, growing while open, a moved dialog). These run only with
  `DRYDOCK_GUI_TESTS=1` under Xvfb.
- `tests/dialog_keep_position*.rs` and `tests/dialog_fit*.rs` must stay green.

No guide or README change.

## Where to look

- `dialog_window_impl`: the `content.take()` closure, the `dialog-fit-scroll` flag, the resize
  at the end of the viewport closure, the `!*open` and `close` paths.
- `fit_height`, `needs_resize`, `fit_width`, `DialogFit`, `SCREEN_MARGIN`.
- `opening_position`, `forget_opening_position` (the stored position's temp-data key),
  `centered_position`.
- `pass_fit`, `refit_position`, `MOVE_SLACK`.
- Test helpers in `dialog_fit_scroll_x11.rs`: `Session`, `maximised`, `assert_full_height`,
  `assert_on_screen`.
