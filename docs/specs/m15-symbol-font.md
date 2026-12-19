# m15-symbol-font: rebuild ShortcutSymbols.ttf with correct outlines

## Problem

In the macOS screenshots ⌘ draws as a filled square with an offset open square, then dots climbing
up and right out of the menu. `app/crates/drydock/assets/fonts/ShortcutSymbols.ttf` has broken
`glyf` data: TrueType simple-glyph coordinates are deltas from the previous point, carried across
contours, but the generator restarted at (0,0) for each contour, so each contour is offset by the
last point of the one before. Points reach (5300, 4851) on a 1000 em. ⌥ is wrong the same way; ⇧
(one contour) is fine. No generator was committed.

Also, the screenshot harness (`shot_ui`) shows Linux `Ctrl+N` labels on Linux, so the Linux
example run can't show what the Mac job shows.

## What to build

1. **Generator** `app/crates/drydock/assets/fonts/make_shortcut_symbols.py`: Python 3, stdlib only
   (no fontTools). Starts with the SPDX line and `Copyright (C) 2026 Subspace Systems` as
   comments. Writes `ShortcutSymbols.ttf` next to itself, byte-for-byte reproducibly (fixed
   timestamps, no clock). Tables: `head`, `hhea`, `maxp`, `OS/2`, `hmtx`, `cmap` (format 4:
   U+2318, U+21E7, U+2325), `loca` (long or short, your choice, consistent with `head`), `glyf`,
   `name`, `post` (format 3). Glyphs: `.notdef` (an empty or box outline), then the three symbols.
   - `glyf` deltas: each point is stored as the difference from the previous point *in the whole
     glyph*, never reset per contour. Compute them from absolute points in one pass.
   - Correct `checksumAdjustment` (0xB1B0AFBA minus the whole-file sum), table checksums, table
     records sorted by tag, tables 4-byte aligned, `head.indexToLocFormat` matching `loca`.
   - Units per em 1000, ascent 800, descent -200, advance 1000 (or ~800 if the glyphs sit better;
     one value for all three is fine). Every point inside x 0..advance, y 0..~720.
   - Run it once and commit the resulting TTF. Running it twice must give identical bytes.
2. **Glyph designs** (ours, drawn from geometric primitives; nothing copied from another font).
   Stroke weight close to Roboto Regular's stem (about 80–90 units).
   - ⌘ (place-of-interest sign): a square outline whose four corners each carry a round loop
     (a ring, drawn with quadratic curves; off-curve points allowed). Ink about 700 high, centred
     in the advance. Use even-odd-safe winding: outer contours clockwise, inner (holes)
     counter-clockwise, as TrueType's nonzero rule needs.
   - ⇧ (upwards white arrow): an outline up arrow, hollow, not filled: arrowhead and shaft as one
     outer contour with a smaller inner contour (the hole).
   - ⌥ (option key): a top-left horizontal bar, a diagonal stroke down to a bottom-right
     horizontal bar, and a separate top-right horizontal bar.
3. **README**: the `ShortcutSymbols.ttf` row of `app/crates/drydock/assets/fonts/README.md` names
   `make_shortcut_symbols.py` and gives the new file sha256 (64 lowercase hex in backticks, as
   today). Keep "original" and the licence text (GPL-3.0-or-later, Subspace Systems).
4. **Screenshot harness**: fill in `screenshots::apply_mac_style(ctx)` (skeleton on the branch): it
   calls `shortcuts::set_os(ctx, look::Os::Mac)`. Call it from `install_look` (before anything
   else) so every shot, in `mac_shots` and the macOS job alike, shows Mac labels on every OS.
5. **Cargo**: the dev-dependency `skrifa.workspace = true` is already added (same 0.44 as
   Cargo.lock; no new crate).

## Tests (frozen; `crates/drydock/tests/symbol_font.rs`)

- `every_symbol_has_sane_outlines`: parse with skrifa; each symbol is in the cmap, has contours,
  advance 500..1000, every point within x 0..advance and y -200..800, ink at least 300×300
  units and within y -20..760.
- `symbols_draw_inside_their_text_row`: lays out "Save ⇧⌘S ⌥X" at 14 px in Proportional and the
  medium family; each symbol's drawn rect lies in the row (±1 px), is at least half the row high,
  and is no wider than its advance+2. If a correct font fails only because the test's rect
  formula (`row.pos + glyph.pos + uv_rect.offset`, size `uv_rect.size`) differs from how epaint
  places glyphs, stop and say so in the task's question: don't edit the test.
- `readme_hash_matches_the_font`, `the_generator_is_committed_next_to_the_font`.
- `the_screenshot_style_is_mac`.

Existing `shortcut_glyphs.rs` and `fonts.rs` tests must stay green; don't change
`look::font_definitions`'s family order or the shortcut-text logic.

## Verify yourself

Run the generator, then `run-tests -p drydock --test symbol_font --test shortcut_glyphs --test
fonts`. Optionally `cargo run -p drydock --example mac_shots -- DIR` and look at
`02-file-menu.png`: ⌘N and ⇧⌘S should be clean glyphs, no stray dots.

## Where to look

`look::SHORTCUT_SYMBOLS`, `look::font_definitions`, `look::Os`, `shortcuts::set_os`,
`shortcuts::os`, `screenshots::install_look`, `screenshots::apply_mac_style`,
`screenshots::shot_ui`, `screenshots::SHOTS`, `tests/shortcut_glyphs.rs` (`Atlas`,
`each_symbol_is_drawn_with_pixels`), `tests/fonts.rs`, `examples/mac_shots.rs`.
