# m14-board-restock: boards and panels follow their stock item

Today `Model::set_stock_item` refuses (`StockInUse`) any change to the thickness, a board's
width or a sheet's length or width while a board or panel is made from the item
(`docs/specs/m14-board-kernel.md`, "What values change elsewhere"). This task makes the
change go through: the item is edited and every board and panel definition made from it
follows, in the same edit (so one undo step):

- a board's width and thickness follow the stock where its `rip` / `planed` value is `None`
  (the stock default); a set value stays when it still fits, and becomes `None` (full width
  or thickness) when the new stock is narrower or thinner than it;
- a panel's thickness is always the sheet's; a panel longer or wider than the new sheet is cut
  down to the sheet's length or width;
- each definition's box is regenerated **in place**: the same definition, vertex, edge and
  face ids, so its instances, their transforms and any face paint stay;
- definitions whose values come to match after being cut down are merged into the one with
  the lowest id (identical boards still share one definition);
- freeform parts (no values) keep their geometry and their "made from" link, so the cut
  list's oversize warning shows them against the new size.

Changing the item's **kind** (board to sheet or back) is still refused with `StockInUse`
while a board or panel is made from it. The UI needs no change: the Stock window already calls
`set_stock_item` and pushes its edit as one undo step.

## Already on the branch (skeleton)
- `board.rs`: `restock_params` (stub, `unimplemented!`); its doc comment is part of this spec.
- Doc comments of `ModelError::StockInUse`, `ModelError::BadBoard` and
  `Model::set_stock_item` already describe this task.
- `tests/board.rs`: the old size-refusal test is now `a_stock_item_in_use_by_boards_keeps_its_kind`
  (kind changes only; size changes moved to the new tests).

## To do

### `restock_params(params, item)` (`board.rs`, pure)
- Board values and `item.kind` is `StockKind::Board { width, .. }`: `rip: Some(r)` with
  `r > width + LINEAR_TOL` becomes `None`; `planed: Some(p)` with `p > item.thickness +
  LINEAR_TOL` becomes `None`. Anything within the tolerance stays exactly as given.
- Panel values and `item.kind` is `StockKind::Sheet { length, width }`: `length >
  sheet length + LINEAR_TOL` becomes exactly the sheet's length; the same for `width` against
  the sheet's width. Never swapped, even when swapping would make it fit.
- The stock id, `length` of a board, and the end cuts never change. Values of the wrong kind
  for the item come back unchanged (equal to `params`).

### The `SetStock` record (`apply_stock_record`)
Replace the current size check. After the existing checks (missing stock, `item_checks`,
`Mismatch`), with *D* = the definitions that have values (`StockItems::boards`) and are made
from `id`:
1. *D* is not empty and the kind changes (`StockKind::Board` vs `StockKind::Sheet`):
   `StockInUse(id)`.
2. some definition in *D* has values that don't fit `to`, by exactly `board_size`'s rules
   with `to` in place of the stored item (including the end-cut check): `BadBoard`.
Then store `to`. The record doesn't look at geometry. Suggested: move the body of
`board_size` after the stock lookup into a private helper that takes `&StockItem`, and use it
from both places. `stock_size_changed` is then unused: remove it.

### `Model::set_stock_item(id, item, log)` (`stock_items.rs`)
Checks first, as today: `MissingStock`, `item_checks`'s errors; unchanged item: `Ok`, nothing
appended. When no definition made from `id` has values, it appends the one `SetStock` as
today. Otherwise, with *D* = those definitions in ascending id, append and apply, in this
order (all in a local `ModelEdit`; on any error undo it with `apply_edit(local.inverse())`,
return the error, append nothing):

1. **Off.** For each definition in *D*, ascending: if its body is not a box (it does not have
   exactly 8 vertices, 12 edges and 6 faces) it is **turned freeform** (`turn_freeform`: one
   `SetBoard { from: Some(values), to: None }`) and leaves *D*. Else if `restock_params(values,
   &item) != values` (it will be **cut down**), one `SetBoard { from: Some(values), to: None }`
   too, and it stays in *D*.
2. **The item.** One `SetStock { id, from, to: item }` (its record checks give `StockInUse`
   and `BadBoard`).
