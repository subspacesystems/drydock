# m21-stock-ends-kernel: ends that line up, and resizing several parts together

With several boards or panels selected, the Scale tool will offer a grip on each side where all of
them end in one plane, and drag those ends together. This adds the two kernel operations it needs:
find those sides, and resize the parts in one edit. No tool or UI changes here.

Fill in the three `unimplemented!` functions in `app/crates/drydock-kernel/src/board_ends.rs`. The
types and doc comments there are part of this spec; don't change the signatures. You may add
`pub(crate)` helpers to `board_resize.rs` (or move code of `resize_part` into them), but what
`resized_part` and `resize_part` do stays the same, and their tests keep passing.

## A part's ends
A board has two ends, across its length; a panel has four, across its length and its width. In the
coordinates of the body the part is placed in, with `u` the unit column of the transform for that
axis:

| End | Plane through | `out` | `hold` |
|---|---|---|---|
| at the full size | the origin plus the axis column times the stored size | `u` | `Hold::Start` |
| at 0 | the origin (the transform's w column) | `-u` | `Hold::End` |

- A cut end is at its long point, which is that same plane. The cut angle doesn't matter.
- The column isn't normalised for the position, so a stretched part counts with its real size.
- A part is **skewed** when any two of its three unit columns have a dot product above
  `ALIGN_ANGLE_TOL` either way. It has no ends.

## `Model::aligned_ends`
Drop repeats from `parts`, then return an empty list for the cases in the doc comment. Then for each
end of the **first** part, in the documented order, look for the end of every other part whose `out`
differs from the first part's by at most `ALIGN_ANGLE_TOL` (length of the difference).

- The side counts only if **every** part has such an end, and the positions of all of them along the
  first part's `out` lie within `ALIGN_TOL`: the largest less the smallest, not each against the
  first. Three out of four is no side.
- Opposite directions never match: a board that stops where the next one starts isn't lined up.
- A panel's width can line up with another part's length.
- `out` is the first part's. `ends` has one entry per part, in the order given.
- `center`: take the four corners of each part's box at that end (the full width and thickness,
  cuts ignored). Measure them along the first part's three unit columns; the center is halfway
  between the smallest and the largest on each.

One part alone gives all its ends: two for a board, four for a panel.

## `AlignedEnds::resizes`
One `PartResize` per end, in order: the end's `axis`, `change`, and as `hold` the end's own, or
`Hold::Center` with `about_center`.

## `Model::resize_parts`
Check everything before changing anything: first a repeated instance (`BadBoard`, whatever the
changes are), then `resized_part` for each part in the order given. After that leave out the parts
whose change is at most `LINEAR_TOL`.

Each part gets the size and place `resize_part` gives it. Calling that in a loop is nearly right,
but goes wrong in two ways, so work in **units**. A unit is the parts that share a definition now
and whose new values (from `resized_part`) match (`params_match`).

1. **All copies resized alike keep their definition.** In a loop the first copy leaves for a new
   definition and the old one goes, with its name (the cut list shows it), attributes and guides.
   So when a unit is every instance of its definition anywhere (`instances_of`, asked when the
   unit's turn comes), no definition has the new values yet, and the shape is untouched
   (`board_shape_is_untouched`): change the definition once in place, as `resize_part` does for an
   only copy, then set each instance's transform for its own `hold`. Otherwise call `resize_part`
   for each part of the unit.
2. **Order.** With 0.5 added to parts of 1.0 and 1.5, the first would join the 1.5 definition and
   take its paint, though that part is about to become 2.0. So a unit waits while another unit that
   isn't done, of a **different** definition, still has present values matching this unit's new
   ones. Take the first unit that needn't wait. If all wait on each other (only stretched parts can
   do that), take the first one: sizes and places still come out right.

It is one edit: collect records in a local `ModelEdit`, append it to `log` at the end, and on an
error apply its inverse and leave `log` alone. The caller names and pushes the undo step.

## Design limits
Only the parts the caller names are measured or changed: never look for others near them or lined
up with them. Sizes stay plain numbers, and nothing about the ends or the resize is stored.

## Tests
`tests/board_ends.rs` and `tests/board_ends_props.rs` (already listed in `tests/it.rs`). Run them
and the ones for a single part with `run-tests -p drydock-kernel --test it t_board_ends` and
`run-tests -p drydock-kernel --test it t_board_resize`.

## Where to look
- `board_ends.rs`: `AlignedEnds`, `PartEnd`, `ALIGN_TOL`, `ALIGN_ANGLE_TOL` and the functions to
  write.
- `board_resize.rs`: `Model::resize_part` (the in-place case and the rollback), `resized_transform`,
  `Model::resized_part`, `PartResize`, `Hold`, `PartAxis`.
- `board.rs`: `params_match`, `board_shape`, `PartParams`, `Model::board_params`,
  `Model::board_size`, `Model::find_board_definition`, `Model::board_shape_is_untouched`,
  `Model::move_board_corners`.
- `model.rs` (use `show`, it is long): `Instance`, `Model::instance_location`,
  `Model::instances_of`, `Model::set_instance`, `ModelEdit`.
- `stock_items.rs`: `StockRecord::SetBoard`, `StockItem::profile`.
