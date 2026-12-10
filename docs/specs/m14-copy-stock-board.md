# m14-copy-stock-board: copies keep "made from" and board values

`m14-stock-items` lets a definition be "made from" a stock item, and `m14-board-kernel` /
`m14-end-cuts` give board and panel definitions their values (`PartParams`: stock, length,
rip, planed thickness, end cuts; a panel's length and width). `m14-copy-source-attr` made
every copy path carry sources and attributes. This task does the same for "made from" and the
values: a board pasted into another model, or brought in by component import, must still be
that board, made from an equal stock item. Same-model copies already share the definition and
must keep doing so.

All copy paths are in `crates/drydock-kernel/src/copy.rs`. The only other change is the new
`stock_items::unique_stock_name` (skeleton on this branch).

## Rules

### Stock items come along
- **`extract`:** the clipboard model gets every stock item that a definition it copies is made
  from, as an exact copy under the source's id (apply
  `ModelRecord::Stock(StockRecord::AddStock(id, item))`, as `extract` already does for
  materials with `AddMaterial`). Stock items no copied definition is made from stay behind.
  A stock item's `material` comes along too: add it to the set of materials the clipboard
  copies, even when nothing is painted with it. Then each copied definition gets the source
  definition's "made from" and its values (below), right after its source and attributes.
- Loose geometry (edges and faces, no instance) brings no stock item.

### Matching stock items on paste and import
Write it once, like `map_materials`, and use it in `insert_inner` and `import_component`,
right after `map_materials` (it needs the material map). For each clipboard stock item, in
ascending id order, first map its `material` through the material map; call that the mapped
item. Then:
1. if the model has a stock item under the same id that is equal (`==`) to the mapped item,
   use it;
2. else the first stock item of the model (ascending id) that is equal to the mapped item;
3. else add the mapped item (`Model::add_stock_item`, same `ModelEdit`) with its name made
   unique by `unique_stock_name`.

`StockItem`'s `==` compares everything: name, nominal, sizes, lengths, grain, material and
`source`. So an item matches only with the same source, and a model's own differently-named
item is never reused for it.

### Made from and values on new definitions
For every definition `insert_inner` or `import_component` adds as a copy of a clipboard
definition, right after its source and attributes:
1. if the clipboard definition is made from stock item `s`, `Model::set_made_from(new,
   Some(map[s]))`;
2. then, if it has values, apply `ModelRecord::Stock(StockRecord::SetBoard { definition: new,
   from: None, to: Some(values with their stock set to map[s]) })` and push the record onto
   the edit (there is no public setter; `Model::board_definition` does the same).

The order matters: `SetBoard` is refused unless the definition is already made from the values'
stock, and `SetMadeFrom` is refused on a board, so made-from goes first. In the clipboard the
values' stock is always the made-from item. The copied box geometry is the same as the
original's; nothing is regenerated.

The new top-level component made by `import_component` gets no "made from" and no values. The
"Clipboard" holder group of `insert_inner` gets none (it is exploded).

### Reuse
The reuse test in `insert_inner` (same id, same info and body, materials and children map to
themselves, same meta) gains one condition: the model's definition is made from the mapped
stock item of the clipboard definition (both `None`, or `Some` and equal after mapping), and
its values equal the clipboard's values with their stock mapped (both `None`, or `==`). So:
- a copy in the same model, where nothing changed, still reuses every component definition and
  adds no stock item;
- after the definition turned freeform, was made from another item, or its stock item was
  renamed or changed since the copy, the paste makes its own definition (and, for a changed
  item, its own stock item), and the original stays as it is.

Not in this task: merging a pasted board with a *different* definition of the target that has
the same values. The pasted definition is its own; `find_board_definition` keeps picking the
lowest id.

### Undo and errors
Everything goes in as records in the same `ModelEdit` as the copy. Undo and redo restore the
model exactly; on any error (a refused paste, say a cycle, or a refused record in
`import_component`) the existing rollback takes the stock items and records out again. Errors
from the setters go out as `CopyError::Model`, and in `import_component` roll back first, as
its other errors do.

## `unique_stock_name(model, base) -> String`
In `stock_items.rs`: `base` trimmed; empty or blank becomes `Stock`; that name if no stock item
has it, else `"<base> 2"`, `"<base> 3"`, ... (the first free one). Same rule as
`paint::unique_material_name` and `component::unique_definition_name`.

## Out of scope
The Stock column and oversize warning in the Tools > Cut List window; merging equal boards
across definitions; any UI or format change.

## Tests (on the task branch)
`crates/drydock-kernel/tests/copy_stock_board.rs` (25 tests, 4 properties):
`unique_stock_name`; what `extract` brings (the items, an item's unpainted material, nothing for
loose geometry); paste into another model (new items, reuse of an equal item under another id,
a same-named different item, matching by source, the item's material matched like other
materials, parts nested in an assembly, groups, a pasted board that still regenerates and shows
its stock in the cut list, a second paste adding no item); paste into the same model (shared
definitions; own copies after a rename, a turn to freeform or a changed made-from); undo and
redo; a refused paste leaving nothing; component import (directly, from a saved file, reusing an
equal item, a source without stock); save and load; properties for paste and import followed
by save and load, a second paste, and copy in place with undo and redo.

Run `run-tests -p drydock-kernel --test copy_stock_board`, then all of
`run-tests -p drydock-kernel`: every other test keeps passing as is (`copy.rs`, `copy_meta.rs`,
`board.rs`, `import_component.rs` included).

## Where to look
- `copy.rs`: `extract`, `insert_inner`, `import_component`, `map_materials`,
  `carry_definition_meta`, `same_definition_meta`, `rollback`, `definition_order`.
- `stock_items.rs`: `StockItem`, `StockId`, `StockRecord`, `Model::stock_item`,
  `Model::stock_items`, `Model::add_stock_item`, `Model::made_from`, `Model::set_made_from`,
  `Model::apply_stock_record`.
- `board.rs`: `PartParams` (and `PartParams::stock`), `BoardParams`, `PanelParams`,
  `Model::board_params`, `Model::board_definition` (how it applies `SetBoard`),
  `Model::apply_board_record`.
- `paint.rs`: `unique_material_name`, `name_with_base`.
- Test helpers in `copy_stock_board.rs`: `shop`, `assert_shop_parts`, `view`, `restocked`,
  `build`, `assert_stock_carried`.
