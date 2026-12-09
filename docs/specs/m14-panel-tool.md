# m14-panel-tool: the Panel tool

Tools > Panel makes a panel of a sheet stock item: draw a rectangle on a plane as the Rectangle
tool does (click two corners, or click one and type two lengths). The panel is an instance of a
panel definition (`Model::add_board` with `PartParams::Panel`, done in `m14-board-kernel`)
whose face covers the rectangle and whose thickness is the sheet's. One undo step; panels with
the same sheet, length and width share one definition (the kernel does that).

Acceptance tests: `app/crates/drydock/tests/panel_tool.rs` (the placement rule, the options
window with egui_kittest, the tool in the editor, the menu/toolbar/key entries, the guide).
Existing tests that list every tool, toolbar, icon or the Tools menu were updated for the new
tool (`cursor_art.rs`, `icons_svg.rs`, `offset_ui.rs`, `toolbar_customize_lists.rs`,
`toolbar_layout.rs`, `board_tool.rs`, `print_setup.rs`).

## Decisions
- **Which way it grows:** along the draw plane's normal (`u × v`). The plane is the one the
  Rectangle tool would pick: the face under the first click (normal turned to face the viewer),
  else the ground; so a panel drawn on a face stands out of it towards you, and one drawn on
  the ground grows up. The rectangle is the panel's `z = 0` face.
- **Bigger than the sheet is refused, not clamped.** The status bar shows `TOO_BIG_TEXT`,
  nothing is placed, and the first corner stays so another corner can be tried. This applies to
  typed sizes too. A rectangle exactly the sheet's size (within `geom::LINEAR_TOL`) is accepted.
