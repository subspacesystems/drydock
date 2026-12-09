# m14-stock-ui: the Stock window and the Made from field

A model holds stock items (`drydock_kernel::stock_items`, done). This task is the window to add,
edit and remove them by hand, and a **Made from** dropdown in Entity Info that says which stock
item a part is cut from. Everything is in model units, with the limits checked, and every
change is one undo step.

Acceptance tests: `app/crates/drydock/tests/stock_ui.rs` (the form, the table text, the
window and Entity Info with egui_kittest, the Editor's edits, the guide page),
`tests/guide_coverage.rs` (the menu item) and `drydock-guide/tests/text_more.rs` (the page).

## Already on the branch (skeleton)
- `Action::Stock` / `Effect::Stock` (`input.rs`, `viewstate.rs`), the **Tools > Stock...** menu
  item right after Cut List (`chrome.rs`), `App::stock: StockDialog` opened by `Effect::Stock`,
  and the `InfoAction::SetMadeFrom` arm in `App::apply_info_action` (calls
  `Editor::set_made_from`). The menu test passes already.
- `stock_ui.rs` (new): `StockDialog`, `StockForm` (with `new_board` and `new_sheet` done),
  `StockRow`, `StockTable`, `StockEvent`, and stubs (`unimplemented!`) for `StockForm::edit`,
  `problem`, `item`, `stock_table`, `source_line`, `stock_ui`, `stock_window`. Their doc
  comments are part of this spec.
- `editor.rs`: stubs `Editor::add_stock_item`, `set_stock_item`, `remove_stock_item`,
  `set_made_from`.
- `entity_info.rs`: `InfoAction::SetMadeFrom`, `MadeFromState`, stubs `made_from_state` and
  `made_from_label`.
- `cutlist_ui.rs`: `size_cell` and `header_suffix` are now `pub(crate)` so the Stock table uses
  the same unit-stripping as the cut list.

## To do

### Editor (`editor.rs`)
Each builds a `ModelEdit`, calls the `Model` method of the same name (`add_stock_item`,
`set_stock_item`, `remove_stock_item`, `set_made_from`), pushes one undo step on success, clears
`message`, and on a `ModelError` sets a short `message` and changes nothing (no step).
- `add_stock_item`: step "Add Stock"; returns the new id.
- `set_stock_item`: step "Edit Stock"; false and no step when the item is the same as the
  stored one (the log is empty).
- `remove_stock_item`: step "Remove Stock". The model clears "made from" on the definitions
  that use the item inside the same log, so one undo brings the item and those links back.
- `set_made_from`: step "Set Stock" for `Some`, "Clear Stock" for `None`; false and no step
  when nothing changes (including clearing what isn't set).

### The form's data (`StockForm`)
`edit(id, item)` copies every field (a sheet's `width` and `length`, a board's `width` and
`lengths`, the `source` too); `item()` builds the `StockItem` (name trimmed, nominal as typed)
and is `Some` exactly when `problem()` is `None`; `problem()` gives the first of the messages in
its doc comment. Check against `stock_item_is_good` so the window never offers an item the
model refuses. A sheet ignores `lengths`; a board ignores `length`.

### The table as text (`stock_table`, `source_line`)
As in their doc comments. The header is `Name`, `Type`, `Thickness (u)`, `Width (u)`,
`Length (u)`, `Grain`, `Material`, `Parts`, with the unit like the cut list's
(`header_suffix`; none for architectural lengths); cells use `size_cell`. One row per item,
ascending id. The `Parts` cell counts `Model::made_from_stock`.

### The window (`stock_ui`, `stock_window`)
`stock_ui(ui, dialog, model) -> StockEvent`, top to bottom:
1. A row of buttons **Add Board...**, **Add Sheet...** (each opens the form with `new_board` /
   `new_sheet`), **Edit...** and **Remove** (both disabled with `add_enabled` while nothing is
   selected). Edit opens the form with `StockForm::edit`; Remove returns `StockEvent::Remove`
   for the selected item.
2. The table in a `ScrollArea` (max height about 240) as an `egui::Grid`, header cells strong.
   The first cell of a row is a `selectable_label` of the name: clicking it sets
   `dialog.selected`. The other cells are plain labels. A selection whose item is gone
   (removed, or undone away) is cleared at the start of the frame.
3. Under the table, for the selected item: **`Nominal: <nominal>`** (when the nominal isn't
   empty) and its `source_line` (when it has a source). An item from a library behaves like
   any other; the line is only information.
4. While `dialog.form` is `Some`, the form below a separator, headed **Edit stock**,
   **New board** or **New sheet**. Rows, each a label from `dialog::field_label` and its widget
   `labelled_by` the label: **Name:** and **Nominal:** text fields; **Thickness (u):**,
   **Width (u):** and, for a sheet, **Length (u):** with `units_ui::length_drag` in the model's
   input unit (`model.length_format().input_unit()`, `(u)` is `unit_abbrev`), their
   accessibility label set to `"<label> <value>"` as `materials_panel` does for the sheet
   size; for a board, one row **Length N (u):** per listed length with a **Remove length**
   button, and an **Add length** button (the new length copies the last, or 2.4384 m when
   there is none); **Grain:** three radio buttons **Length**, **Width**, **None**;
   **Material:** a combo box (`widget_info` labeled `Material:`, value = the shown text) with
   **None** and each of the model's materials by name. Then the form's `problem()` text in the
   warning colour when there is one, and `dialog::button_row` with **OK** (default; enabled
   only while `problem()` is `None`) and **Cancel**. OK closes the form and returns
   `StockEvent::Add(item)` or `StockEvent::Set(id, item)`; Cancel closes it with no event.
   The kind (board or sheet) can't change while editing.

`stock_window` wraps it in `dialog::dialog_window`, title **Stock**, about 640 x 480, bound to
`dialog.open`, and returns the event (see `cutlist_ui::cut_list_window`).

### The app (`app.rs`)
Call a new `App::stock_window(&ctx, frame)` next to `self.cut_list_window(&ctx)`: nothing when the
dialog isn't open or no model is open (then close it); else `stock_ui::stock_window` with the
kernel model, taken out of `self.stock` while it runs like `cut_list_window` does. Apply the
event through the editor and, when it changed the model, `refresh_document` like
`apply_info_action` does: `Add` -> `Editor::add_stock_item`, and select the new item
(`dialog.selected`); `Set` -> `set_stock_item`; `Remove` -> `remove_stock_item`. The cut list
and Entity Info follow by themselves (they read the model every frame).

### Entity Info (`entity_info.rs`)
- `made_from_state(model, status)`: `definition` and `stock` from the model
  (`Model::made_from`); `enabled` when the status's report `is_solid()` and the definition is
  not a board or panel (`Model::is_parametric`: its stock belongs to its parameters, a later
  task edits it).
- `made_from_label`: `None`, the item's name, or `?` for an id the model doesn't have.
- In `entity_info_panel`, in the block that already has the one selected instance's solid status
  (so the check isn't done twice): after Repair, a row **Made from** with a combo box (like the
  Tag row: `widget_info` labeled `Made from`, value = `made_from_label`; disabled with
  `add_enabled_ui(state.enabled)`). Its entries: **None**, then every stock item by name in id
  order, the current one marked. Picking another entry returns
  `InfoAction::SetMadeFrom(definition, stock)`; picking the current one returns nothing.
  Nothing is drawn unless the selection is exactly one group or component.

### Guide
Add `docs/guide/stock.md` (title **Stock**, our own words, short) with `## The Stock window`
and `## Made from`: open it with `Tools > Stock`; board items (thickness, width, optional
lengths: no list means any length) and sheet items (thickness, sheet length and width), grain,
default material, nominal name; **Add Board...**, **Add Sheet...**, **Edit...**, **Remove**
(removing an item clears "made from" on its parts; undo brings both back); sizes are in the
model's units; **Made from** in `Entity Info` for a selected group or component that is a solid
(it sets the part's stock; None clears it; it is greyed for anything that isn't a solid); the
cut list names the stock and warns when a part is bigger than it (see `cut-list.md`); every
change is one undo step. Link it in `SUMMARY.md` right after "Cut List" (the contents test
expects that order), from `welcome.md` (one line like the others), and mention `Tools > Stock`
once in `cut-list.md`. `tests/guide_coverage.rs` and `drydock-guide/tests/text_more.rs`
(`PAGES`) say what the page must contain.

## Tests
Run `run-tests -p drydock --test stock_ui --test guide_coverage`, `run-tests -p drydock-guide`,
then all of `run-tests -p drydock`: no other test may change. GUI tests that open a real window
are left to the oracle (CLAUDE.md); these are all in-process.

## Where to look
- `stock_ui.rs` (skeleton), `cutlist_ui.rs`: `cut_list_window`, `cut_list_ui`, `size_cell`,
  `header_suffix`; `app.rs`: `cut_list_window`, `apply_info_action`, `refresh_document`.
- `materials_panel.rs`: the form block (`length_drag` rows with `labelled_by` and
  `set_label`), `dialog.rs`: `button_row`, `DialogButton`, `field_label`, `dialog_window`.
- `entity_info.rs`: `tag_row` (the combo to copy), `entity_info_panel`, `EntityInfoPanel::solid`;
  `solid_ui.rs`: `solid_status`, `SolidStatus`.
- `editor.rs`: `assign_selection_tag`, `rename_tag` (the push-one-step pattern).
- Kernel: `drydock_kernel::stock_items` (`StockItem`, `StockKind`, `StockId`, `Grain`,
  `stock_item_is_good`, `MAX_STOCK_LENGTHS`), `Model::{stock_items, stock_item, made_from,
  made_from_stock, add_stock_item, set_stock_item, remove_stock_item, set_made_from,
  is_parametric, materials, length_format}`, `LengthFormat::input_unit`.
- Tests: `tests/stock_ui.rs` (`harness`, `info`, `solid_part`, `open_part`),
  `tests/cutlist_ui_common/mod.rs`.
