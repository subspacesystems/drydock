# m14-stock-items: stock items in the model, "made from", and the cut list

A woodworker buys boards and sheets. The model now holds **stock items** (a board's
cross-section and the lengths it is sold in, or a sheet's thickness and size, with its grain
and a default material), and any definition can be **made from** one. The cut list names
each part's stock and flags a part bigger than its stock; the materials list counts a part
made from a sheet stock item in sheets and one made from a board stock item in board feet,
whatever its material says. Stock items are saved in the native file (version 10, no new
version number). Later tasks add the Stock window, the Board and Panel tools and the
library's stock (which carries the same facts), so keep everything typed and validated.

## Already on the branch (skeleton)
- `stock_items.rs` (new module `drydock_kernel::stock_items`):
  - `StockId`, `Grain::{Length, Width, None}`, `StockKind::{Board { width, lengths },
    Sheet { length, width }}`, `StockItem { name, nominal, thickness, kind, grain, material,
    source }`, `StockItem::board` and `StockItem::sheet` (done), `MAX_STOCK_LENGTHS` (64).
  - `StockRecord::{AddStock, RemoveStock, SetStock { id, from, to }, SetMadeFrom
    { definition, from, to }}` with `inverse` done.
  - `StockItems` (the storage: items by id, "made from" by definition, the id counter
    `next`) with `PartialEq` ignoring `next`, and `is_empty`. Fields are private to the
    module. Drop the `#[allow(dead_code)]` on `next` once it is used.
  - Stubs (`unimplemented!`): `stock_item_is_good`, and on `Model`: `stock_item`,
    `stock_items`, `made_from`, `made_from_entries`, `made_from_stock`, `add_stock_item`,
    `set_stock_item`, `remove_stock_item`, `set_made_from`, `apply_stock_record`. Their doc
    comments are part of this spec. Remove the `#[allow(unreachable_code)]` on the two
    iterator stubs when you fill them in.
- `model.rs`: `ModelRecord::Stock(StockRecord)` (its `inverse` done), the `stock` field
  compared by `Model`'s `PartialEq`, `stock_store()` / `stock_store_mut()` (crate-private;
  drop their `#[allow(dead_code)]` once used), `apply_record` sends `ModelRecord::Stock` to
  `apply_stock_record`, and new `ModelError`s `MissingStock(id)`, `BadStockItem`,
  `StockInUse(id)`. `Model::apply` already bumps the revision for stock records.
- `cutlist.rs`: the new fields `Part::stock`, `Part::oversize`, `CutRow::stock`,
  `CutRow::oversize`, `MaterialLine::Sheets::sheet_size`, `MaterialLine::Sheets::material`
  now `Option<MaterialId>`, and the stub `oversize(size, item)`. Three
  `TODO(m14-stock-items)` placeholders mark where the real values go.
- `drydock/src/cutlist_ui.rs` already compiles against the `Option` material.
- `docs/format.md` already describes the new records, their rules and the writer order.
  Follow it.

## To do

### Validity (`stock_items.rs`)
`stock_item_is_good`: the name is not empty and not only whitespace (`char::is_whitespace`);
the thickness, a board's width and each of its lengths, and a sheet's length and width are
finite and > 0; a board lists at most `MAX_STOCK_LENGTHS` lengths (repeats and any order are
fine; an empty list means any length). The nominal, grain, material and source are not
looked at here.

### Records (`apply_stock_record`)
On any error nothing changes. Checks, in this order:
- `AddStock(id, item)`: the item is good (`BadStockItem`); its source, if any, passes
  `meta::source_is_good` (`BadSource`); its material, if any, exists (`MissingMaterial`); the
  id is free (`IdInUse`). Then store it and move `next` past the id.
- `RemoveStock(id, item)`: the item exists (`MissingStock`); the stored item equals `item`
  (`Mismatch`); no definition is made from it (`StockInUse`).
- `SetStock { id, from, to }`: the item exists (`MissingStock`); `to` passes the three
  `AddStock` checks; the stored item equals `from` (`Mismatch`).
- `SetMadeFrom { definition, from, to }`: the definition exists (`MissingDefinition`); `to`,
  when `Some`, exists (`MissingStock`); the stored value equals `from` (`None` when the
  definition is made from nothing), else `Mismatch`. Then store `to` or remove the entry.

