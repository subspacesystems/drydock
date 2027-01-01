# m22-menu-split: a Make menu, and a Tools menu with only 3D view tools (#98)

The Tools menu is long and holds things that are not tools. A new **Make** menu takes them.

## Behaviour

The menu bar is File, Edit, View, Tools, **Make**, Help. The menu's id is `make`, its title
"Make".

**Make** holds, in this order (ids, labels):

1. `make.stock` "Stock..."
2. `make.cut_list` "Cut List..."
3. `make.print_setup` "Print Setup..."
4. separator
5. `make.fit_check` "Fit Check" (ticked while a check shows)
6. `make.grow` "Grow by Clearance"
7. `make.shrink` "Shrink by Clearance"

Each keeps the action, the enabled and checked rules and the (missing) icon and shortcut it
has now. Only the menu and the id prefix change.

**Tools** holds the tool groups as now, a separator, then `tools.text_3d` "3D Text..." (it is
placed by clicking a face, so it stays). `tools.library` goes away: **File > Library...** and
Ctrl+Shift+L (handled by `input::key`) stay as they are.

`MENU_LABELS` gains "Make" before "Help", so opening by name and the arrow keys work. The
macOS menu bar is built from the same model and needs no code of its own.

## Text that names the old paths

- `board_tool::NO_STOCK_TEXT` and `panel_tool::NO_STOCK_TEXT` say "Make > Stock".
- Guide (`docs/guide/`): every "Tools > Stock / Cut List / Print Setup / Fit Check / Grow by
  Clearance / Shrink by Clearance" becomes "Make > ...". Remove "Tools > Library"; in
  `files.md` and `library.md` name **File > Library** (and Ctrl+Shift+L) only. `window.md`
  lists the menus: say Tools has the drawing and editing tools and 3D Text, and add a line
  for **Make** (stock, cut list, printing and fit). Pages to check: `cut-list.md`,
  `stock.md`, `printing.md`, `files.md`, `library.md`, `window.md`.
- `README.md`: in the feature list, say that the stock list, cut list and 3D printing
  commands are in the **Make** menu (the text `**Make** menu` must appear). README
  screenshots are not part of this task.
- Fix code comments that give the old paths (`input.rs`, `app.rs`, `menubar.rs`).

## Tests

The layout tests already expect the new menus, including `tests/menu_model.rs` and
`tests/native_menu.rs`. Do not edit tests. `screenshots.rs` only opens File and Edit, so it
needs no change.

## Where to look

- `menu_model` (the function in `src/menu_model.rs`; builds `tools`, ends with
  `menus: vec![...]`), its helpers `row` and `action`, and `Menu`
- `MENU_LABELS` in `src/menu_popup.rs`; `request_menu`
- `NO_STOCK_TEXT` in `src/board_tool.rs` and `src/panel_tool.rs`
