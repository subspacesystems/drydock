# m15-symbol-font: frozen test `symbols_draw_inside_their_text_row` is impossible to pass as written

The implementation is done (generator, rebuilt TTF, README hash, Mac screenshot style),
and the other 18 tests in `symbol_font`, `shortcut_glyphs`, `fonts` pass. The frozen test
`app/crates/drydock/tests/symbol_font.rs::symbols_draw_inside_their_text_row` has two
independent bugs:

1. `let _ = ctx.run_ui(egui::RawInput::default(), |ui| { ... });` drops a `FullOutput`
   without clearing its `textures_delta`. In epaint 0.36.2 `TexturesDelta` has a `Drop`
   `debug_assert!` that panics on any unapplied delta
   (`epaint-0.36.2/src/textures.rs:337`). Every other test in this repo captures the output
   and calls `textures_delta.clear()`. This panic happens on the first frame before any of
   the test's assertions can complete.
2. The test asserts `checked == 4` ("four symbols in the sample text"), but the laid-out
   string `"Save ⇧⌘S ⌥X"` contains three symbols (`⇧`, `⌘`, `⌥`); the glyph list confirms
   there are exactly three.

I verified with a temporary copy of the test that, once the delta is cleared, all of the
rect/height/width assertions pass for all three symbols in both families; only the count
assertion (3 vs 4) then fails. No font implementation can make either assertion pass, and
the test is frozen / I must not edit it, so I stopped here as the rules require.

Suggested fixes in the frozen test:
- capture the `FullOutput` and call `output.textures_delta.clear();` after each `run_ui`.
- assert `checked == 3` instead of `4`.
