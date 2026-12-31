# m22-tag-icons: icon buttons in the Tags panel

The Tags panel (`app/crates/drydock/src/tags_panel.rs`, `tags_panel`) has four text buttons.
They become the square icon buttons the other panels use (`icons::icon_button`).

| Button | Label (unchanged) | Icon | Tooltip | Enabled |
|---|---|---|---|---|
| top row, first | `Add` | `Icon::New` | `New tag` | always |
| top row, second | `No tag` | `Icon::TagOff` | `Remove the tag from the selection` | when `panel.selected > 0` |
| each tag's row | `Assign selection to <name>` | `Icon::Tag` | `Assign the selection to this tag` | when `panel.selected > 0` |
| each tag's row, at the right edge | `Delete <name>` | `Icon::Purge` (the trash can) | `Delete this tag` | always |

- The label is the accessible label passed to `icon_button`; no extra `widget_info` override is
  needed in the panel. None of the four is ever drawn selected.
- A disabled button is greyed (wrap the call in `ui.add_enabled_ui`) and does nothing.
- A disabled button still shows its tooltip: `icon_button` (`src/icons.rs`) must show the
  tooltip on hover whether or not it is enabled (`on_disabled_hover_text`). This applies to
  every icon button in the app.
- In a tag's row the eye, the name, Assign and Delete are vertically centred on one line, though
  the icon buttons are taller than the text row was. The order, the rename box, long names
  (truncated) and the panel width behave as before.
- The `No tags` text of an empty list and Entity Info's `No tag` dropdown entry stay text.
- Guide: in `docs/guide/window.md`, after the paragraph that lists the panels, add two or three
  plain sentences on the Tags panel's buttons: new tag, remove the tag from the selection,
  assign the selection to a tag (the tag icon on its row) and delete a tag (the trash can). The
  README does not change.

The two new icons (`Icon::Tag`, `Icon::TagOff`, their SVG files and `design/brand/README.md`)
are already in place.

## Where to look

- `tags_panel`, `TagsPanel`, `TagAction` in `src/tags_panel.rs`
- `icon_button`, `Icon`, `BUTTON_SIZE` in `src/icons.rs`
- `materials_panel.rs`: `add_enabled_ui` around `icon_button` for a disabled button
- Tests: `tests/tags_icon_buttons.rs` (new), `tests/tags_row_layout.rs`,
  `tests/tags_panel_width.rs`, `tests/tags_panel.rs`, `tests/tags_assign.rs`
