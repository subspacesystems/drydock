# m14-board-tool: the Board tool

Tools > Board makes a board of a stock item: click a start point and an end point (inference as
for the Line tool), or click the start and type a length. The board is an instance of a board
definition (`Model::add_board`, done in `m14-board-kernel`), placed along the line. One undo
step; boards with the same values share one definition (the kernel does that).

Acceptance tests: `app/crates/drydock/tests/board_tool.rs` (the placement rule, the options
window with egui_kittest, the tool in the editor, the menu/toolbar/key entries, the guide).
Existing tests that list every tool, toolbar or icon were updated for the new tool
(`cursor_art.rs`, `icons_svg.rs`, `offset_ui.rs`, `toolbar_customize_lists.rs`,
`toolbar_layout.rs`, `cutlist_ui.rs`).

## Already on the branch (skeleton and plumbing)
- `Tool::Board` (`input.rs`): the Drawing group's last tool, after the 3-Point Arc, key `W`,
  menu entry and toolbar button (`chrome.rs`, `toolbars.rs`, including the old-layout
  migration), the icon (`design/brand/icons/board.svg`, from `generate_icons.py`), the cursor
  image `assets/cursors/board.png` with hotspot (4, 12) (`cursors.rs`, `cursor_set.rs`), the
  status-bar label, and `app.rs`'s list of tools that get viewport input. All their tests pass.
- `board_tool.rs` (new): the constants `NO_STOCK_TEXT`, `HINT_START`, `HINT_END`, `LABEL`; the
  state `BoardTool` (`stock`, `start`, `toward`, `size`; add fields if you need to);
  `board_stock_items` (done); stubs `effective_stock`, `board_transform`, `board_options_ui`.
  Their doc comments are part of this spec.
- `editor.rs`: the `board: BoardTool` field (reset by `set_tool`); `Tool::Board` arms in the
  click, measurement, preview and draw-plane matches (the click is `click_board`, a stub that
  returns false; the measurement is a stub that shows an empty `Length`; the preview is
  empty); stubs `board_stock`, `set_board_stock`, `board_start`, `board_hint`.
- The guide: a "The Board tool" section in `docs/guide/stock.md` and the Board row in
  `shortcuts.md`. Keep the text true; change it only if you change the behaviour.

## To do

### The placement rule (`board_transform`)
`board_transform(start, end, face_normal)` is the matrix from a board definition's axes
(length x, width y, thickness z, `drydock_kernel::board`) into the editing context's:
- origin at `start`; the length axis `x` is the unit vector from `start` to `end`;
- the *up reference* `r` is `face_normal` when there is one and it isn't along the line
  (`|r × x| > 1e-6`), else the blue axis (+z) when that isn't along the line either, else the
  red axis (+x) (a line straight up or down);
- the thickness axis `z` is `r` with its part along `x` taken out, made a unit vector;
- the width axis `y = z × x` (so the width lies to the left of the line, looking along it from
  the side `z` points to);
- `None` when `|end - start| <= geom::LINEAR_TOL`.

So a board lies on the face it starts on (thickness out of the face towards the viewer, width
in the face), lies flat with its width horizontal when it starts on no face, and stands with its
thickness along red when the line is vertical.

### The options (`board_options_ui`)
As in its doc comment. Test names: the combo box is found with `Role::ComboBox` and the label
`Stock:`, its accessibility value is the shown name; the items are the names from
`board_stock_items`, the current one shown selected (`selectable_label`). Mirror the Made from
combo box in `entity_info.rs` (`widget_info`, labelled ComboBox). `effective_stock` is the
fallback rule the editor and the window share.

