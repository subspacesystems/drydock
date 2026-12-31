# m21-stock-scale-many: the Scale tool resizes several boards and panels from their aligned ends

With several boards or panels selected, the Scale tool offers a handle on each side where **all**
their ends line up (one, or both; a panel's sides too). Dragging it or typing changes every part
by the same distance, and each part's opposite end stays where it is. Snapping, typed amounts,
Ctrl and undo are as for one part (`docs/specs/m21-stock-scale-tool.md`). If they don't all line
up, or anything that isn't a board or panel is selected too, the box grips show as now (#93).

## What to change
The kernel already does the work: `Model::aligned_ends`, `AlignedEnds::resizes` and
`Model::resize_parts` take any number of parts, and `ResizeTool` already works on every end of
its grip.

- `drydock-kernel/src/tools/resize.rs`, `grips`: a selection of one or more instances and nothing
  else gives their `aligned_ends` (which is empty when one isn't stock). Any other selection
  gives nothing. A part that refuses an amount already holds all of them: keep that.
- `drydock/src/editor/resize_tool.rs`, words that depend on the parts:
  - The label and the "too short" message name the width ("Wider by", "Narrower by", "that
    narrow") only when **every** end of the grip is a width. Lengths, or lengths and widths
    together, say "Longer by", "Shorter by", "that short", whatever the order of selection.
  - With several ends the measurement value is the change alone (already so).
  - `resize_hint` before a drag, with more than one thing selected: "Drag a handle to resize the
    parts." With one, `HINT_START` as now.
- Doc comments that say "one board or panel" or "the part".

## Guide and README
Plain words for a new user; `drydock-guide/tests/resize_stock_guide.rs` checks the main ones.
- `docs/guide/modify.md`, section Scale: say that several selected boards or panels whose ends
  line up are resized together from those ends.
- `docs/guide/stock.md`, section "Resizing with the Scale tool": a paragraph for several parts.
  A handle shows on each side where all their ends line up; dragging or typing changes each part
  by the same amount and the other ends stay; if they don't line up, or something else is
  selected too, you get the usual box.
- `README.md`, the "Woodworking and building" item: add that several parts can be resized at once
  from ends that line up (use the words "ends that line up").

## Design limits
As for one part: the selection alone decides which handles show (no key swaps them); handles only
resize; only selected parts change, never others found by a region or plane; one handle at a
time; nothing about the resize is stored.

## Tests
`drydock-kernel/tests/tool_resize_many.rs`, `drydock/tests/editor_resize_many.rs`, the two new
tests in `resize_stock_guide.rs`. `tool_resize.rs` and `editor_resize.rs` must keep passing. Run
`run-tests -p drydock-kernel --test it t_tool_resize`,
`run-tests -p drydock --test it t_editor_resize` and
`run-tests -p drydock-guide --test resize_stock_guide`.

## Where to look
- `tools/resize.rs`: `grips`, `Resize`, `ResizeTool`.
- `editor/resize_tool.rs`: `axis_of`, `message`, `resize_hint`, `resize_measurement`,
  `run_resize`.
- `board_ends.rs`: `AlignedEnds`, `PartEnd`, `Model::aligned_ends`. `board_resize.rs`:
  `PartAxis`.
- Test helpers: `World` in `tool_resize_many.rs` and `editor_resize_many.rs`.
