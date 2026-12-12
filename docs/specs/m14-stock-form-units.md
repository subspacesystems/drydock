# m14-stock-form-units: new stock items start at round sizes in the model's units

Sign-off of M14 found that `StockForm::new_board` starts at 0.019 x 0.089 m. In an inch model the form shows 0.75 / 3.50 but stores 0.748 x 3.504 in, so a 30 in board drawn from the defaults has 78.63 in³ instead of 78.75 and board feet are slightly off.

## What to build

The defaults of the Add forms depend on the model's input unit (`model.length_format().input_unit()`), passed in so the form stays a pure function:

- `StockForm::new_board(unit: Unit)` and `StockForm::new_sheet(unit: Unit)` (`drydock_kernel::units::Unit`). The skeleton on the branch already has the signatures (the parameter is still unused) and the two call sites in `stock_ui` pass the model's unit. `StockForm::edit` passes `Unit::Meter`; every field it needs is overwritten from the item, so the unit does not matter there.
- `Unit::Inch` and `Unit::Foot`: board thickness 0.01905 m (3/4 in) and width 0.0889 m (3-1/2 in); sheet thickness 0.01905 m. The sheet's width and length stay `DEFAULT_SHEET_SIZE` (4 x 8 ft, already exact).
- `Unit::Millimeter`, `Centimeter`, `Meter`: unchanged, board 0.019 x 0.089 m. The sheet stays 0.019 m too (decision of the spec writer: one default per kind, same thickness as the board's, so the old tests keep their meaning; 18 mm plywood is one edit away).
- Use named constants for the two sets of sizes. Nothing else changes: the other fields, `problem`, `item`, the table.

## Tests (already written, do not edit)

`crates/drydock/tests/stock_ui.rs`: `new_forms_start_with_defaults` (now with `Unit::Millimeter`), `new_forms_start_at_round_sizes_in_the_model_units`, `an_inch_board_from_the_defaults_has_exact_volume`, `the_add_buttons_use_the_model_unit` (drives Add Board / Add Sheet in an inch model with kittest). Other tests in the file only had their calls updated.

## Where to look

- `show StockForm::new_board`, `show StockForm::new_sheet`, `show StockForm::edit`, `show stock_ui` in `app/crates/drydock/src/stock_ui.rs`
- `show LengthFormat::input_unit` and `show Unit` in `app/crates/drydock-kernel/src/units.rs`; `show Model::length_format`
- `DEFAULT_SHEET_SIZE` in `drydock_kernel::model`
- Test helpers in `tests/stock_ui.rs`: `model_mm`, `add`
