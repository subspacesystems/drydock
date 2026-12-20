# m15-library-empty-states: an empty Components or Materials list points to the Library

From #65. When a model has no components (or no materials), the panel says so and offers a button that opens
the Library on the matching section. Needs `m15-library-panel-buttons` (merged into this branch before you
start): `ComponentAction::BrowseLibrary` and `MaterialAction::BrowseLibrary`, already wired in `app.rs` to
open the Library on Components / Materials. Do not add a second way to open the Library and do not touch
`app.rs`: the new buttons return the same actions.

## Components panel (`components_panel.rs`)
- Truly empty = the model has no non-group definitions (the branch that today shows "No components").
  Keep the label `No components` exactly. Below it add the label `Find ready-made ones in the Library.` and a
  button `Get components from the Library` that returns `ComponentAction::BrowseLibrary` on click.
- "No matches" (definitions exist, the search hides them all) stays as it is, with no button.
- With at least one non-group definition listed, no empty-state text or button.

## Materials panel (`materials_panel.rs`)
- Truly empty = `model.materials()` has no entries. Today the list shows only the "Default" row. Below the
  Default row add the label `No materials` and `Find ready-made ones in the Library.` and a button
  `Get materials from the Library` returning `MaterialAction::BrowseLibrary`. Shown whatever the search says.
- When the model has materials but the search hides every row (Default included), show the label
  `No matches`, no button. (Today nothing is shown.)
- With at least one material, no empty-state text or button.
- The always-on top button `Browse the Library...` from the previous task is untouched.

Both buttons work in list and tiles view. The button is an ordinary (not accent-filled) button, left aligned,
under the text.

## Tests (frozen, in the spec commit)
`tests/library_empty_states.rs`: for each panel, an empty model shows the text and the button and a click
returns the Browse action (nothing before the click); a model with one component / material has no such
button; a search with no matches shows `No matches` and no button. Existing panel tests stay green
(`components_panel.rs` `empty_messages` still finds `No components`).

Run `harness/bin/run-tests -p drydock`.

## Where to look
- `show components_panel` (the `listed` / "No components" branch), `show ComponentAction`.
- `show materials_panel`, `show material_entries`, `show MaterialAction`; `Model::materials`, `Model::definitions`.
- Test pattern: `harness` and `define` in `tests/components_panel.rs`, `harness` and `add` in
  `tests/materials_panel.rs`.
