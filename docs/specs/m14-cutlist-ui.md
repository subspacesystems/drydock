# m14-cutlist-ui: the Cut List window, CSV and the guide page

Implement the Cut List window's tables and CSV text, and the window itself, in
`app/crates/drydock/src/cutlist_ui.rs` (skeleton on main: `CutListDialog`, `MaterialsRow`,
`CutListTable`, `CutListEvent`, `cut_list_table`, `to_csv`, `cut_list_ui`, `cut_list_window`).
Add the guide page `docs/guide/cut-list.md` and its `SUMMARY.md` entry. Everything else is
wired on main already: the **Tools > Cut List...** item (`Action::CutList`, `Effect::CutList`),
`App::cut_list_window` and the "Save as CSV" flow (`SaveMode::Csv`, `App::write_cut_list_csv`).
The menu is Tools, not a new Window menu; the guide says `Tools > Cut List`.

Acceptance tests: `tests/cutlist_table.rs` (tables and CSV text), `tests/cutlist_ui.rs`
(egui_kittest: the menu item and the window), `tests/guide_coverage.rs` (the guide names the
menu item). The kernel side (`cutlist::cut_list`, `materials_list`, `MaterialLine`) is done:
use it, don't redo its sums.

## `cut_list_table(model, scope, format) -> CutListTable`

Rows come from `cutlist::cut_list(model, scope)` in that order; the materials list from
`cutlist::materials_list(model, &rows)`, in its order.

**Lengths.** For `LengthFormat::Decimal { unit, .. }`, format each size with
`units::format_with` and strip the unit suffix (everything after the last digit: `12.5"` gives
`12.5`, `25 mm` gives `25`, `5.25'` gives `5.25`); the header carries the unit instead:
`Length (in)` using `units_ui::unit_abbrev(unit)`. For `LengthFormat::Architectural` nothing
can be stripped: cells are the `format_with` text as is and the headers have no suffix
(`Length`, `Width`, `Thickness`).

**Parts table.** `parts_header` = `Qty`, `Name`, `Length (u)`, `Width (u)`, `Thickness (u)`,
`Material`. One six-cell row per `CutRow`: the quantity, the name, the three sizes
(length, width, thickness, as above), the material's name; an empty cell for no material (or
an id the model doesn't have).

**Materials table.** `materials_header` = `Material`, `Thickness (u)` (just `Thickness` for
architectural), `Amount`, `Unit`. Each `MaterialsRow` has the four cells in that order:

- `MaterialLine::Boards`: one row, cells `[name, "", board feet with two decimals,
  "board feet"]`. The name is the material's name, or `No material` for `None` (and for an id
  the model doesn't have).
- `MaterialLine::Sheets`: one row `[name, thickness, sheets as an integer, "sheets"]` with the
  thickness formatted like a part size. If `oversize_parts` is not empty, a second row right
  after it with `warning: true` and cells `[name, thickness, "", "Too large for the sheet: A,
  B"]` (the part names joined with `, `).

All other rows have `warning: false`. No lines gives an empty list; no rows gives an empty
parts table (the headers are always there).

## `to_csv(table) -> String`

RFC 4180: records end in `\r\n` (the last one too); a field is quoted when it holds a comma, a
double quote, `\r` or `\n`, with inner quotes doubled; nothing else is quoted. Layout: the
parts header, the parts rows, an empty record (just `\r\n`), the materials header, the
materials rows (the `cells`, warning rows included). The header already carries the unit, so
the data cells are bare numbers.

## The window

`cut_list_ui(ui, selection_only, can_select, table) -> CutListEvent`, top to bottom:

1. A row with the checkbox **Selection only** (bound to `*selection_only`; disabled with
   `ui.add_enabled` when `!can_select`) and a button **Save as CSV...** that returns
   `CutListEvent::SaveCsv` on the frame it is clicked.
2. A heading **Parts**, then the parts table (an `egui::Grid`; header cells in a strong
   style). When there are no parts, the label **No parts** instead of the grid.
3. A heading **Materials**, then the materials table the same way; a `warning` row's cells in
   `look` warning colour if there is one (else egui's `warn_fg_color`). Skip the section when
   the materials list is empty.

Put the content in a `ScrollArea` so a long list scrolls. Every cell is its own label so the
tests find it by text. `cut_list_window` shows it with `dialog::dialog_window`, title
**Cut List**, size about 640 x 480, bound to `dialog.open`, and returns the event.

The app calls `cut_list_table` every frame the window shows, so it follows edits and the
selection with nothing more to do.

## Guide

`docs/guide/cut-list.md`, linked in `SUMMARY.md` after "Groups and components". Our own
words, short: what counts as a part (a group or component with faces of its own; ones that
only hold other parts are assemblies); the size is the part's bounding box, length, width,
thickness; same name, material and size share a row; open it with `Tools > Cut List`;
**Selection only** (needs something selected); `Save as CSV...`; boards in board feet of the
modeled sizes; sheets counted as part area over sheet area, rounded up (a minimum, not a
layout); the warning for a part larger than its sheet; the material's Stock field (Board or
Sheet, in `Edit...` of the Materials panel; see `materials.md`; another task adds it, so
write it as written). The guide tests (`tests/guide_coverage.rs`, `tests/guide_dev.rs`) must
pass: check the page name rules there.

## Where to look

- `cutlist_ui.rs` (skeleton), `app.rs`: `App::cut_list_window`, `cut_list_scope`,
  `write_cut_list_csv` (use `show`).
- `drydock_kernel::cutlist`: `cut_list`, `materials_list`, `CutRow`, `MaterialLine`, `Scope`.
- `drydock_kernel::units`: `LengthFormat`, `format_with`; `units_ui::unit_abbrev`.
- `Model::material(id)` for names; `dialog::dialog_window`, `DialogWindow`;
  `print_setup::print_setup_window` as an example of a window around a `*_ui` function;
  `look` for buttons and colours.
- Tests: `tests/cutlist_ui_common/mod.rs` (`board`, `place_root`, `paint_front`), the
  `cabinet()` model in `tests/cutlist_table.rs`, `harness()` in `tests/cutlist_ui.rs`.
- Guide: `docs/guide/materials.md` and `SUMMARY.md` for the style; `tests/guide_coverage.rs`.
