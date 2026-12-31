# m22-new-defaults: four panels on a first start, shadows on in new models

Issue #99.

## Panels

`DockLayout::default()` (`app/crates/drydock/src/dock.rs`): all six panels stay docked in the
right column in `PANELS` order, both widths `DEFAULT_WIDTH`, and

| Panel | Open | Collapsed |
|---|---|---|
| Entity Info | yes | **yes** |
| Materials | yes | no |
| Components | yes | no |
| Tags | yes | no |
| Shadows | no | no |
| Texture Position | no | no |

Update its doc comment. Everything else follows from the default and needs no change: a
missing or unreadable `panels` file gives it, View > Reset Panels returns to it, and a saved
file wins. `parse` stays as it is (a panel the file has no line for takes the default).

## Shadows in new models

A new blank model (startup and File > New) has `ShadowSettings::shadows` on; every other
shadow setting is the default. Set it where the blank document is made,
`Document::new_empty` in `app/crates/drydock/src/document.rs`, on the kernel model before it
goes into the document, with `Model::set_shadow_settings` and a throwaway
`ModelEdit::new()`. The new document is not modified and has no undo step (do not go through
`Editor::set_shadow_settings`). The type is `drydock_kernel::sun::ShadowSettings`.

**Do not change `ShadowSettings::default()` or anything in the kernel.** Files leave out
settings equal to the default, so changing it would turn shadows on in existing files.
Opened and imported files do not go through `new_empty` and keep their own setting.

## Docs

- `docs/guide/window.md`, "Toolbars and panels": say what a first start shows, with the
  words "Entity Info (collapsed), Materials, Components and Tags", and that a new model has
  "shadows on" (View > Shadows turns them off). Saved panel layouts are kept, and Reset
  Panels gives the first-start layout.
- `README.md`: in the sun and shadows feature bullet, say that new models start with
  "shadows on".

## Tests

`app/crates/drydock/tests/new_defaults.rs`. Some existing tests were adjusted to the new
default (they now build the two-panel layout they need).

## Where to look

- `DockLayout::default` (dock.rs), with `Panel`, `PanelId`, `PANELS`
- `Document::new_empty` (document.rs)
- `Model::set_shadow_settings`, `Model::shadow_settings`, `ModelEdit` (drydock-kernel)
- `docs/guide/window.md`, `README.md`
