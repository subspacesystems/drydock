# m14-board-entity-info: Entity Info for boards and panels, and the freeform question

Boards and panels (`drydock_kernel::board`, done) have values: a stock item, a length, a rip
width, a planed thickness and an end cut per end (a panel: stock, length, width). The Board and
Panel tools place them. This task lets the user change those values in Entity Info, and makes
a geometry tool that is about to change a board's or panel's geometry ask first whether to turn
it freeform.

Acceptance tests: `app/crates/drydock/tests/board_entity_info.rs` (the form text, the rows with
egui_kittest, the Editor's edit, the freeform question in the editor and its dialog, the guide
page). Run `run-tests -p drydock --test board_entity_info`.

## Already on the branch (skeleton)
- `board_info.rs` (new): `BoardInfo`, `BoardForm`, and stubs (`unimplemented!`) for `board_info`,
  `BoardForm::load`, `board_form_params`, `board_rows`. Their doc comments are part of this spec,
  including every error text.
- `freeform.rs` (new): `FreeformQuestion`, the texts, and stubs for `freeform_message` and
  `freeform_dialog`.
- `InfoAction::SetBoard(InstanceId, PartParams)` and `EntityInfoPanel::board: BoardForm`
  (`entity_info.rs`); `App::apply_info_action` already calls `Editor::set_board_params` for it.
- `editor.rs`: stubs `Editor::set_board_params`, `freeform_question`, `answer_freeform`.

## To do

### `board_info`, `BoardForm::load`, `board_form_params`
As their doc comments say. Reading text: lengths with `units::parse_length` in
`model.length_format().input_unit()` (a typed unit wins); angles as `f64` after trimming and
dropping one trailing `°`. The kernel checks live in `Model::board_size` (it refuses a value that
breaks a rule); the messages above come first so the user gets a message naming the field, and
`board_size` is the last check. `params_match` (`drydock_kernel::board`) says whether two values
are the same.