The app draws it in a small `egui::Window` titled `Board` (not collapsible, not resizable,
anchored to the viewport's top right, 8 px in) while the tool is Board and a model is open;
when `board_options_ui` returns true the app calls `Editor::set_board_stock(picked)`. The
status bar shows `Editor::board_hint` after the tool's name, as it does `follow_hint` for Follow
Me.

### The editor
- `board_stock(model)` is `effective_stock` of the stock picked; `set_board_stock` picks one
  (kept when the tool is changed, and across boards; `BoardTool::reset` and `set_tool` keep it).
- **Pointer move** (Board tool): infer as the Line tool does, with the start point as the anchor
  once placed (`infer_at` reads `self.line.anchor()`: use the board's start for this tool),
  set `hint`, and once the start is placed remember the inferred point as `toward` and, from
  `Model::board_size` of a board of the stock picked at that length, the preview's `size`
  (`None` with no stock or on an error). With the pointer at the start (`board_transform`
  gives `None`) there is no preview.
- **Click**: with no board stock, set `message` to `NO_STOCK_TEXT` and do nothing. The first
  click places the start (the inferred point) and takes the normal of the face under the cursor
  (`face_under`) when there is one, turned to face the viewer (negated when `normal · ray
  direction > 0`); it changes nothing in the model. The second click is the end (inferred, the
  start as anchor): `board_transform`; `None` leaves everything as it was (the tool still waits
  for an end point). Otherwise one board: `BoardParams::new(stock, |end - start|)` with
  `Model::add_board(body, ..)` in the current editing body, pushed as one undo step labelled
  `LABEL`; the new instance becomes the selection; the start is forgotten so the next click
  starts another board; the tool stays Board. A `ModelError` sets a short message and changes
  nothing.
- **Typed length**: `takes_text` accepts typed text for the tool. Enter with typed text parses
  it with `units::parse_length` in the model's input unit (as the other tools do) and places
  the board from the start point towards `toward`, that long, as above. A text that isn't a
  length, or is zero or negative, sets the message `Not a length` and places nothing; with no
  start point yet, or no `toward` distinct from the start (the pointer hasn't left it), it
  places nothing and sets a message. In all those cases the typed text is cleared and the start
  stays. Arrow-key axis locks are not part of this task.
- **Measurement**: `("Length", text)`, the text empty until a start and a `toward` exist, then
  the distance from the start in the model's length format.
- **Preview** (`preview_body`): with a start, `toward` and `size`, the board's 12 edges in the
  context's coordinates: the 8 corners of the box `(0..size.x, 0..size.y, 0..size.z)` taken
  through `board_transform(start, toward, normal)`, joined along x, y and z. Otherwise empty.
  Looking changes nothing in the model.
- **Esc**, **Undo**, **Redo**, a tool change: `board.reset()` (start, `toward`, `size`; typed
  text is cleared as for the other tools); the stock picked stays.
- `board_start()` is the start point in world coordinates; `board_hint(model)` is `None` unless
  the tool is Board, `NO_STOCK_TEXT` without a board stock item, else `HINT_START` until the
  start is placed and `HINT_END` after.

Lengths are in the editing context's own units, as the Line tool's are; editing inside a
scaled group isn't specified here (the tests use the root).

## Where to look
- `Editor::click`, `Editor::pointer_move`, `Editor::text`, `Editor::key`, `Editor::preview_body`,
  `Editor::measurement`, `Editor::infer_at`, `Editor::face_under`, `Editor::body_ray`,
  `Editor::enter_offset` (typed length parsing), `Editor::click_place` (adds an instance, pushes
  an undo step, selects it): `show <name>` each.
- `Model::add_board`, `Model::board_size`, `Model::board_definitions`, `Model::made_from`,
  `BoardParams::new`, `PartParams` (`drydock_kernel::board`); `StockItem`, `StockKind`
  (`drydock_kernel::stock_items`); `units::parse_length`.
- `entity_info.rs` (the Made from combo box), `stock_ui.rs` (`Material:` combo box with
  `widget_info`), `App` status bar code near `follow_hint` and its `egui::Window` users for the
  options window.
- Test helpers: `World`, `wall`, `options` and `assert_board` in `tests/board_tool.rs`; the
  top and iso `view` there, `Viewport::project` and `Viewport::ray`.
