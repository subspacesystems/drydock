# m15-library-toolbar: a Library button on the default toolbar

From #65: the Library should be easy to find. The default toolbar gets a Library button (icon of our own,
tooltip "Library") that opens the Library window, the same as Tools > Library....

## Design
Toolbars hold `Tool` values and every layer (layout file, customize list, strip, icons) is keyed on them, so the
button is a **command tool**: `Tool::Library`. It is never the active tool. The skeleton already adds the
variant, its arms in every exhaustive `match` (cursor tables answer `None`, the editor ignores it), the
`TOOL_BUTTONS` / `TOOL_GROUPS` / `icons::TOOLS` entries (last, after Zoom; the camera group is now
`[Orbit, Pan, Zoom, Library]`), the layout-file word `"library"`, and the icon `design/brand/icons/library.svg`
(three books on a shelf, drawn by `generate_icons.py`; no cursor). Do not change these.

## What is left (all in `crates/drydock/src`)
- **Selecting it:** `ViewState::apply(Action::SelectTool(Tool::Library))` returns `Effect::Library` and leaves
  `view.tool` as it was. `app.rs` already maps `ToolbarEvent::Select(tool)` to `Action::SelectTool(tool)` and
  handles `Effect::Library` (`m15-library-open-api` made it raise an open window), so nothing else is needed
  there. Check that the status bar and the editor never see `Tool::Library` as the current tool.
- **Tooltip:** `toolbars::tool_tooltip(Tool::Library)` is `"Library"` (no empty parentheses); other tools
  keep `"Label (Key)"`. `tool_shortcut(Tool::Library)` stays `""` (the shortcut comes with
  `m15-library-menu`).
- **Tools menu:** the groups loop in `chrome::menu_bar` draws a row per tool. Skip `Tool::Library` there: the menu
  keeps its one existing "Library..." item (`Action::Library`) and no bare "Library" row.
- **Saved layouts:** in `toolbars::add_new_tools`, if no toolbar holds `Tool::Library` and some toolbar holds
  `Tool::Zoom`, insert `Library` right after `Zoom` in the first toolbar that holds Zoom (use `spot_after`).
  A layout with no Zoom, or that already has Library, is returned as written; `HEADER` and the file format do
  not change. Known limit, as for Follow Me: a user who removes the button from every toolbar but keeps Zoom
  gets it back at the next load.
- **Customize list:** nothing to add; `available_tools` reads `TOOL_BUTTONS`.
- **Guide:** `docs/guide/library.md` says one sentence that the Library is also a button at the end of the
  Camera toolbar. `guide_coverage` must stay green (`shortcuts.md` rows need no change: a tool with an empty
  shortcut is skipped by that test).
- **Cursor art:** `cursor_art.rs` and the cursor tests iterate tools; if any now trips over `Tool::Library`,
  skip it there (it has no cursor) rather than adding art. Do not add `library` to `TOOLS` in
  `generate_icons.py`.

## Tests (already in the spec commit; do not edit)
- `tests/library_toolbar.rs`: tables and default toolbar, tooltip, icon file, strip click reports
  `ToolbarEvent::Select(Tool::Library)`, `apply` gives `Effect::Library` and keeps the tool, one Tools-menu
  "Library..." item, old-layout migration, customize list and file word.
- Counts updated: `offset_ui.rs`, `toolbar_customize_lists.rs`, `icons_svg.rs` (names and counts), `menus.rs`
  (the Tools menu lists every tool but Library), `guide_coverage.rs`.

Run `harness/bin/run-tests -p drydock`.

## Where to look
- `show Tool`, `show TOOL_BUTTONS`, `show TOOL_GROUPS`, `show menu_bar` (the Tools menu part) in `chrome.rs`.
- `show ViewState::apply` in `viewstate.rs` (the `Action::SelectTool` arm and `Action::Library`).
- `show add_new_tools`, `show spot_after`, `show tool_tooltip`, `show available_tools` in `toolbars.rs`.
- `show icons::TOOLS`, `icons::svg` in `icons.rs`; `docs/guide/library.md`.
- Test helpers: `toolbar_strip` harness in `tests/library_toolbar.rs` (copy of `tests/toolbar_ui.rs`), `tools_harness` in
  `tests/followme_ui.rs`.
