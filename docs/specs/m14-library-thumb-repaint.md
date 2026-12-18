# m14-library-thumb-repaint: library results repaint the Library window

Sign-off finding: with Tools > Library open and the mouse untouched, the result rows show but
the thumbnail boxes stay empty; moving the mouse over the window shows all of them at once. The
thumbnails were decoded, but no frame was drawn. The Library is a dialog in its own OS window
(`dialog_window` makes one viewport per dialog), and the worker threads call
`ctx.request_repaint()`, which repaints only one viewport (the one active when it is called), not
the Library's.

## Behaviour

- `library_panel::LIBRARY_TITLE` ("Library") is the dialog's title; `library_window` uses it.
- `library_repaint_ids()` returns `[ViewportId::ROOT, dialog_viewport_id(LIBRARY_TITLE)]`: the
  main window (it polls the panel for fetched items) and the dialog's viewport.
- `request_library_repaint(ctx)` calls `ctx.request_repaint_of(id)` for each of them. It is safe
  from any thread.
- Every worker in the Library calls it when it finishes, after sending its result:
  `ThumbCache::spawn` (`library_thumbs.rs`), `LibraryPanel::search` and `LibraryPanel::fetch`
  (`library_panel.rs`). No other `request_repaint()` remains in those workers.
- Nothing else changes: no polling timer, no keep-alive repaint.

## Tests (already written; do not edit)

- `tests/library_repaint.rs`: the ids; `request_library_repaint` from a thread; a decoded
  thumbnail, a finished search and a finished fetch each make the recorded repaint requests
  (`set_request_repaint_callback`) include both viewports. These fail with plain
  `request_repaint()` because a worker's request names only one viewport.
- `tests/library_repaint_x11.rs`: real window, skipped without `DRYDOCK_GUI_TESTS`. A probe app
  with a dialog titled `LIBRARY_TITLE` and no keep-alive repaint is drawn again after a worker
  calls `request_library_repaint`. Run it in the worker image under `xvfb-run`; this host has no
  Xvfb. The oracle runs it.

## Where to look

- `library_panel::library_repaint_ids`, `request_library_repaint`, `LIBRARY_TITLE`: skeletons
  (`unimplemented!`) to fill in.
- `library_thumbs.rs`: `ThumbCache::spawn`. `library_panel.rs`: `LibraryPanel::search`,
  `LibraryPanel::fetch`.
- `dialog::dialog_viewport_id`, `dialog::dialog_window`.
- egui: `Context::request_repaint_of`, `Context::set_request_repaint_callback`.
- Test helpers: `recording_context`, `wait_for_both` in `tests/library_repaint.rs`; `world`,
  `png` in `tests/library_common`.