- **Length is the longer side.** A sheet's grain runs along its length, so the panel's length
  is the rectangle's longer side (either way round: 2.4 x 1.2 and 1.2 x 2.4 both fit a
  2.4 x 1.2 sheet). The refusal rule is therefore `Model::board_size` of the
  `PanelParams` (the kernel already refuses a length or width over the sheet's).

## Already on the branch (skeleton and plumbing)
- `Tool::Panel` (`input.rs`): the Drawing group's last tool, after Board, key `Shift+W`, menu
  entry and toolbar button (`chrome.rs`, `toolbars.rs`, including the old-layout migration:
  Panel is added after Board, and Board after the 3-Point Arc), the icon
  (`design/brand/icons/panel.svg`, from `generate_icons.py`), the cursor image
  `assets/cursors/panel.png` with hotspot (4, 14) (`cursors.rs`, `cursor_set.rs`), the
  status-bar label, and `app.rs`'s list of tools that get viewport input. All their tests pass.
- `panel_tool.rs` (new): the constants `NO_STOCK_TEXT`, `HINT_START`, `HINT_END`,
  `TOO_BIG_TEXT`, `LABEL`; the state `PanelTool` (`stock`, `plane`, `start`, `cursor`; add
  fields if you need to); `PanelPlacement`; `panel_stock_items` (done); stubs
  `effective_stock`, `panel_placement`, `panel_options_ui`. Their doc comments are part of this
  spec (`panel_placement` states the placement rule in full).
- `editor.rs`: the `panel: PanelTool` field (reset by `set_tool`); `Tool::Panel` arms in the
  click, measurement, preview and draw-plane matches and in `takes_text` (the click is
  `click_panel`, a stub that returns false; the measurement is a stub that shows an empty
  `Dimensions`; the preview is empty); stubs `panel_stock`, `set_panel_stock`, `panel_start`,
  `panel_hint`.
- The guide: a "The Panel tool" section in `docs/guide/stock.md` and the Panel row in
  `shortcuts.md`. Keep the text true; change it only if you change the behaviour (the guide test
  checks the phrases in it).

## To do

### `effective_stock`, `panel_placement`, `panel_options_ui`
As in their doc comments. Test names: the combo box is found with `Role::ComboBox` and the
label `Sheet:`, its accessibility value is the shown name; the items are the names from
`panel_stock_items`, the current one shown selected. Mirror `board_tool::board_options_ui`
(it is the same code for sheets; keep the two apart, the id salt must differ).

The app draws the options in a small `egui::Window` titled `Panel` (not collapsible, not
resizable, anchored to the viewport's top right, 8 px in) while the tool is Panel and a model is
open, as `board_options_window` does for Board; when `panel_options_ui` returns true the app
calls `Editor::set_panel_stock(picked)`. The status bar shows `Editor::panel_hint` after the
tool's name, as it does `board_hint`.

### The editor
- `panel_stock(model)` is `effective_stock` of the sheet picked; `set_panel_stock` picks one
  (kept when the tool is changed and across panels; `PanelTool::reset` and `set_tool` keep it).
- **Plane and pointer**: before the first corner is placed, the plane is chosen as for the
  Rectangle tool (`pick_shape_plane`: the face under the pointer, else the ground; arrow-key
  plane locks work as for Rectangle: `plane_lock`, `Lock`). Inference is the Rectangle tool's
  (`infer_shape_at`, `shape_input_point`, which keep the pointer in the plane once the first
  corner exists). Extend `shape_anchor`, `shape_plane`, `set_shape_plane` (and the plane-lock
  checks) to the Panel tool using `self.panel`. `Tool::Panel` need not count as `is_shape`.
  After the first corner each pointer move sets `cursor` to the inferred point in the plane.
- **Click**: with no sheet stock, set `message` to `NO_STOCK_TEXT` and do nothing. The first
  click places the first corner (as above) and changes nothing in the model. The second click
  is the opposite corner: `panel_placement`; `None` (no area) leaves everything as it was and
  the tool still waits. Otherwise one panel: `PanelParams::new(stock, length, width)` with
  `Model::add_board(body, ..)` in the current editing body, pushed as one undo step labelled
  `LABEL`; the new instance becomes the selection; the first corner is forgotten so the next
  click starts another; the tool stays Panel. A `ModelError` (the rectangle is bigger than the
  sheet) sets `message` to `TOO_BIG_TEXT` and changes nothing; the first corner stays and the
  next click is another opposite corner.
- **Typed sizes**: `takes_text` accepts typed text for the tool. Enter with typed text parses
  it with `units::parse_lengths` in the model's input unit (as the Rectangle tool does). Two
  values `a,b`: `a` along `plane.u`, `b` along `plane.v`; the signs come from where the pointer
  is relative to the first corner (positive when it hasn't moved), exactly as for Rectangle.
  One value: it goes along `plane.u` and the other side is the pointer's distance along
  `plane.v`; with the pointer level with the first corner (or never moved) place nothing and set
  a message. Then the placement rule applies as for clicks (the longer side becomes the
  length, so `0.5,1.5` is a panel 1.5 long). Text that doesn't parse, has three or more values,
  or has a value that is zero or negative sets the message `Not a length` and places nothing; a
  size over the sheet sets `TOO_BIG_TEXT`. With no first corner yet it places nothing and sets a
  message. In every failure the typed text is cleared and the first corner stays.
- **Measurement**: `("Dimensions", text)`, empty until the first corner and the pointer exist,
  then the two sides along `u` and `v` as `format!("{}, {}", ..)` in the model's length format,
  as the Rectangle tool shows them.
- **Preview** (`preview_body`): with a first corner and `cursor`, the rectangle's four edges
  (`drydock_kernel::shapes::rectangle`, as for the Rectangle tool), in the context's
  coordinates; otherwise empty. Looking changes nothing in the model.
- **Esc**, **Undo**, **Redo**, a tool change: `panel.reset()` (first corner, cursor; typed text
  is cleared as for the other tools); the sheet picked stays.
- `panel_start()` is the first corner in world coordinates; `panel_hint(model)` is `None`
  unless the tool is Panel, `NO_STOCK_TEXT` without a sheet stock item, else `HINT_START` until
  the first corner is placed and `HINT_END` after.

Lengths are in the editing context's own units, as for the other tools; editing inside a scaled
group isn't specified here (the tests use the root).

## Where to look
- `Editor::click`, `Editor::pointer_move`, `Editor::text`, `Editor::key`,
  `Editor::preview_body`, `Editor::measurement`, `Editor::infer_shape_at`,
  `Editor::pick_shape_plane`, `Editor::shape_input_point`, `Editor::shape_anchor`,
  `Editor::shape_plane`, `Editor::set_shape_plane`, `Editor::click_board`,
  `Editor::add_board_between`, `Editor::enter_board` (the Board tool's versions of the same
  steps: copy their shape): `show <name>` each.
- `RectTool::handle` (`drydock_kernel::tools::rectangle`: typed `a,b` and the signs),
  `DrawPlane`, `plane_for_normal`, `shapes::rectangle`, `units::parse_lengths`.
- `Model::add_board`, `Model::board_size`, `PanelParams::new`, `PartParams::Panel`
  (`drydock_kernel::board`); `StockItem::sheet`, `StockKind::Sheet` (`drydock_kernel::stock_items`).
- `board_tool.rs` (`board_options_ui`, `effective_stock`), `App::board_options_window` and the
  status-bar `board_hint` code in `app.rs`.
- Test helpers: `World`, `options`, `assert_panel` and `wall` in `tests/panel_tool.rs`.
