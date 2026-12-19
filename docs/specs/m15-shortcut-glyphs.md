# m15-shortcut-glyphs: ⌘ ⇧ ⌥ render everywhere, not only after `look::apply`

The macOS screenshots show `?` where ⌘ should be (and `??` for Save As, ⇧⌘S). Roboto has no ⌘ ⇧ ⌥, so the
app carries its own small font, `assets/fonts/ShortcutSymbols.ttf`. Today it is appended to the font families
only inside `look::apply`. Other code installs `look::font_definitions()` alone (the screenshot harness,
`chrome::about_window`, `chrome::status_hint`, `dialog.rs`), so those paths lack the symbols.

## Change

- `look::font_definitions()` adds the `ShortcutSymbols` font data and pushes it **last** onto all four
  families: Proportional, Monospace, `medium()`, `mono_medium()`. Every caller gets it.
- `look::apply` then uses `font_definitions()` unchanged: no second insertion, no second push (a font listed
  twice in a family is a bug).
- `look::SHORTCUT_SYMBOLS` is now `pub` (done in the skeleton commit) so tests can compare bytes.
- No change to the layout of the other four fonts; Roboto stays first, so text without these symbols measures
  exactly as before (`tests/fonts.rs::apply_installs_the_same_fonts`).
- `assets/fonts/README.md` gets a row for `ShortcutSymbols.ttf`: an original three-glyph font drawn for this
  project (own work, no third-party glyphs), licensed with the app (GPL-3.0-or-later, copyright Subspace
  Systems), with its sha256. Say plainly that Roboto has no ⌘ ⇧ ⌥.
- The font is already checked by the planner: its cmap maps U+2318, U+21E7 and U+2325, each to a glyph with
  contours. If your test finds an empty or wrong outline, replace the font with one we draw ourselves (still own
  work) and record that in the README. Do not take glyphs from any other font.

## Tests (already written; do not edit)

- `tests/shortcut_glyphs.rs`:
  - `font_definitions_alone_carry_the_symbols`: a bare `egui::Context` with only
    `set_fonts(look::font_definitions())` (no `apply`) has glyphs for "⌘⇧⌥" in all four families.
  - `each_symbol_is_drawn_with_pixels`: for each of ⌘ ⇧ ⌥ in each family, the laid-out glyph has an advance
    greater than zero, a non-empty atlas rectangle, and at least one lit pixel in the font atlas; the three
    symbols' atlas rectangles differ from one another.
  - `the_screenshot_harness_installs_the_symbols`: runs `screenshots::shot_ui` in a kittest `Harness` (no
    `apply`) and checks the four families have the glyphs.
  - `symbol_font_is_bundled_and_documented`: `SHORTCUT_SYMBOLS` is a TrueType file, and the README names it.
- `tests/fonts.rs` is updated: five font keys, each family is its Roboto file followed by `ShortcutSymbols`.

## Where to look

- `look::font_definitions`, `look::apply`, `look::SHORTCUT_SYMBOLS`, `look::medium`, `look::mono_medium`
  (`show <name>`).
- `screenshots::shot_ui` and its private `install_look` (fonts are installed on its first frame).
- `chrome::about_window`, `chrome::status_hint`, `dialog.rs` (callers that need no change after the fix).
- Tests: `tests/fonts.rs`, `tests/mac_shortcuts.rs::the_app_glyphs_exist_in_the_loaded_fonts`.
- `assets/fonts/README.md`.
