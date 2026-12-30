# m19-menu-model: the menus described as data

A native macOS menu bar (`m19-mac-menu-bar`) has to be built from the same description as the
in-window one. This task moves the menu tree out of the drawing code into a data model that the
in-window bar is drawn from. **A pure refactor: nothing the user sees or does changes.** Every
existing test stays as it is and passes.

## The model (`src/menu_model.rs`)

The skeleton holds the types and signatures; fill in the functions.

- `menu_model(state, toolbars, platform)` builds the whole tree: the five menus `file`, `edit`,
  `view`, `tools`, `help` with every row, separator and submenu, in today's order. It needs no
  `egui::Context`: what the menus now read from the context or the build comes in as
  `MenuPlatform`.
- It is the only description of the menus. A native menu must be buildable from it alone, so
  nothing about which rows exist, their text, state, tooltip or effect may stay in the drawing code.
- Labels, shortcuts (Linux spelling), order, separators and enabled and checked conditions are
  exactly those of `menu_bar_inner` today. `tests/menu_model.rs` lists the ids and rows.
- `checked`: `Some` for today's check rows (and Fit Check), and for tool rows, which are
  `Some(true)` for the current tool. `icon`: the tool rows only. `hover`: the recent files only
  (the full path). Recent file labels come from `recent_labels`; `menubar.rs` keeps that function.
- Ids never depend on the state: a changed label (Undo, the projection item) keeps its id.
- `toolbar_entries(layout)`: one check row per toolbar (`view.toolbars.<index>`, its name, ticked
  when visible), a separator, Customize... and Reset Toolbars....
- `apply(command, toolbars)`: `Action(a)` sets `MenuOutcome::action`. `ToggleToolbar(i)` flips
  that toolbar's visibility and sets `toolbars_changed`; with no layout or no such toolbar it does
  nothing. The other two set their flag.
- `MenuModel::item(id)` searches submenus too. `MenuModel::choose(id, toolbars)` is `apply` on that
  item's command; an unknown id, a menu's id or a disabled item gives `MenuOutcome::default()`.

## Drawing (`src/menubar.rs`)

- `menu_bar_inner` builds the model once per frame, with `app_menu::installed(ctx)` and
  `update_ui::supported()` for the platform, and draws the bar from it. A clicked row's command
  goes through `menu_model::apply`, so a click and `choose` cannot differ.
- Drawing rules: an item with an icon is a `menu_item` with that icon, `selected` when
  `checked == Some(true)`; any other item with `checked` is a `menu_check_item`; the rest are
  `menu_item`. A disabled item is drawn inside `add_enabled_ui(false, ..)`.
- As today, every row closes the menu when clicked **except** a toolbar's show/hide row, and the
  Toolbars submenu stays a `submenu_button` labelled with the submenu's title.
- `toolbars_menu` (`src/toolbars.rs`) stays public with the same behavior (other tests call it),
  but draws the rows of `toolbar_entries` and does not spell them out again. Keep the function
  names `tests/menubar_split_layout.rs` requires (`toolbars_submenu` among them).
- `MenuState`, `MenuOutcome`, `menu_bar`, `menu_bar_with_toolbars` keep their signatures.
- The pop-up code (`menu_popup.rs`, its `MENU_LABELS`, arrow stepping) is not part of this task.

## Where to look

`menu_bar_inner`, `menu_item`, `menu_check_item`, `toolbars_submenu`, `recent_labels`, `MenuState`,
`MenuOutcome` (`src/menubar.rs`); `toolbars_menu`, `ToolbarsMenuEvent`, `tool_key`,
`ToolbarLayout::set_visible` (`src/toolbars.rs`); `TOOL_GROUPS`, `TOOL_BUTTONS`, `tool_shortcut`
(`src/chrome.rs`); `show_in_window`, `installed` (`src/app_menu.rs`); `supported`
(`src/update_ui.rs`); `submenu_button` (`src/menu_popup.rs`).
