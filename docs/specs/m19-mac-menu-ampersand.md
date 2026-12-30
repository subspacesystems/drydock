# m19-mac-menu-ampersand: keep `&` in Mac menu labels

## Problem

On macOS, `muda` 0.17 reads `&` in a menu text as a mnemonic marker and drops it: `&&` shows
as `&`, a single `&` disappears. A recent file called `Nuts & Bolts.drydock` loses its `&` in
the menu bar.

`muda` does this for submenu titles, plain items, the predefined Hide item, and `set_text` on
any item (tick items included). It does **not** do it when a `CheckMenuItem` is created: that
text is shown as given.

## What to do

1. `native_menu.rs`: `pub fn escape_ampersands(text: &str) -> String` returns `text` with every
   `&` doubled and nothing else changed.
2. `app_menu_mac.rs`: pass the text through it, written inside the call's own argument list
   (no `let` beforehand), for:
   - `Submenu::with_id` (the title)
   - `MenuItem::with_id` (the label)
   - `PredefinedMenuItem::hide` (the label)
   - every `set_text` (plain and tick items)
3. `CheckMenuItem::with_id` keeps the label **unescaped**, or a new tick item would show `&&`.
   Add a short comment there saying why.

`NativeMenuBar` keeps the labels as they are (no escaping in `native_menus`), so `changes()`
and `choose()` are unaffected. Ids are never escaped. Linux and Windows are unchanged.

## Tests

`tests/native_menu_ampersand.rs` (listed in `tests/it.rs`; do not edit either).
`app_menu_mac.rs` compiles only on macOS, so one test reads its source and checks which calls
use the function; the `macclippy` gate compiles it.

## Where to look

- `escape_ampersands`, `native_menus`, `NativeMenuBar` in `native_menu.rs`
- `build_submenu`, `NativeAppMenu::apply_changes` in `app_menu_mac.rs`
