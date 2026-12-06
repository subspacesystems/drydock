# m14-stock-field-ui: the Stock field in the material form

Add a **Stock** field to the New / Edit Material form in
`app/crates/drydock/src/materials_panel.rs`. The form's data already has it (on main):
`MaterialForm::sheet` (false = board stock) and `MaterialForm::sheet_size` (width and length in
meters, default `DEFAULT_SHEET_SIZE`, 4 x 8 ft), and `MaterialForm::material()` /
`MaterialForm::edit()` already carry them to and from `Material::stock`. What is missing is the
drawing. Acceptance tests: `tests/stock_field_ui.rs` (the first three pass already; keep
`tests/materials_panel.rs` passing).

## The field

In the form, after the texture's Width and Height rows and before OK / Cancel:

- A row with the label **Stock:** (use `field_label("Stock")` like the other rows) and two radio
  buttons, **Board** and **Sheet** (`ui.radio_value` or `selectable_value` on `form.sheet`
  with `false` / `true`). The kittest tests look for role `RadioButton` with those labels and
  its toggled state.
- While Sheet is chosen, two more rows like the texture size rows, in the model's display unit
  (the `unit` the form already uses): **Sheet width (in):** bound to `form.sheet_size[0]` and
  **Sheet length (in):** bound to `form.sheet_size[1]`, each `length_drag(..., unit)` labelled
  by its label. `(in)` is `unit_abbrev(unit)`. Nothing is drawn for the size while Board is
  chosen (the value is kept, so switching back and forth doesn't lose it).
- OK stays disabled while `form.material()` is `None`, which already covers a sheet size that
  is zero, negative or not finite.

Don't change `MaterialForm`, `MaterialAction` or the panel's other rows. The panel is about
650 lines: read only the form's part (`show materials_panel`).

## Where to look

- `materials_panel.rs`: `materials_panel` (the form block), `MaterialForm`, `field_label`,
  `length_drag` (`units_ui.rs`), `unit_abbrev`.
- `drydock_kernel::model`: `Stock`, `DEFAULT_SHEET_SIZE`.
- Tests: `harness()` and `named()` in `tests/stock_field_ui.rs`; the form tests in
  `tests/materials_panel.rs`.