### `board_rows` and `entity_info_panel`
- `entity_info_panel` calls `board_info` and, when it is `Some`, `board_rows` after the Made from
  row. For such a selection the Width / Depth / Height rows (the bounding box) are not shown: the
  values replace them (the labels would clash with the panel's Width).
- Every row is a label and a control on one line like the name fields (`name_field`): the text
  fields are labelled by their label (`labelled_by`), the Stock dropdown is a `ComboBox` with
  `widget_info` labelled "Stock" and its current text the stock item's name (`"?"` for an id the
  model doesn't have), as `made_from_row` does. The Stock list is the model's board items for a
  board and its sheet items for a panel (`board_tool::board_stock_items`,
  `panel_tool::panel_stock_items`).
- Commit rules and the inline error are in `board_rows`' doc comment. The fields are filled again
  when `form.shown` differs from `(info.instance, info.params)`, and whenever the panel emits an
  action (as the name fields do with `panel.shown = None`).
- The error label is red (use the panel's error colour if one exists, else `egui::Color32::RED`
  adjusted to the theme) and sits right under the fields.

### `Editor::set_board_params`
Calls `Model::set_board_params(instance, params, &mut log)` and pushes one undo step; labels and
messages are in its doc comment. The model reuses a definition that already has the values or
makes one, and removes the one the instance leaves when nothing uses it; the other copies of the
old definition are untouched (the tests check both).

### The freeform question
- Held actions: while the open edit context (`Editor::path`, `Editor::body`) is a definition for
  which `Model::is_parametric` is true, these ask first:
  - `Editor::click` with the Push/Pull, Offset, Move, Follow Me or Eraser tool, when
    `pick_at(model, view, cursor)` finds something at the cursor (a click on empty space acts as
    before, and the tools that only select or draw don't ask);
  - `Editor::erase_selection` (the Delete key) with a non-empty selection.
  The action is not carried out; the editor stores it (the click with its viewport, cursor,
  modifiers and count, or the erase) and `freeform_question()` returns the question for the
  definition (`panel` is whether `board_params` is a `PartParams::Panel`).
- While a question is held, further clicks and erases are ignored (false) and keep the question.
  `set_tool`, opening or closing an instance, and `answer_freeform` clear it.
- `answer_freeform(model, true)`: `Model::turn_freeform(definition)` as one undo step labelled
  `FREEFORM_LABEL`, then the held action runs as if it had just come in (so a held Push/Pull click
  starts the push, a held Eraser click erases; that is a second undo step when it changes the
  model). Returns true when the model changed. The definition keeps its stock
  (`Model::made_from`) and loses its values. A definition shared by other instances is changed for
  all of them, as any edit inside a component is: every copy becomes freeform.
  `answer_freeform(model, false)`: drops the held action, changes nothing, returns false.
- `freeform_dialog`: `dialog::confirm_dialog` with the texts in `freeform.rs`. Cancel is the
  default button, so Enter and Escape say no.
- App: in the frame loop, where the other modal dialogs are shown (`confirm_dialog` is used in
  `app.rs` for the unsaved-changes and delete questions), show `freeform_dialog` while
  `editor.freeform_question()` is `Some`, and pass the answer to `answer_freeform`; refresh the
  document when it returns true, as `apply_info_action` does. The dialog is modal, so the
  viewport takes no input while it shows.

### Guide
Add a section "Editing a board or panel" to `docs/guide/stock.md` (the test lists the words it
must contain): what Entity Info shows for a selected board (Stock, Length, Rip width, Planed
thickness, a miter and a bevel per end) and for a panel (Stock, Length, Width); that a blank rip
or planed field means the stock's full size and they can't exceed it; that each change is one
undo step and the board is regenerated, boards with the same values still sharing a definition;
that errors show under the fields and nothing changes until the values are valid; and a
paragraph on the question "Make this board freeform? It keeps its stock but loses its
parameters." that Push/Pull, Offset, Move, Follow Me, the Eraser and Delete ask when used inside
a board or panel, what Yes and Cancel do, and that turning it freeform affects every copy of the
same definition. Write it in the guide's voice (see the Board tool paragraphs). Don't copy
wording from other products' help.

## Not in this task
- Making a freeform component a board again; typing formulas; changing a board's length by
  dragging a handle.
- The Select, Line and shape tools (they don't ask), and the Entity Info rows of other
  selections.

## Where to look
- `entity_info_panel`, `made_from_row`, `made_from_state`, `name_field`, `commit_instance`,
  `EntityInfoPanel`, `InfoAction` (`crates/drydock/src/entity_info.rs`): the panel's pattern for
  rows, commits and actions. `App::apply_info_action` (`app.rs`).
- `board_stock_items`, `effective_stock` (`board_tool.rs`); `panel_stock_items` (`panel_tool.rs`).
- `BoardParams`, `PanelParams`, `PartParams`, `EndCut`, `MAX_END_ANGLE`, `params_match`,
  `Model::board_params`, `is_parametric`, `board_size`, `set_board_params`, `turn_freeform`
  (`crates/drydock-kernel/src/board.rs`); `Model::stock_item`, `stock_items`, `made_from`.
- `units::parse_length`, `format_with`, `LengthFormat::input_unit`; `geom::LINEAR_TOL`.
- `Editor::click`, `Editor::erase_selection`, `Editor::set_tool`, `Editor::open_instance`,
  `close_path`, `Editor::body`, `pick_at`, `Editor::set_made_from` (a model edit as one undo step),
  `Editor::click_board` (`editor.rs`). Keep the held-action state in a small struct in
  `freeform.rs` rather than growing `editor.rs` further.
- `dialog::confirm_dialog` (`dialog.rs`) and its use in `app.rs` (`app-confirm`).
- Test helpers in `tests/board_entity_info.rs`: `World`, `info`, `commit`, `dialog`.
