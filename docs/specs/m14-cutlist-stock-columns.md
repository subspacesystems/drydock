# m14-cutlist-stock-columns: stock, end cuts and oversize warnings in the Cut List

The kernel's cut list rows already carry the stock item (`CutRow::stock`), the end cuts
(`CutRow::ends`) and an `oversize` flag, but the Cut List window and the CSV ignore them. Show
them. Only `app/crates/drydock/src/cutlist_ui.rs` and the guide page change.

## Parts table

Eight columns, in this order: `Qty`, `Name`, `Stock`, `Length`, `Width`, `Thickness`,
`Material`, `Ends`. The three size headers keep their unit suffix (`Length (in)`).

- **Stock:** the name of the row's stock item (`model.stock_item(id)`), empty when the row has none.
- **Ends:** `board::end_cut_text(&row.ends)`: empty when both ends are square, otherwise for
  example `45° miter one end`.
- **Oversize rows:** `CutListTable` gets two fields (already added as skeletons):
  `parts_oversize: Vec<bool>`, one flag per row of `parts` (from `CutRow::oversize`), and
  `parts_warning: Option<String>`: `Bigger than its stock: ` plus the names of the flagged rows
  joined by `, ` in row order, or `None` when no row is flagged. `cut_list_table` fills both
  (keep `parts_oversize` the same length as `parts`).

## Window

`cut_list_ui` draws a flagged row with every cell in the warning colour
(`ui.visuals().warn_fg_color`), as the materials list does for its warning row. When
`parts_warning` is `Some`, draw it as one label in the warning colour directly under the parts
table (a label whose text is exactly the string, so tests find it by label). Take care that
identical cell texts in the two grids still do not clash in the accessibility tree (see the
existing `used` map and `material_cell`); the parts grid may need the same treatment if a label
text repeats there.

## CSV

`to_csv` writes the parts header with a ninth column `Warning` appended, then each row's cells
plus a ninth cell: `Bigger than its stock` for a flagged row (per `parts_oversize`; a missing
flag counts as false), empty otherwise. Quoting and `\r\n` line ends are unchanged; the blank
line and the materials table follow as before. The CSV of an empty model is the nine-column
header, a blank line, then the materials header.

## Guide

Update `docs/guide/cut-list.md` in our own words: the new columns (Stock, Ends), that boards and
panels from the Board and Panel tools show under their stock item, what a part with end cuts
shows, that a part bigger than the stock item it is made from is drawn in the warning colour and
named in a line under the table, and that the CSV has a Warning column. Keep the existing
paragraphs that are still true.

## Tests (frozen; already written)

- `app/crates/drydock/tests/cutlist_table.rs`: header, cells, a mitered board, a freeform
  "made from" part thicker than its item, `parts_oversize`/`parts_warning`, CSV text.
- `app/crates/drydock/tests/cutlist_ui.rs` (kittest): the new header labels, stock and ends cells,
  the warning line.

Existing tests were updated for the new column positions.

## Where to look

- `cutlist_ui::cut_list_table`, `CutListTable`, `to_csv`, `cut_list_ui`, `material_cell`,
  `header_suffix`, `size_cell` (`app/crates/drydock/src/cutlist_ui.rs`)
- `drydock_kernel::cutlist::{CutRow, cut_list}` (fields `stock`, `oversize`, `ends`)
- `drydock_kernel::board::end_cut_text`, `Model::stock_item` (`StockItem::name`)
- Test helpers: `stocked()`, `board_at()`, `cabinet()`, `part_row()`, `small_table()` in
  `cutlist_table.rs`; `harness()`, `table()`, `stocked_table()` in `cutlist_ui.rs`.
