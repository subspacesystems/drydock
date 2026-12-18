# m14-cursor-unstick: the pointer goes back to the arrow over panels and dialogs

Tyrel (#59): in the side panels the pointer keeps whatever it last was (text cursor, up-down
resize, a tool's image) instead of the arrow.

## Cause

`apply` in `app/crates/drydock/src/cursor_set.rs` installs a plugin (`StickyCursorOutput`) that copies
each frame's final cursor icon and image back into the context's output, so the next frame starts
with them. A frame in which no widget asks for a cursor then keeps the previous one. It was added
only so the m12 tests could read `h.ctx.output(..)` after `run()`.

## Change

1. Delete `StickyCursorOutput` and the `ctx.add_plugin(StickyCursorOutput)` call in `apply`. Nothing
   in the cursor-set code may carry one frame's cursor into the next. Keep everything else in
   `apply` as it is (it still sets the image explicitly, `None` included).
2. Nothing else in the app may depend on the sticky copy: search for other readers of
   `ctx.output(..)` cursor fields (there should be none outside the tests).
3. The vendored `egui-winit` (`app/vendor/egui-winit/src/lib.rs`, `apply_cursor`) was checked: after
   a custom image it resets `current_cursor_icon` to `None`, so going back to `Default` is applied
   to the window. Leave it unchanged (it needs a real window, so there is no unit test for it).

## Tests (already written, `app/crates/drydock/tests/cursor_set.rs`; do not edit)

- The m12 tests read the cursor from the harness's last frame output (`h.output().platform_output`).
- New: text cursor then empty panel space gives `Default` and no image; a Line image over the
  viewport, then the pointer into the panel gives no image and `Default` (also over the text field
  and back); the panel's resize edge then empty space gives `Default`; the source holds no plugin.

Run `run-tests -p drydock --test cursor_set` and keep the rest of the drydock tests green.

## Where to look

- `cursor_set::apply`, `StickyCursorOutput` (`show cursor_set::apply`)
- `app.rs`: the viewport's cursor code around `cursor_set::apply(` (already clears the image when the pointer is off the viewport)
- `egui_kittest::Harness::output` (last frame's `FullOutput`, `platform_output.cursor_icon`/`cursor_image`)
- tests: `scene`, `shown` in `tests/cursor_set.rs`
