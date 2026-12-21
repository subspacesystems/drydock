# m15-library-panel-buttons: "Browse the Library..." in the Materials and Components windows

From #65: people do not find the Library. The Materials window and the Components window each get a
prominent button at the very top that opens the Library on the matching section. It needs
`m15-library-open-api` (merged into this branch before you start): `Action::LibraryAt(LibraryTab)` and the
app's private `open_library(ctx, Option<LibraryTab>)`.

## The button
- Label `Browse the Library...` (exact text; tests find it by label), drawn as the **first** widget of the
  panel, above the icon row and the Search field, in both `materials_panel` and `components_panel`.
- Full width: `egui::Button::new(label).min_size(vec2(ui.available_width(), BUTTON_HEIGHT))` or
  `ui.add_sized`. Make it stand out with the accent fill (`look` has the accent color; use it as the button
  fill with readable text, as other primary buttons do; `show button_row` / `DialogButton` in `dialog.rs` for
  how primary buttons are styled). Tooltip: "Open the Library to find ready-made components and materials"
  (adapt per panel: "...components" / "...materials").
- Always shown: with an empty list, with entries, while searching. The empty-state text and its own button
  belong to `m15-library-empty-states`; do not add them here.
- A click returns the new action: `MaterialAction::BrowseLibrary` from `materials_panel`,
  `ComponentAction::BrowseLibrary` from `components_panel`. Other controls (New..., Import, Purge confirm)
  behave as before; if a click on this button and another happen in one frame, the Library action wins.

## App (`app.rs`)
The skeleton has `unimplemented!` arms for both actions. Replace them with
`self.open_library(ctx, Some(LibraryTab::Materials))` (materials arm in `apply_material_action`) and
`Some(LibraryTab::Components)` (the `PanelAction::Component(ComponentAction::BrowseLibrary)` arm).
`open_library` does nothing without a model, which is fine: the panels only show with one.

## Tests (frozen, in the spec commit)
`tests/library_panel_buttons.rs`: each button sends its action on click and nothing before; it sits above
every other control and is at least 85% of the panel width; it is there with an empty list. The existing
panel tests must stay green (`materials_panel.rs`, `components_panel.rs`, `components_import_ui.rs`,
`materials_layout.rs`, `materials_panel_width.rs`; if one counts rows by position, the button is new top
content, so adjust only the code, never the tests).

Run `harness/bin/run-tests -p drydock`.

## Where to look
- `show materials_panel`, `show MaterialAction` in `materials_panel.rs`; `show components_panel`,
  `show ComponentAction` in `components_panel.rs`.
- `show apply_material_action` and the `PanelAction::Component` arms in `app.rs`; `open_library` (added by
  `m15-library-open-api`); `show LibraryTab` in `library_panel.rs`.
- `look` accent color, `dialog::DialogButton` for primary button styling.
- Test harness pattern: `harness` in `tests/components_panel.rs` and `tests/materials_panel.rs`.
