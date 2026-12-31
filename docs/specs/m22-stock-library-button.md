# m22-stock-library-button: "Browse the Library..." in the Stock window

From #97. The Materials and Components windows have a "Browse the Library..." button at the top
(`m15-library-panel-buttons`). The Stock window (Tools > Stock) gets the same one, opening the Library on
its Stock tab.

## Already in place (skeleton)
- `StockEvent::BrowseLibrary` exists; nothing returns it yet.
- `tool_windows::stock_window` returns a `StockWindowResult { changed, browse_library }`; `browse_library`
  is always false for now.
- The app already opens the Library on `LibraryTab::Stock` when `browse_library` is true. No change there.

## The button (`stock_ui.rs`, `stock_ui`)
- Label `Browse the Library...` (exact text; tests find it by label), the **first** widget, above the row
  with Add Board..., Add Sheet..., Edit... and Remove.
- Same look as the one in `materials_panel`: `look::primary_button_sized`, the full available width,
  `icons::BUTTON_SIZE` high. Tooltip: "Open the Library to find ready-made stock".
- Always shown and enabled: with no stock, with items, with a form open.
- A click makes `stock_ui` return `StockEvent::BrowseLibrary`. The selection and any open form stay as they
  are. If another control also produced an event in the same frame, the Library event wins.

## The window (`tool_windows.rs`, `stock_window`)
For `StockEvent::BrowseLibrary`, return `browse_library: true` and `changed: false`. It adds no undo step,
leaves the model alone and leaves the Stock window open. It does not depend on there being an editor.

## Docs
- `docs/guide/stock.md`, "The Stock window": say that Browse the Library... at the top opens the Library on
  its Stock section, where items can be added to the model.
- `docs/guide/library.md`, the paragraph on ways to open the Library: add that the Materials, Components
  and Stock windows each have a Browse the Library... button that opens it on the matching tab.
- `README.md`, the Library bullet: add the button to the ways of opening it, in a few words.

The guide test looks for the exact text `Browse the Library...` in both guide pages.

## Tests (frozen, in the spec commit)
`tests/library_panel_buttons.rs` (the Stock tests at the end) and
`browsing_the_library_from_the_stock_window_changes_nothing` in `tests/tool_windows.rs`. The existing
Stock tests (`stock_ui.rs`, `stock_profile_ui.rs`) and dialog layout tests stay green.

Run `run-tests -p drydock`.

## Where to look
- `show stock_ui`, `show StockEvent` in `stock_ui.rs`.
- `show stock_window` in `tool_windows.rs` (and `StockWindowResult` above it).
- `show materials_panel` for the existing button; `show primary_button_sized` in `look.rs`.
