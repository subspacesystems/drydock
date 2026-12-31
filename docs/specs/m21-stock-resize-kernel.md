# m21-stock-resize-kernel: resize a placed board or panel from one end

The Scale tool stretches the instance's transform, so a board's stored length (Entity Info) stays
what it was. This adds the kernel operation the tool will use instead: make a placed board longer
or shorter, or a panel longer, shorter, wider or narrower, from either end or about the middle, by
changing its **stored** size. No tool or UI changes here.

Fill in the three `unimplemented!` functions in `app/crates/drydock-kernel/src/board_resize.rs`.
The types and doc comments there are part of this spec; don't change the signatures. Other files
need no change: `board.rs` already has the two helpers named below.

## The parts
- `PartAxis::Length` is the definition's x axis, `Width` its y axis. A board has only `Length`.
- A cut end is at its long point: the planes x = 0 and x = length (see `board.rs`'s header).
- `change` is in the coordinates of the body the part is placed in (not the world's), and is the
  total change of the real size, also with `Hold::Center`.

## Real size and stretch
A part may already be stretched: its transform's x, y or z column isn't of length 1 (Scale did
that until now). Call the column's length along the resized axis the *stretch* `s`; treat it as
exactly 1 when it is within 1e-9 of 1, so an ordinary part's columns are never rewritten.

- `part_size` = `board_size(values)` times the three column lengths, component by component.
- A resize takes the stretch along **its own axis** into the stored size: the new stored length is
  `old stored * s + change`, and that column becomes unit length, same direction (so a mirrored
  part stays mirrored). The other two columns are never touched, stretched or not.
- End cut angles stay as stored. (On a stretched board the cut looked steeper than its stored
  angle; after a resize it is the stored angle again.)

## What stays put
With `u` the unit column, `old` the real size before and `new` the size after, move the origin
(the transform's w column) by:

| Hold | Move |
|---|---|
| `Start` | none |
| `End` | `u * (old - new)` |
| `Center` | `u * (old - new) / 2` |

So an unstretched part resized with `Start` keeps its transform bit for bit.

**Use the stored size the part really ends up with for `new`.** Definitions are shared when their
values match within `LINEAR_TOL`, so the definition found may be up to 1e-5 m longer or shorter
than asked. The held end must still stay exactly, and the moving end takes the difference.

## `resized_part`
Values and transform for a preview, using exactly the size asked for. Checks in this order:
1. `UnknownInstance`, then `NotBoard(definition)`.
2. `BadBoard` for `Width` on a board, or a change that isn't finite.
3. A change of at most `LINEAR_TOL` either way: the present values and transform, unchanged, even
   when the part is stretched.
4. The new values through `board_size` (too short, cuts that meet, a panel past its sheet: all
   `BadBoard`). This is on the real size, so a stretched panel can't outgrow its sheet either.

## `resize_part`
The same checks and errors; a change of at most `LINEAR_TOL` appends nothing. Only this instance
changes. No two board definitions may have matching values, so choose its definition like this:

1. **A definition with matching values exists** (`find_board_definition`; it may be the part's own,
   when only the stretch goes away): the instance uses it, as `set_board_params` does, and the
   definition it leaves goes when nothing uses it.
2. **None exists, this is the definition's only instance anywhere, and its shape is untouched**:
   resize the definition in place. One `StockRecord::SetBoard` from the old values to the new, then
   `move_board_corners` with `board_shape`'s corners. Ids, painted faces, name, attributes, source,
   and guides or instances inside all stay (those keep their place in the definition).
3. **Otherwise** `set_board_params` makes a clean new definition. When the old shape was untouched,
   copy its face materials (`FaceMaterials`, both sides and texture maps) to the new definition,
   face by face in id order: both bodies list their faces in `board_shape`'s order. Read them
   before `set_board_params`, which may delete the old definition. When the old shape was not
   untouched (lines drawn on it), nothing is copied: the same clean board as a new length in
   Entity Info gives.

Then set the instance's transform, if it changed; name, material and tag stay.

It is one edit: collect records in a local `ModelEdit`, append it to `log` at the end, and on an
error apply its inverse and leave `log` alone, as `set_board_params` does. The caller names and
pushes the undo step.

## Design limits
Only the instance given changes: never look for other parts near it or lined up with it here.
Sizes stay plain numbers, and nothing about the resize itself is stored.

## Tests
`tests/board_resize.rs` and `tests/board_resize_props.rs` (already listed in `tests/it.rs`). Run
them with `run-tests -p drydock-kernel --test it board_resize`.

## Where to look
- `board_resize.rs`: `PartAxis`, `Hold`, `PartResize` and the three functions to write.
- `board.rs`: `PartParams`, `BoardParams`, `PanelParams`, `Model::set_board_params` (also the
  pattern for the local edit and rollback), `Model::find_board_definition`, `Model::board_params`,
  `Model::board_size`, `board_shape`, `Model::board_shape_is_untouched`,
  `Model::move_board_corners`.
- `model.rs` (use `show`, it is long): `Instance`, `Model::instance_location`,
  `Model::instances_of`, `Model::set_instance`, `Model::set_face_materials`,
  `Body::face_materials`, `ModelEdit`, `ModelRecord::Stock`.
- `stock_items.rs`: `StockRecord::SetBoard`, `StockItem::profile`.
- `geom::LINEAR_TOL`.
