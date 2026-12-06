# m14-material-stock: a material's stock type

A material says how it is bought: as boards (lumber sold by length) or as sheets of one size
(plywood and the like). The cut list's materials list (a later task) counts board feet for the
first and sheets for the second. This task adds the field to the model and the native file.

## Already on main (skeleton)
- `model::Stock { Board, Sheet { size: DVec2 } }`, `Default` = `Board`; the size is width and
  length in meters. `model::DEFAULT_SHEET_SIZE` is 4 x 8 ft (1.2192 x 2.4384 m).
- `Material::stock`; `Material::new` sets `Board`. Every `Material { .. }` literal in the
  workspace has the field.
- `ModelError::BadStock`, and `model::stock_is_good`, which `ModelRecord::AddMaterial` and
  `SetMaterial` and `paint::create_material` / `edit_material` already apply: a sheet size that
  isn't finite and > 0 on both axes is refused, as a bad texture size is. Undo of an edit
  already restores the field because it is part of `Material`.

## To do: the native file, version 9 (`format.rs`, `docs/format.md`)
- `FORMAT_VERSION` becomes 9.
- New record `stock <material id> sheet <width> <height>` (reals, meters), written on the line
  right after its `material` record, only for a material whose stock is a sheet. A board has no
  record. Reals are written like the texture size reals (`f64::to_string`), so round trips are
  exact.
- Writers use the lowest version that holds the model, as before: a model with at least one
  sheet material writes `9` (this is the highest rung of the existing chain: `9` first, then 8
  and so on); a model without one writes what it wrote before. Nothing else about the output
  changes.
- Reader: a `stock` record in a file of version 1 to 8 is `UnknownRecord`. In version 9 it must
  have exactly 5 tokens, the second a `u64` id, the third the bare word `sheet`, the last two
  reals; anything else is `BadField` (a non-number size too). A material that doesn't exist is
  `Rejected(ModelError::MissingMaterial(id))`. A second `stock` record for one material is
  `BadField`. A finite size that isn't > 0 on both axes, or a non-finite one that parses
  (`inf`, `NaN`), is refused by the model the same way a bad texture size is
  (`Rejected(ModelError::BadStock)`, or `BadField` where the number itself doesn't parse the way
  the existing real parser decides). Errors carry the `stock` record's line.
  Apply it by replacing the material with `SetMaterial` (or build the material before
  adding it, whichever keeps the existing reader structure).
- Files of version 8 and older load every material as `Board`.
- `docs/format.md`: title "version 9", the `stock` record in the table, the unknown-record
  sentence, the writer order (item 3: `stock` follows its `material`), the writer's version
  rung, and "- 9 (M14): adds the `stock` record" under Versions.
- Tests that pinned version 8 as the current version must not break: `tests/background.rs`
  already says `>= 8` on main.

## Tests
`crates/drydock-kernel/tests/stock.rs` (on the task branch): type defaults, bad sizes refused by
the model and by create/edit, undo/redo of a stock edit, version 9 read and exact write, older
files, the unknown record in version 8, malformed records with their lines, a duplicate record,
and a property test for exact round trips. Run `run-tests -p drydock-kernel --test stock`, then
the other kernel tests: no existing format test may change.

## Where to look
- `model.rs`: `Material`, `Stock`, `DEFAULT_SHEET_SIZE`, `stock_is_good`, `texture_size_is_good`,
  `ModelError::BadStock`, `ModelRecord::AddMaterial` / `SetMaterial`.
- `format.rs`: `FORMAT_VERSION`, `to_text` (version choice, the `material` loop),
  `apply_line` (the `"material"` arm), `ReadErrorKind`, `parse_f64`, `expect_count`, `bare`.
- `paint.rs`: `create_material`, `edit_material`.
- `docs/format.md`.
- Tests to imitate: `tests/texture_format.rs` (`V3`, `kind_at`), `tests/background.rs`.
