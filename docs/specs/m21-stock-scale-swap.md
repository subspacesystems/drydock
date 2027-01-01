# m21-stock-scale-swap: parts that swap sizes in one scale keep their own definition

A 1 m board along x and a 2 m board along y, scaled together by `2,0.5`, swap lengths. The lengths
come out right, but one board takes the other's paint and both end on a definition that isn't
theirs, so the name and the attributes are wrong too (#93). Each must keep its own, in any order of
the selection.

The cause is in `Model::set_parts_params` (`app/crates/drydock-kernel/src/board_resize.rs`). A
*unit* there is a set of copies that get the same new values. A unit waits while another undone
unit's present definition matches its new values. In a ring every unit waits, so the loop takes the
first one, and that one joins the other's definition although it is about to change.

Only `board_resize.rs` and `board.rs` change. Signatures of public functions stay. `resize_part`,
`resize_parts` and `scale_selection` share the helper, so all three get the fix; where nothing
waits in a ring they behave as now (except for "Left behind" below).

## Definitions about to change
Worked out anew for each unit that is taken. The definition of an undone unit is **about to change**
when both hold:
- every instance of it, in any body, belongs to an undone unit (so no copy stays on it);
- none of its undone units has new values that match its present ones.

A unit never joins a definition that is about to change, other than its own: every lookup made for
it passes those over, also the lookups inside `set_board_params` and `board_definition`. Give those
two and `find_board_definition` a private or `pub(crate)` form that takes the definitions to pass
over, and let the public ones call it with none.

Two definitions may match for a moment while a ring is worked through. That is fine: records don't
check for it, and the other one changes before the edit ends.

## Which unit is next
1. The first undone unit that doesn't wait, as now.
2. If all wait: the first whose new values are found on a definition that is **not** about to
   change. It joins that one.
3. If there is none: a ring. From the first undone unit, go to the unit it waits for, and on, until
   a unit comes up a second time. The units from there on are the ring (those before it only lead
   into it). Do **all of the ring**, one after the other, before going back to 1. Otherwise a third
   part that comes to the same size could take it first.

What is done with a unit stays the same: in place when it is every instance of an untouched
definition and nothing matches, else `set_part_params_one`.

## What comes out
- **A ring of any length**, boards or panels: each part, or set of copies scaled alike, keeps its
  definition with name, paint, attributes and guides.
- **A copy that isn't scaled** (not selected, or selected but not changed by the scale) keeps the
  old definition, and that stays the one for its size. The part that comes to that size joins it
  and takes its paint. The part that leaves it gets a new definition with its paint copied.
- **Copies scaled differently**: the one in the ring keeps the definition, the other gets a new one
  with the paint copied.
- **A part from outside the ring** that comes to the same size joins the ring's definition.
- **Lines drawn on a part**: it gets a clean new definition without paint, as with any new length
  today. The other parts of the ring still keep theirs.

## Left behind
A definition that holds a guide can't be removed when its last instance leaves
(`remove_board_definition`). It would keep its values and match another definition. So when a unit
is done, and the definition it had still has values but no instances, call `turn_freeform` on it if
another undone unit's new values match it, or another definition does. In all other cases leave it
as it is now, so a single `resize_part` doesn't change.

This also holds without a ring: the next part no longer joins the definition left behind.

## Also
- All of it is in the one edit: it undoes and redoes exactly, and an error still changes nothing.
- The doc comment of `set_parts_params` is wrong: on an error it undoes its own changes and appends
  nothing to `log`. Say that.
- No change to the guide or the README.

## Tests
- `run-tests -p drydock-kernel --test it t_board` (the new ones are in `tests/board_swap.rs`)
- `run-tests -p drydock-kernel --test it t_tool_scale`

`when_both_sizes_stay_in_use_each_part_joins_the_other_definition` passes already; keep it so.

## Where to look
- `board_resize.rs`: `Model::set_parts_params`, `Model::set_part_params_one`.
- `board.rs`: `params_match`, `Model::find_board_definition`, `Model::board_definition`,
  `Model::set_board_params`, `Model::remove_board_definition`, `Model::turn_freeform`,
  `Model::board_shape_is_untouched`.
- `model.rs` (use `show`, it is long): `Model::instances_of`, `Model::instance_location`.
- Test helpers in `tests/board_swap.rs`: `scale`, `assert_sound`, `orders`, `lay`, `paint`.