### Model operations (`stock_items.rs`)
Each appends its records to `log` and applies them; on error nothing changes and nothing is
appended.
- Reads: `stock_item`, `stock_items` (ascending id), `made_from`, `made_from_entries`
  (ascending definition id), `made_from_stock` (ascending definition id). Unknown ids give
  `None` / nothing.
- `add_stock_item`: one `AddStock` with the id `next` (never an id used before in this
  model, even after a removal); errors as for the record.
- `set_stock_item`: `MissingStock` first, then the item checks; nothing appended when the
  stored item already equals the new one; else one `SetStock`.
- `remove_stock_item`: `MissingStock`; else one `SetMadeFrom { to: None }` per definition
  made from it (ascending definition id), then the `RemoveStock`. Returns the item.
- `set_made_from`: `MissingDefinition`, then `MissingStock`; nothing appended when unchanged
  (clearing what isn't set included); else one `SetMadeFrom`.

### What stock refers to (`model.rs`, `paint.rs`)
- A material that a stock item names is in use: `ModelRecord::RemoveMaterial` (and so
  `Model::remove_material`) is refused with `MaterialInUse`, and `paint::unused_materials`
  doesn't list it, so purging unused materials leaves it alone.
- `ModelRecord::RemoveDefinition` is refused with `DefinitionHasMeta(id)` while the
  definition is made from a stock item (as it already is for a source or an attribute).
  `Model::remove_definition` clears it: after the source and the attributes, one
  `SetMadeFrom { to: None }`, then the removal; a failed removal undoes the clearing like
  today. Explode keeps working and undo brings "made from" back.
- Copies (clipboard, component import) leave "made from" alone in this task.

### Cut list (`cutlist.rs`)
- `oversize(size, item)`: see its doc comment. The item's three extents are its thickness
  plus, for a board, its width and its longest listed length (`f64::INFINITY` when it lists
  none), or, for a sheet, its length and width. Sort them longest first and compare with
  the part's `size` (already `x >= y >= z`) axis by axis; oversize when any part extent is
  more than `geom::LINEAR_TOL` over. Grain is not looked at.
- `Part::stock` is `model.made_from(definition)` of the part's own definition. It is not
  inherited from the instances that contain the part (an assembly made from stock gives its
  parts nothing). `Part::oversize` is `oversize(size, item)` when the part has a stock item,
  else false.
- `Part::material`: as today; when that is `None` and the part's stock item has a material,
  the stock item's material. An instance's material still counts first (it already paints
  the part's unpainted faces).
- `cut_list`: parts share a row only when name, material, **stock** and size (within
  `LINEAR_TOL`) match. A row's `stock` and `oversize` are its first part's. Order: material
  as today, then stock (rows with a stock item before rows without; between items by the
  item's name, then id), then thickness, width, length and name as today.

### Materials list (`materials_list`)
Each row is counted as boards or sheets:
1. A row whose `stock` names an existing stock item: a board item makes it boards; a sheet
   item makes it sheets of the item's length by width. The material's stock type is not
   looked at.
2. Otherwise as today: sheets of the material's sheet size when its stock type is a sheet,
   else boards. (A `stock` that names no item counts as no stock.)

Boards are unchanged (one line per material, `None` included). Sheets group by material
(`None` allowed now) and sheet size, the size written longer side first
(`sheet_size.x >= sheet_size.y`; two sizes that are the same once ordered are one group),
then by thickness as today. Sheet lines come after board lines, ordered by material (`None`
first, then ascending id), then sheet size ascending (`x`, then `y`), then thickness
ascending. Fit, area, sheet count and `oversize_parts` work as today against the group's
sheet size.

### Native file (`format.rs`)
No new version number: these records are part of version 10.
- Writer (`to_text`): version `10` also when the model has a stock item. After the
  material records: one `stockitem` line per item, ascending id, each followed by its
  `source stock` line when it has a source (`write_source`). Board:
  `stockitem <id> board <thickness> <width> <grain> <material> "<name>" "<nominal>"` then
  ` <length>` per length in the item's order; sheet:
  `stockitem <id> sheet <thickness> <length> <width> <grain> <material> "<name>" "<nominal>"`.
  Grain words `length`, `width`, `none`; material an id or `-`; reals with `f64`'s `Display`
  and `check_finite`; strings through `push_quoted`. After each definition's `attr` lines:
  `madefrom <definition id> <stock id>` when it is made from one.
- Reader (`apply_line`): new `"stockitem"` and `"madefrom"` arms, `UnknownRecord` in versions 1
  to 9, anywhere before `end`, inside a body or not.
  - `stockitem`: token 2 is the bare word `board` (at least 9 tokens) or `sheet` (exactly
    10); id `parse_u64`, sizes `parse_f64`, grain one of the three bare words, material
    `parse_optional_id`, name and nominal `quoted`, a board's tokens from index 9 on its
    lengths; anything else (too few tokens included) `BadField`. Apply an `AddStock` with
    no source, so a used id, a missing material and a refused item come back as
    `Rejected(IdInUse)`, `Rejected(MissingMaterial(id))`, `Rejected(BadStockItem)`.
  - `source`: token 1 may now be `stock`. A missing item is
    `Rejected(MissingStock(id))`; an item that already has a source is `BadField`; then
    apply a `SetStock` from the item to the same item with the source, so a bad field is
    `Rejected(BadSource)`.
  - `madefrom`: exactly 3 tokens, both `u64`, else `BadField`; a missing definition is
    `Rejected(MissingDefinition(id))`; a definition already made from one is `BadField`;
    then apply a `SetMadeFrom` from `None`, so a missing item is `Rejected(MissingStock(id))`.
- Files of version 9 and older load with no stock items.

## Tests (on the branch)
- `tests/stock_items.rs`: validity, the model API and its records, errors that change
  nothing, ids never reused, raw records refused, inverses, revision, equality, materials
  and definitions that stock refers to (remove, purge, explode), and a property test that
  any edit sequence undoes and redoes exactly.
- `tests/stock_items_format.rs`: the records written and read exactly, version choice,
  escaping, older versions, records anywhere before `end`, malformed and refused records with
  their lines, and a property test for exact round trips.
- `tests/stock_cutlist.rs`: `oversize` for boards and sheets, parts and rows with stock,
  grouping and order, the stock's material, and the materials list with board and sheet
  stock.
- `tests/materials_list.rs`: updated for the new `CutRow` fields and the `Sheets` line's
  optional material and sheet size.

Run `run-tests -p drydock-kernel --test stock_items --test stock_items_format --test
stock_cutlist`, then all of `run-tests -p drydock-kernel` and `run-tests -p drydock`: no
other test may change.

## Where to look
- `stock_items.rs`: everything in it.
- `meta.rs`: `Source`, `source_is_good`; `Model::set_source` and `apply_meta_record` are the
  same pattern. `tags.rs` (`Model::add_tag`, `remove_tag`, `apply_tag_record`, `Tags::next`)
  is the closest model for ids, removal that clears assignments first, and the counter.
- `model.rs`: `ModelRecord`, `ModelError`, `Model::apply`, `apply_record` (the
  `RemoveMaterial` and `RemoveDefinition` arms), `material_in_use`,
  `Model::remove_definition`, `Model::stock_store`, `Model::stock_store_mut`.
- `paint.rs`: `unused_materials`.
- `cutlist.rs`: `Part`, `CutRow`, `oversize`, `parts`, `part`, `most_material`, `cut_list`,
  `compare_rows`, `compare_materials`, `MaterialLine`, `materials_list`, `board_summary`;
  `geom::LINEAR_TOL`.
- `format.rs`: `to_text` (version rungs, the `material` and `definition` loops),
  `write_source`, `push_quoted`, `check_finite`, `apply_line` (the `"source"`, `"attr"` and
  `"tag"` arms), `expect_count`, `bare`, `quoted`, `parse_u64`, `parse_f64`,
  `parse_optional_id`, `rejected`.
- `docs/format.md`: the `source`, `stockitem` and `madefrom` rows, their rules, writer
  order items 1, 3 to 5.
- Test helpers: `tests/cutlist_common/mod.rs` (`board`, `definition`, `place`,
  `place_root`, `material`, `paint_front`), `tests/meta.rs` and `tests/meta_format.rs` for
  the patterns.
