# m20-cutplan-ui: the Cut layout window

A "Cut layout..." button in the Cut List window opens a window that shows `cutplan::cut_plan` as
a diagram of every board and sheet, with what to buy, the waste, and the parts with no place. The
saw kerf and edge trim are set there and kept in the app's settings (not in the model file: no
format change).

The skeleton `app/crates/drydock/src/cutplan_ui.rs` holds the public types, signatures and doc
comments; they are part of this spec (you may add private items and fields). `lib.rs`, the
`CutListEvent::CutLayout` variant and the `tool_windows::cut_layout_window` signature are already
in place. No new dependency. The kernel's `cut_plan` is done by another task; don't change it.

## Settings
- File `cut-layout` in `recent::config_dir` (`settings_file`), like `print_setup::settings_file`.
- Text: `kerf METERS\ntrim METERS\n`, numbers written with `{}`. `parse_settings` starts from
  `default_settings()`; a line that is unknown, not a number, negative or not finite is ignored; a
  repeated setting takes its last good line.
- `save_settings` creates the folder and writes through a temporary file and a rename
  (`PrintSettings::save`). `load_settings` gives the defaults when the file can't be read.
- `CutLayoutDialog::new(file)` loads from `file` when given, else uses the defaults.

## The view (`layout_view`)
Rows are `cut_list(model, scope)`; stock is `model.stock_items()`. Every length in a string is
`units::format_with(meters, format)` (with its unit, unlike the Cut List's cells).

One `GroupView` per `CutPlan::stock` entry:
- `name`: the stock item's name.
- `buy`: for a sheet item, one line `Buy N of L x W` per `StockPlan::to_buy` entry; for a board
  item with lengths, `Buy N of L`; for a board item with **no** lengths, the single line
  `Buy T of board in total`, `T` being `bought` (it is a total to buy, not a board to pick).
- `waste`: `Waste: N%`, `waste() * 100` rounded to a whole number.
- `pieces` titles, numbered from 1 within the group: `Board 1: L`, `Sheet 1: L x W`, and for a
  board item with no lengths `Total length: L`.
- Parts: `label` is `NAME: X x Y`, the row's name and `Placed::size` (along the stock, then
  across); `at` and `size` are copied.

`unplaced`, one line per `Unplaced`: `Q x NAME (L x W x T): REASON`, with `row.size` and:

| `Reason` | text |
| --- | --- |
| `NoStock` | `no stock item` |
| `TooThick` | `thicker than its stock` |
| `AgainstGrain` | `only fits across the grain` |
| `NoRoomAfterTrim` | `no room after the edge trim` |
| `TooBig` | `bigger than its stock` |

`CutLayoutCache::get` keys on `(model.cache_key(), scope, format, settings)`, like
`CutListCache`. A large layout takes seconds, so it must not be rebuilt every frame.

## The window
- `tool_windows::cut_layout_window`: nothing while closed; closes itself with no model; the scope
  is `cut_list_scope(editor, selection_only).0`, the format `model.length_format()`; the view comes
  from `dialog.cache`.
- `cutplan_ui::cut_layout_window`: `dialog::dialog_window_fit_width`, title `Cut layout`, size
  640 x 480. Scroll the content as `cut_list_ui` does (same `measuring` rule), so the window does
  not open showing only its title bar. No content width may depend on the available width.
- At the top, two text boxes labelled `Saw kerf` and `Edge trim` (link each label with
  `labelled_by`, so the box carries the name). A box shows `field_text`: `format_with`, but a
  `Decimal` format uses at least 3 decimals (1/8 in must not show as 0.13).
- A box takes effect when it loses focus (Enter too) after its text changed. Parse with
  `units::parse_length(text, format.input_unit())`. A negative or unparsable value changes nothing
  and the box shows the current value again. A good value is stored in `dialog.settings` and saved
  to `dialog.file` (ignore a write error). The boxes follow a change of the model's units.
- With no groups and nothing unplaced: the label `No parts`.
- Per group: a heading with its name, the `buy` lines, the `waste` line, then per piece its title
  and its diagram. Then, if `unplaced` isn't empty, a heading `Not placed` and its lines.
  Each string is a label of exactly that text. (Two identical lines in different groups need
  distinct widget ids, not different text.)

### Diagrams
- One scale per group: `min(DIAGRAM_WIDTH / longest piece x, DIAGRAM_HEIGHT / widest piece y)`,
  in points per meter.
- Allocate exactly `piece.size * scale` and draw the outline there. Origin top left, `x` to the
  right, `y` down. Give it the accessible label `Diagram: GROUP NAME, PIECE TITLE`
  (`response.widget_info`, `WidgetType::Label`).
- Each part is a rectangle at `min + at * scale` of `size * scale`, filled and outlined in theme
  colours (readable in light and dark), so offcuts and kerf show as the unfilled stock. Give each
  one its own widget (`ui.interact` on that rect, with `Sense::hover()`) whose accessible label is
  `PartView::label`, and show that label as hover text.
- Inside the rectangle paint the label if it fits, else just the name if that fits, else nothing;
  never paint outside the rectangle.

## Wiring
- `cut_list_ui`: a button `Cut layout...` after `Save as CSV...`, returning
  `CutListEvent::CutLayout`.
- `App` gets a `cut_layout: CutLayoutDialog`, made with
  `CutLayoutDialog::new(cutplan_ui::settings_file(|name| std::env::var_os(name)))`.
- `app/windows.rs`: `CutLayout` sets `cut_layout.open`; `show_windows` calls
  `tool_windows::cut_layout_window` with `cut_list.selection_only`, so it has the Cut List's scope
  even after the Cut List is closed. No window code in `app.rs` (`tests/app_windows_layout.rs`).
- No menu entry.

## Documents
- `docs/guide/cut-list.md`: a `## Cut layout` section (the button, the diagrams, what to buy,
  waste, unplaced reasons, `Saw kerf` and `Edge trim`, that they are kept by the app; boards are
  only crosscut; sheets use edge-to-edge cuts and follow the grain; a panel's longer side counts
  as its grain direction). Replace the sentence saying the sheet count does not pack the parts:
  the materials list is still an area minimum, and Cut layout is where the packing is.
- `README.md`: add the cut layout to the "Woodworking and building" bullet (the words
  `cut layout`).

## Not in scope
Saving or printing the layout (`m20-cutplan-export`), zooming, moving parts by hand.

## Tests
`run-tests -p drydock --test it t_cutplan_ui` (`tests/cutplan_ui.rs`, already listed in
`tests/it.rs`). The layouts themselves come from the kernel.

## Where to look
- `cutplan_ui.rs` (skeleton); `cutplan.rs`: `cut_plan`, `CutPlan`, `StockPlan`, `Piece`, `Placed`,
  `Unplaced`, `Reason`, `Settings`
- `cutlist_ui.rs`: `CutListCache`, `cut_list_ui`, `cut_list_window`, `CutListEvent`
- `tool_windows.rs`: `cut_list_scope`, `cut_list_window`, `cut_layout_window`
- `print_setup.rs`: `PrintSettings::load`, `PrintSettings::save`, `settings_file`, `field`
- `dialog.rs`: `dialog_window_fit_width`, `DialogWindow`
- `app/windows.rs`: `cut_list_window`, `show_windows`; `app.rs`: `App::new`
- `stock_items.rs`: `Model::stock_items`, `Model::stock_item`, `StockKind`
- `cutlist.rs`: `cut_list`, `CutRow`; `units.rs`: `format_with`, `parse_length`,
  `LengthFormat::input_unit`
