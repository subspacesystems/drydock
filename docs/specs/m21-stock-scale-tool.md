# m21-stock-scale-tool: the Scale tool resizes a board or panel by its ends

With one board or panel selected, the Scale tool offers handles at its ends instead of the box: a
board's length, a panel's length and width. Dragging one changes the **stored** size, so Entity
Info and the cut list agree, and a typed amount is a length to add or take off, not a factor.
Everything else selected keeps the box exactly as it is now (#93).

The kernel part is done: `Model::aligned_ends`, `AlignedEnds::resizes`, `Model::resized_part` and
`Model::resize_parts`. This task is the tool on top of them. All the wiring is in place too; fill
in the `unimplemented!` functions in

- `app/crates/drydock-kernel/src/tools/resize.rs`: the tool, no pointer or window;
- `app/crates/drydock/src/editor/resize_tool.rs`: from the pointer to points, texts;
- `overlay::resize_grips` in `app/crates/drydock/src/overlay.rs`;

and write the guide and README text. The doc comments there are part of this spec; don't change
the signatures. `editor.rs`, `app.rs`, `app/overlays.rs`, `app/status_bar.rs` and
`editor/scale_tool.rs` already call these functions and need no change. Many editor tests panic
until `ResizeTool`'s `drag` and `cancel` are written, so start with the kernel file.

## The kernel tool
`ResizeTool` holds at most a drag and the last finished resize; give it the private fields it
needs. All of it is in the coordinates of the body the part is in.

- **`grips`** is the only rule for which handles show: `aligned_ends` of the one selected
  instance. It gives nothing for a part that isn't a board or panel. Two or more things selected
  give nothing (a later task adds several parts, which is why a `Resize` works on every end of
  its grip: never assume one).
- **`move_to`**: the distance is `(point - grip.center) · grip.out`; the change asked for is that,
  or twice that about the centre. If `resized_part` accepts it for every part, it becomes the
  drag's `change`. If not, `change` stays what it was, but remember the amount asked for: it still
  gives the direction for typing. A point that isn't finite changes nothing.
- **`click`**: `move_to` first, then commit the change **asked for**. If the model refuses it,
  return `TooShort` (asked for less) or `TooLong` for `BadBoard`; the drag goes on.
- **`typed`**: `parse_length` with `target.unit`. The amount counts as shorter when the change
  asked for is negative, else as longer; a minus sign flips that. `about_center` is the drag's
  latest. At most `LINEAR_TOL` either way: `Ok`, nothing happens. Refused: as for a click.
- **Typed right after a resize** (`last`): undo that step and do the resize again with the new
  amount, the same grip and the same `about_center`; the direction is that of the last change. If
  it is refused, redo the old step. As in `ScaleTool::retype_last`, but recognise the step by
  `UndoStack::state` (with nothing to redo), not by the undo count: another step may have taken
  its place.
- **Commit**: `resize_parts` into one `ModelEdit`, pushed as one step named `LABEL`.
- **`outline`**: the edges of `board_shape`'s faces, each once. It gives the real shape with its
  end cuts; stretching the old lines would bend the cuts.

## The editor
- **`resizes`** decides which half of the Scale tool gets an event; see its doc comment. The
  hooks in `scale_tool.rs` ask it.
- **Hover and grab**: the handle whose projected `center` (`to_world`, then the view's projector)
  is nearest the cursor, within `SNAP_RADIUS_PX`; the first of equals. Grabbing clears the
  message and replaces `self.scale` with a new `ScaleTool`, so that its last scale can't be
  retyped. A click with no handle near: "Click a handle to scale".
- **Where the cursor is during a drag**: run `infer_with` with no anchor and no lock.
  - `Snap::Endpoint`, `Midpoint` or `OnEdge`: use that point. It is also the hint, unmoved, so
    the mark shows on the thing snapped to.
  - Anything else (a face, the ground, an axis, nothing): no hint, and use the point of the line
    through `grip.center` along `grip.out` nearest the cursor's ray: `closest_on_line` in
    `pushpull_tool.rs` with `body_ray`. `None` there: leave the drag as it is.
- **Modifiers**: Ctrl is about the centre, read at each move and click. Shift does nothing.
- **Preview**: keep `self.resize_segments` equal to the drag's `Resize::preview`, and empty
  without a drag (`preview()` shows them).
- **After a change**: `prune`, no hint, return true. A retyped amount leaves the undo count as it
  was, so compare `UndoStack::state`. The part stays selected.

### Measurement box
With a drag, or else the last resize: the label from this table, and the value
`<change> (<new size>)`, both through `units::format_with`, the change without a sign:
`Longer by`, `1 1/2" (3' 4 7/8")`. A drag without a change yet is `Longer by`/`Wider by`.

| | longer or unchanged | shorter |
|---|---|---|
| length | `Longer by` | `Shorter by` |
| width | `Wider by` | `Narrower by` |

The new size is `part_size` along the axis, plus the change while it is only being dragged. Leave
out the bracket when the grip has more than one end. With neither a drag nor a last resize the
label is `Resize` and the value empty.

Amounts are in the open body's coordinates, as Entity Info's Length is. So inside a group that was
scaled, don't multiply by the group's scale as the other tools' values do.

### Messages
| Error | Message |
|---|---|
| `Parse` | "Not a length" |
| `NotStarted` | "Click a handle first" |
| `TooLong` | `panel_tool::TOO_BIG_TEXT` (only a panel can be too long) |
| `TooShort` | "Can't make it that short"; for the width "Can't make it that narrow" |
| `NotFinite`, `Model` | "Can't resize that" |

A step that succeeds clears the message.

## Guide and README
Plain words for a new user; `drydock-guide/tests/resize_stock_guide.rs` checks the main ones.
- `docs/guide/modify.md`, section Scale: a short paragraph that one selected board or panel shows
  handles for its length (and width) instead of the box, that typed numbers are then lengths, with
  the `1.5` and `Enter` example, and a link to `stock.md`.
- `docs/guide/stock.md`: a new last section `## Resizing with the Scale tool`: which handles
  show, that the other end stays, that the end snaps to corners, midpoints and edges, that Entity
  Info and the Cut List follow, what the measurement box shows, typing longer and shorter, `Ctrl`
  and the total change, and that a panel can't outgrow its sheet.
- `README.md`, the "Woodworking and building" item: "boards and panels resized by dragging their
  ends with the Scale tool".

## Design limits
- The selection alone decides which handles show. No key or button swaps them for others.
- These handles only resize: no moving, turning or skewing.
- Only the selected part changes, one end is dragged at a time, and the amount is used once.
  Nothing about the resize is stored, and sizes stay plain numbers.

## Tests
`drydock-kernel/tests/tool_resize.rs`, `drydock/tests/editor_resize.rs` and
`drydock-guide/tests/resize_stock_guide.rs`. `editor_scale.rs` and the other tests must keep
passing. Run them with `run-tests -p drydock-kernel --test it t_tool_resize`,
`run-tests -p drydock --test it t_editor_resize` and
`run-tests -p drydock-guide --test resize_stock_guide`.

## Where to look
- `drydock-kernel`: `board_ends.rs` (`AlignedEnds`, `PartEnd`, `Model::aligned_ends`,
  `Model::resize_parts`), `board_resize.rs` (`PartAxis`, `PartResize`, `Model::part_size`,
  `Model::resized_part`), `board.rs` (`board_shape`, `Model::board_size`, `PartParams::stock`),
  `Model::stock_item`, `units::parse_length`, `UndoStack::state`, `tools::Target`.
- Patterns: `ScaleTool` in `tools/scale.rs` (`retype_last`); `editor/pushpull_tool.rs`
  (`move_push`, `closest_on_line`); `editor/scale_tool.rs` (`click_scale`, `hovered_handle`,
  `enter_scale`).
- `editor.rs`: `Editor::infer_with`, `body_ray`, `to_world`, `body`, `prune`, `SNAP_RADIUS_PX`.
- `overlay.rs`: `Primitive::Marker`, `Style::HandleHover`, `scale_handles`.
- Test helpers: `World` in `tool_resize.rs` and in `editor_resize.rs`.
