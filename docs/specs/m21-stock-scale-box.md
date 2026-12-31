# m21-stock-scale-box: box scaling updates the stored sizes of boards and panels

When several boards don't line up, or something else is selected too, the Scale tool shows its box
and stretches each board's transform. The board looks longer, but its stored length (Entity Info)
stays what it was. From now on the change along a board's length, and along a panel's length and
width, goes into the **stored** size. Across a board's width, or through the thickness of either,
the box stretches the part as before (#93).

Write the three `unimplemented!` functions in `app/crates/drydock-kernel/src/board_scale.rs`, and a
paragraph in the guide. Their doc comments are part of this spec; don't change the signatures. The
wiring is done: `ScaleTool` calls `scale_selection`, and the editor draws `part_lines` and has the
message for a refusal. Many Scale tests panic until `scale_selection` is written.

## What a part gets (`Model::scaled_part`)
Let `t` be the part's transform, `after = matrix * t`, and take the length column (x) and for a
panel also the width column (y).

- **The scale changes an axis** when `|after column| / |t column|` differs from 1 by more than
  `STRETCH_TOL`. Any other axis keeps its stored value and its column of `after`, bit for bit, even
  when the part was stretched there before.
- **On a changed axis** the new stored size is `old stored size * |after column|`: the whole
  stretch goes in, also what an earlier scale left. The column becomes unit length, in the same
  direction, so a mirrored part stays mirrored. `stretch` in `board_resize.rs` does both.
- **The origin** (w column) is that of `after`. So both ends, at their long points, are where the
  box puts them.
- **End cuts** keep their stored angles: 45 stays 45.
- **A board at an angle** to the box leans, as before. Its columns are then no longer square to each
  other; leave that, and only take the length out.

`board_size` checks the new values (a panel past its sheet, cuts that meet). Don't check when no
axis changes: a panel that already is too long can still be scaled across.

## The whole selection (`scale_selection`)
Only instances **selected themselves** count as parts. A group or component with boards inside is
scaled as a whole, and the values inside it don't change.

1. Work out `scaled_part` of every selected part on the unchanged model, but report a refusal only
   after `transform`'s own checks.
2. Do what `transform::transform` does to the selection, without pushing an undo step. Split its
   body into a `pub(crate)` function that returns the edit (`None` when nothing changes, as for the
   identity: then there is nothing more to do). `transform` itself keeps doing exactly what it does:
   Flip and others use it and must not touch stored sizes.
3. Give the parts with a changed axis their new values and transforms, in the same edit.
4. Push one undo step. On any error put the model back.

### Which definition a part gets
The rules of `resize_part` and `resize_parts`, with both sizes of a panel changed **at once**:

- All copies of a definition that are scaled alike keep it, with its name, paint and attributes.
- A part never joins a definition that is itself about to change (parts of 1, 2 and 4 m scaled by 2
  each keep their own definition and paint).
- A panel never passes through a size that only has its new length: it could pick up another
  panel's paint there. So don't call `resize_parts` for the length and then for the width.
- A copy that isn't selected keeps the old definition.
- Lines drawn on a board are lost when it gets a new length, as with a resize.

`resize_parts` already does this for one axis. Take that part of it (the units, their order, the
in-place change) out into a `pub(crate)` helper in `board_resize.rs` that takes
`&[(InstanceId, PartParams)]` and gives each instance its new values without touching transforms.
Then `resize_part`, `resize_parts` and `scale_selection` each call it and set their transforms
afterwards. What the first two do stays the same, and their tests must keep passing.

A shared definition's size may differ from the one asked for by `LINEAR_TOL`. That is fine here:
the origin still stays exact and the far end takes the difference.

## Guide
`docs/guide/stock.md`, section "Resizing with the Scale tool": a paragraph about the box, in plain
words for a new user. `drydock-guide/tests/resize_stock_guide.rs` checks the main ones.
- The box gives the selected boards their new length and panels their length and width, in Entity
  Info and the Cut List too; end cuts keep their angle.
- Across a board's width, and through the thickness, it stretches the part and leaves its values.
- If a panel would outgrow its sheet, or a board be too short for its cuts, nothing is scaled and
  the status bar says so.
- "Lines you drew" on a board go when it gets a new length.
- Boards inside a selected group are stretched with it and keep their values; open the group to
  scale them there.

## Design limits
- The selection alone decides whether the box or the ends' handles show; nothing here changes that.
- Only the selected parts change: never look for others near them or lined up with them.
- Sizes stay plain numbers, and nothing about the scale is stored.

## Tests
- `run-tests -p drydock-kernel --test it t_board` (the new `board_scale.rs` and
  `board_scale_props.rs`, and the ones for resizing)
- `run-tests -p drydock-kernel --test it t_tool_scale` and `run-tests -p drydock-kernel --test it
  transform`
- `run-tests -p drydock --test it t_editor` (the new one is `editor_scale_stock.rs`)
- `run-tests -p drydock-guide --test resize_stock_guide`

## Where to look
- `board_scale.rs`: `STRETCH_TOL`, `is_part` and the functions to write.
- `board_resize.rs`: `stretch`, `column`, `with_axis_length`, `resized_transform` (with
  `Hold::Start` it only normalises the column), `Model::resize_part`, `Model::resized_part`.
- `board_ends.rs`: `Model::resize_parts`.
- `transform.rs`: `transform`, `rollback`.
- `tools/resize.rs`: `outline`. `select.rs`: `instance_segments`.
- `board.rs`: `PartParams`, `params_match`, `Model::board_params`, `Model::board_size`,
  `Model::find_board_definition`, `Model::set_board_params`.
- `model.rs` (use `show`, it is long): `Instance`, `Model::instance_location`,
  `Model::set_instance`, `ModelEdit`, `UndoStack::push`.
- Test helpers: `scale`, `refused` and `assert_sound` in `tests/board_scale.rs`.
