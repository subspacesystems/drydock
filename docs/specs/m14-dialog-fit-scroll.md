# m14-dialog-fit-scroll: dialogs with their own scroll area fit their content

Sign-off of M14 found Tools > Cut List opening as a 640 x 110 window showing only the "Parts" heading and the column headers; the rows and the Materials section were clipped (the mouse wheel inside scrolled them into view). The Stock window looked fine, and the library panel (two scroll areas inside `ui.columns`) will collapse the same way once it has results.

## Cause

In the real-window branch of `dialog_window_impl` (dialog.rs) the content is drawn inside `ui.scope` in the window's central panel, and its height is measured to compute the window height (`fit_height`), which is sent as `ViewportCommand::InnerSize`. A content `egui::ScrollArea` (as in `cutlist_ui::cut_list_ui`) takes at most the height still available in the panel, which is the current window height. So it reports only that height, and the window shrinks around it: each frame the window gets smaller until the scroll area holds almost nothing. Embedded mode (`ctx.embed_viewports()`, egui_kittest) lays out differently, so kittest cannot see this.

## What to build

Fix it in `dialog_window_impl`, not in the dialogs: the content of a real-window dialog is laid out with unbounded height (use a large finite bound such as 10000 points if an infinite one misbehaves), so inner scroll areas, including those in `ui.columns`, report their natural content height. The existing fit logic then caps the window: `fit_height` limits it to the monitor, and when content is taller the outer `ScrollArea` takes over (the `scroll` state already kept in temp data). Keep:

- the window width (`window.size.x`), the opening position, the modal blocker, and the `needs_resize` rule (no resize each frame once settled);
- the embedded path unchanged;
- short content still fits exactly (no extra blank space under it), and the window must not grow every frame (no feedback loop between the measured height and the available height).

Do not change `cutlist_ui.rs` (its ScrollArea stays; columns come with `m14-cutlist-stock-columns`) or `library_panel.rs`. A dialog that deliberately limits its own scroll area (`max_height`, as in the Stock window) keeps that limit.

## Tests (already written, do not edit)

- `tests/dialog_fit_scroll_x11.rs`: real X11 windows (needs DRYDOCK_GUI_TESTS=1, xdotool, xwininfo; skips otherwise). Opens `cut_list_window` with 16 parts and 3 material rows, and a plain `dialog_window` with two `ui.columns` scroll areas of 16 labels each; each window's settled height must be at least 400 px and 256 px respectively (before the fix: about 110 px).
- The existing dialog tests (`dialog_fit_content*`, `dialog_*_x11`, `cutlist_ui`) must stay green; run the first two under `xvfb-run` in the worker image.

## Where to look

- `show dialog_window_impl`, `show fit_height`, `show needs_resize`, `show DialogFit` in `app/crates/drydock/src/dialog.rs` (the `scroll_id` temp data and the `ui.scope` / outer `ScrollArea` measuring block)
- `show cut_list_ui`, `show cut_list_window` in `app/crates/drydock/src/cutlist_ui.rs`
- `egui::UiBuilder` / `ui.scope_builder` with `max_rect`, and `ScrollArea::auto_shrink` (egui docs, via `show <name> egui` for the registry source)
- Test helpers in `tests/dialog_fit_scroll_x11.rs`: `dialog_height`, `find_window`, `height`, `table`
