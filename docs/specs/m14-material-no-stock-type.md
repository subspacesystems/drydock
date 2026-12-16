# m14-material-no-stock-type: Materials lose their Board/Sheet type

## Problem
A material carries a stock type (`Material::stock`: `Stock::Board`, or `Stock::Sheet { size }`),
set with the Board/Sheet radio buttons of the material editor's Stock field. It came before stock
items, and now it only confuses: a material such as Oak or Birch is a look and can come in any
shape, the radio buttons offer no "neither", and the Stock window lets any material be the default
of a board or a sheet item anyway. Stock items already say whether they are boards or sheets
(`StockKind`), and parts say which item they are made from (`Model::made_from`).

Decision (M14): drop the material's stock type everywhere. A part is counted in sheets only when it
is made from a sheet stock item; everything else is counted in board feet by material.

## Change

### Kernel (`drydock-kernel`)
- `model.rs`: remove the `Material::stock` field, the `Stock` enum, `stock_is_good` and
  `ModelError::BadStock` (and their checks in `Model::apply` for `AddMaterial` and `SetMaterial`).
  `Material` keeps `name`, `color` and `texture`. Keep `DEFAULT_SHEET_SIZE` (the Stock window's new
  sheet items start at it); its doc now says that.
- `paint.rs`: `create_material` and `edit_material` lose their stock checks.
- No other field, function or variant is left behind that only served the material stock type
  (clippy's dead-code warnings fail the build anyway).

### Native format (`format.rs`; `docs/format.md` is already updated in the spec commit)
- The writer never writes a `stock` record, and the version rung "9 when a material's stock is a
  sheet" goes: the header is the lowest version that holds the model, so a model that was version
  9 only for its sheet materials is now written as 8 or lower. No format version bump.
- The reader still accepts `stock` records in version 9 and 10 files, with the same checks as
  before except the size: exactly 5 tokens, a `u64` id, the bare word `sheet` and two finite reals
  (else `BadField`); the material must already exist (else `Rejected(MissingMaterial)`); a second
  `stock` record for one material is a `BadField`. Then it is ignored: it changes nothing in the
  model (no record applied, so a file reads exactly like the same file without the line). A
  size of 0 or below now reads fine. In version 1 to 8 files it is still `UnknownRecord`.

### Materials list (`cutlist.rs`, `materials_list`; skeleton on the branch)
`MaterialLine::Sheets` now names a stock item instead of a material (the new enum is on the branch;
`materials_list`'s body is `unimplemented!`, and `board_summary` is kept for the board lines).

For each cut list row:
1. If `row.stock` names a stock item that exists in the model and is a `StockKind::Sheet`, the row
   belongs to that item's sheet line, whatever the row's material or thickness.
2. Otherwise (made from a board item, from nothing, or from an id missing from the model) it
   belongs to the board line of `row.material` (`None` for no material).

Lines:
- `Boards { material, board_feet, length_by_thickness }`: as before (`board_summary` of the line's
  rows: board feet of the rows' modeled sizes, lengths by thickness).
- `Sheets { stock, sheet_size, thickness, sheets, area, oversize_parts }`, one per sheet item:
  `sheet_size` is the item's `length` and `width` with the longer side first; `thickness` is the
  item's `thickness` (not the parts'); a row fits when its `size.x <= long + LINEAR_TOL` and
  `size.y <= short + LINEAR_TOL` (cut list rows are sorted, so this is "in either orientation");
  `area` is the sum of `size.x * size.y * quantity` of the rows that fit; `sheets` is
  `ceil(area / (long * short) - 1e-9)`, 0 when `area` is 0; `oversize_parts` names the rows that
  don't fit, ascending, no repeats.
- Order: board lines first (`None` first, then ascending material id), then sheet lines by
  ascending stock id. The result does not depend on the order of `rows`.

### Cut List window (`drydock/src/cutlist_ui.rs`)
- `MaterialsRow::cells` has six cells (the type is on the branch); `materials_header` is
  `Material`, `Stock`, `Thickness<suffix>`, `Sheet size<suffix>`, `Amount`, `Unit`, where
  `<suffix>` is `header_suffix(format)` (` (in)`, ` (mm)`, or nothing for architectural).
- `materials_rows` (skeleton on the branch, called by `cut_list_table`) turns each line into rows:
  - Board line: `[material name or "No material", "", "", "", board feet with 2 decimals,
    "board feet"]`.
  - Sheet line: `[the item's material name or "" when it has none, the item's name,
    size_cell(thickness), "<long> x <short>" with each side through size_cell, sheets,
    "sheets"]`, e.g. `["Birch ply", "3/4 Birch ply", "0.75", "96 x 48", "1", "sheets"]`; then,
    when `oversize_parts` isn't empty, a warning row (`warning: true`) with the same first four
    cells, an empty Amount and `Too large for the sheet: <names joined by ", ">`.
- The CSV (`to_csv`) needs no change: it writes the header and the cells as they are.

### Material editor (`drydock/src/materials_panel.rs`)
- Remove the Stock row (the Board and Sheet radio buttons and the sheet width and length fields),
  the `MaterialForm::sheet` and `MaterialForm::sheet_size` fields, and the stock part of
  `MaterialForm::material` and `MaterialForm::edit`. Imports that only served them go too.

### Other code
- `drydock/src/library_source.rs`: a library material no longer sets a stock type (the line and
  the doc mention of `Stock::Board` go).
- `drydock-dae/src/kernel.rs`: COLLADA import builds `Material` without `stock`.

### Guide
`docs/guide/cut-list.md` (Materials section), `docs/guide/materials.md` and `docs/guide/stock.md`
are already updated in the spec commit; keep them as they are.

## Tests (in the spec commit)
- `drydock-kernel/tests/stock.rs` (rewritten): older files' `stock` records read and are ignored
  (version 9 and 10), are never written (the version falls to the lowest that holds the model),
  sizes aren't checked, malformed and duplicate records are still refused, version 8 still says
  `UnknownRecord`; a proptest over materials that once had sheet sizes. Deliberately gone: the
  model's and `create_material`/`edit_material`'s `BadStock` checks and the stock round trips.
  The old `stock.proptest-regressions` file is deleted.
- `drydock-kernel/tests/materials_list.rs` (rewritten): board lines as before (with and without
  board stock items, a material never makes sheets on its own); sheet lines per stock item
  (rounding, exact multiples, the try-it cabinet's 1 sheet, rows of different materials and
  thicknesses in one line, two items of the same size as two lines, oversize rows, either axis
  order); a missing stock item counts board feet; order. Deliberately gone: sheets grouped by a
  material's own sheet size and by part thickness.
- `drydock-kernel/tests/stock_cutlist.rs`: the materials-list tests now use plain materials and
  check `stock` on sheet lines. Deliberately gone: a material's sheet merging with a stock item of
  the same size, and ordering by material then size then thickness (now by stock id, tested in
  `materials_list.rs`).
- `drydock-kernel/tests/meta_format.rs`: the version 10 fixture no longer has a `stock` line.
- `Material` literals in kernel and dae tests (`erase`, `format`, `format_props`, `model`,
  `model_props`, `pushpull`, `sweep_face`, `tools_line`, `transform`, `undo_extend`,
  `kernel_scene`) now spell `..Material::new("", color)` instead of a `stock` field.
- `drydock/tests/cutlist_table.rs`: the cabinet is the try-it one, built from an "Oak 1x4" board
  item and a "3/4 Birch ply" sheet item (Oak 1.71 board feet, Birch ply 1 sheet, a warning row for
  the oversize Back); six-cell rows and the new CSV header; a sheet item without a material; a
  painted part of a sheet item; a painted part with no stock item counts board feet.
- `drydock/tests/cutlist_ui.rs`, `dialog_fit_scroll_x11.rs`: six-cell materials tables.
- `drydock/tests/stock_field_ui.rs` (rewritten): the new and edit forms show no Stock, Board,
  Sheet or sheet size field; OK creates and edits a material of name, color and texture only.
- `drydock/tests/materials_panel.rs`: the form checks compare fields one by one (no sheet fields).
- `drydock/tests/library_items.rs`: the material's stock assertion is gone.

Run `run-tests -p drydock-kernel`, `-p drydock-dae`, `-p drydock` and `-p drydock-guide`.

## Where to look
- `Material`, `Stock`, `stock_is_good`, `ModelError`, `Model::apply`, `DEFAULT_SHEET_SIZE`
  (`drydock-kernel/src/model.rs`)
- `create_material`, `edit_material` (`drydock-kernel/src/paint.rs`)
- `to_text` (the version choice and the material loop), `apply_line` (the `"material"` and
  `"stock"` arms), `parse_f64`, `expect_count` (`drydock-kernel/src/format.rs`)
- `materials_list`, `MaterialLine`, `board_summary`, `CutRow`, `geom::LINEAR_TOL`
  (`drydock-kernel/src/cutlist.rs`)
- `Model::stock_item`, `StockItem`, `StockKind`, `StockId` (`drydock-kernel/src/stock_items.rs`)
- `cut_list_table`, `materials_rows`, `MaterialsRow`, `size_cell`, `header_suffix`,
  `material_name`, `to_csv` (`drydock/src/cutlist_ui.rs`)
- `MaterialForm`, `MaterialForm::new_material`, `MaterialForm::edit`, `MaterialForm::material`,
  `materials_panel` (`drydock/src/materials_panel.rs`)
- `LibrarySource::fetch_material` (`drydock/src/library_source.rs`)
- the `add_material` call in `drydock-dae/src/kernel.rs`
- Test helpers: `cabinet`, `parts_of`, `add_stock` (`drydock/tests/cutlist_table.rs`); `board`,
  `place_root`, `material`, `paint_front` (`tests/cutlist_ui_common`, `tests/cutlist_common`)
