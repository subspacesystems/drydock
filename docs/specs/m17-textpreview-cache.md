# m17-textpreview-cache: recompute the 3D text preview only when its inputs change

`Editor::text_preview` runs on every painted frame and tessellates the text
(`drydock_dae::text_outline`) each time. Keep what it made and reuse it. Nothing the user sees
changes: the segments are the same as before, in the same order.

## What is kept

Both live in `TextCache` (`app/crates/drydock/src/editor/text_cache.rs`, a `RefCell` field of
`Editor`, since painting has only `&Editor`). One entry of each is enough.

1. **The outline**, keyed on the text and the size handed to `text_outline` (`options.size_m`
   divided by the open context's `uniform_scale`). The tolerance stays `size / 200.0`. It
   outlives the pending text: beginning the same text again reuses it. `click_text` takes its
   outline from here too.
2. **The preview's segments**, keyed on everything they are made from: `model.cache_key()`
   (the model's identity and revision), the open body, the open context's world transform, the
   text, the size, and the hover face and point. Height and mode are not inputs.

So moving the cursor places the kept outline again without tessellating, and a repaint with
nothing changed does neither. Compare floats exactly.

A preview that is empty because no text is pending, the cursor is over no face, or the context
is stretched unevenly returns early as today and counts nothing. A face that no longer exists
gives an empty preview, never the old segments.

## Counters

`Editor::text_outlines_built()` counts calls of `text_outline` (from the preview or the click);
`Editor::text_previews_built()` counts the times the segments were built from an outline and a
frame. Both are already declared and start at 0; count them.

## Timings

`tests/text_preview_cache.rs` has an ignored test, `time_a_repainted_preview`. Run it
(`cargo test --release -p drydock --test text_preview_cache -- --ignored --nocapture`) once
**before** changing `text_preview` and once after, and add a short `## After
m17-textpreview-cache` section at the end of `docs/performance.md` with both lines of numbers
(date, release build), in the style of the sections there.

## Not part of this task

Caching the text frame on its own, and any change to hover picking or painting.

## Where to look

- `Editor::text_preview`, `Editor::click_text`, `TextState`, `Editor::world`, `Editor::body`,
  `Editor::to_world` (`app/crates/drydock/src/editor.rs`)
- `TextCache` (`app/crates/drydock/src/editor/text_cache.rs`)
- `text_outline`, `TextOutline` (`drydock-dae`); `text_frame`, `place_loops`
  (`app/crates/drydock/src/text_tool.rs`); `uniform_scale` (`clearance_offset.rs`)
- `Model::cache_key`
- Tests: `World` in `app/crates/drydock/tests/text_preview_cache.rs`