3. **On.** For each cut-down definition, ascending: one `SetBoard { from: None, to:
   Some(restock_params(values, &item)) }`.
4. **Merge.** Going through *D* in ascending id with the new values: a definition whose
   values match (`params_match`) those of an earlier one that stays is **merged** into the
   first such one (so the lowest id stays); otherwise it stays. Then for each merged
   definition, ascending: every instance of it (`Model::instances_of`, in its order) gets one
   `set_instance` that changes only `definition` to the one it merges into (transform, name,
   material and instance id stay); then it is removed exactly as `set_board_params` removes
   the definition an instance left (delete its curves, faces, edges and vertices in one
   `edit_geometry`, reset its face material entries, `remove_definition`), or, when its body
   has instances or guides (so it can't be removed), turned freeform instead. Factor that
   removal out of `set_board_params` into a private helper rather than copying it. Merged
   definitions leave *D*.
5. **Regenerate.** For each definition left in *D*, ascending: the new corners are
   `board_corners(board_size(values), ends)` (a panel: `[EndCut::SQUARE; 2]`). Its 8 vertices,
   taken in ascending vertex id, are the box's corners in `board_corners` order (that is how
   `board_definition` inserted them, and the native file keeps ids). In one `edit_geometry`
   on its body, `Context::set_vertex_position` for each vertex whose position changes
   (exact `!=`), ascending vertex id. A box whose corners don't change appends nothing.

Why step 1 and 3 go through `None`: on undo the records run backwards, and a `SetBoard` back
to the old values must only be checked once the old item is back. Going through `None` keeps
every record valid in both directions (no record check is relaxed for this).

Freeform definitions made from the item (no values), and definitions made from other items,
are not touched at all.

### What stays
- `set_board_params`, `board_definition`, `turn_freeform`, `remove_stock_item` and the native
  format don't change (no new records; the regenerated boxes and new values save as before).
- `Model::validate` stays clean; every board's box keeps 8 vertices, 12 edges, 6 faces and
  stays a clean solid.

## Tests (on the branch)
- `tests/board_restock.rs`: `restock_params` for boards and panels; boards following a thicker
  and wider item (two sharing a definition, a planed one, a ripped one, a nested instance);
  ids and face paint kept; only moving vertices get records; the record order with a cut-down
  board; panels following sheet thickness and cut down to a smaller sheet; merging (lowest id
  stays, instances repointed, guides make it freeform instead); undo and redo of a restock
  with boards and a panel, and of one that cuts down a mitered board; end cuts that would meet
  refuse the change; a reshaped board turned freeform; freeform parts untouched and flagged
  oversize in the cut list; the `SetStock` record's checks; a native file round trip.
- `tests/board_restock_props.rs`: any sequence of adds, value changes, freeform turns and stock
  item edits keeps every board's box equal to its values (vertex by vertex), leaves no two
  board definitions with matching values, and undoes and redoes exactly.
- `tests/board.rs`: `a_stock_item_in_use_by_boards_keeps_its_kind`.

Run `run-tests -p drydock-kernel --test board_restock --test board_restock_props --test board`,
then all of `run-tests -p drydock-kernel` and `run-tests -p drydock --test stock_ui`: no other
test may change.

## Where to look
- `board.rs`: `restock_params` (stub), `Model::board_size`, `params_match`, `board_corners`,
  `EndCut::SQUARE`, `Model::set_board_params` (the removal to factor out),
  `Model::turn_freeform`, `Model::apply_board_record`, `Model::board_definitions`.
- `stock_items.rs`: `Model::set_stock_item`, `apply_stock_record` (the `SetStock` arm),
  `stock_size_changed`, `item_checks`, `StockItems::boards`, `Model::made_from`,
  `Model::made_from_stock`, `StockKind`, `StockItem`.
- `model.rs`: `Model::edit_geometry`, `Model::set_instance`, `Model::instances_of`,
  `Model::instance_location`, `Model::apply_edit`, `ModelEdit::inverse`, `ModelError`.
- `topology.rs`: `Context::set_vertex_position`, `Record::MoveVertex`.
- Test helpers: `tests/cutlist_common/mod.rs` (`paint_front`, `material`, `guide_point_in`,
  `polyline_in`, `place`, `definition`).
