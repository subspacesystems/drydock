# m15-library-menu: File > Library... and Ctrl+Shift+L

#65: the Library is easy to miss. Add it to the File menu and give it a shortcut. Both menu items (File and
Tools) send the existing `Action::Library` ("the last or default section", the same thing the Tools item
does today). No new action or effect: `viewstate.rs` and `app.rs` stay as they are.

## Menu (`chrome.rs`)
- File menu: add `menu_item(ui, None, "Library...", "Ctrl+Shift+L", false)` directly after "Import..." and
  before the separator that precedes the Export items. Clicking sends `Action::Library` and closes the menu.
- Tools menu: keep "Library..." and give it the same shortcut text `"Ctrl+Shift+L"` (now `""`).
- Shortcut text is written in the Linux form; `menu_item` already converts it for the OS
  (`shortcuts::shortcut_text`), so Mac menus show `⇧⌘L`. Do not special-case anything.

## Key (`input.rs`)
- In `input::key`, add `"L" if ctrl_shift => Some(Action::Library)`. I checked `input.rs` and `shortcuts.rs`:
  Ctrl+Shift+L is free, and plain `L` stays the Line tool. No change to `shortcuts.rs`: `shortcut_modifiers`
  already maps egui's `command` to `ctrl`, so it is ⌘⇧L on macOS and Ctrl+Shift+L elsewhere (a Mac Control key
  alone does not trigger it).
- Text fields and prompts: `App::global_input` already returns early when `egui_wants_keyboard_input()`, so
  the shortcut does nothing while a text field has focus. Don't add other guards; the Library opens exactly
  as the Tools item does (no model: nothing happens).

## User guide
- `docs/guide/shortcuts.md`: add the row `| File > Library | \`Ctrl+Shift+L\` |` after the Save As row.
- `docs/guide/library.md` (and `files.md` if it lists File items): say it opens from **File > Library** or
  **Tools > Library**, and with `Ctrl+Shift+L` (`⌘⇧L` on a Mac). Our own words, short.
- `tests/guide_coverage.rs` is updated (File > Library item, `Ctrl+Shift+L` shortcut); it must stay green.

## Tests
`app/crates/drydock/tests/library_menu.rs` (frozen): both menu items with label and shortcut text on Linux,
Windows and Mac, the click sends `Action::Library`, `input::key("L", ctrl+shift)` and the Mac ⌘ chord map to
the Library, plain `L` is still Line. The existing `the_tools_menu_opens_the_library` and
`mac_shortcuts.rs` tests must keep passing.

## Where to look
- `menu_bar`, `menu_item`, the File menu (`top_menu(ui, "File", ...)`) and the Tools "Library..." item in `chrome.rs`.
- `input::key`, `Action::Library` in `input.rs`.
- `shortcuts::{shortcut_text, shortcut_modifiers, set_os}`.
- `App::global_input` in `app.rs` (read only).
- Test helpers: `menu_harness` / `open` pattern in `tests/mac_shortcuts.rs` and `tests/library_menu.rs`.
- Guide: `docs/guide/shortcuts.md`, `docs/guide/library.md`, `tests/guide_coverage.rs`.
