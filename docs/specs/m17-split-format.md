# m17-split-format: one function per record type in the native-file reader

## Goal

`app/crates/drydock-kernel/src/format.rs` reads every record type inside one very long
`apply_line`. Split it so that each record type has its own function and `apply_line` only
looks at the record name and calls it. This is a refactor of the reader only.

## What must not change

- The same files are accepted and produce the same model.
- Every error is the same: `ReadErrorKind` variant (including the inner `ModelError`) and
  line number, and `FileError` from `load`.
- **The order of the checks within a record**, which decides the variant when a line is
  wrong in two ways. Move each arm's statements as they are; do not regroup them. For
  example: the version gate comes first (`UnknownRecord`); `curve` reports `NoBody` before
  reading its fields, other body records read their fields first; a repeated settings
  record is `BadField` before its values are looked at; `source` looks up its target before
  reading the quoted fields.
- The writer, the public API and `docs/format.md`.

## Structure

- `apply_line` stays a top-level function in `format.rs` named `apply_line`, at most 90
  lines (rustfmt's layout), and keeps returning `Ok(true)` only for `end`.
- These functions exist in `format.rs`, and `apply_line` calls every one of them:
  `read_end`, `read_material`, `read_stock`, `read_source`, `read_attr`, `read_stockitem`,
  `read_madefrom`, `read_board`, `read_definition`, `read_body`, `read_vertex`,
  `read_edge`, `read_face`, `read_curve`, `read_paint`, `read_texmap`, `read_instance`,
  `read_guide`, `read_tag`, `read_tagged`, `read_geolocation`, `read_units`,
  `read_background`, `read_sun`.
- `read_board` handles both `board` and `panel`. `read_source` handles every `source` line
  (it may call helpers).
- Signatures are yours. The state shared between lines (`model`, `version`, `current`,
  `seen`, `settings_seen`, `stock_seen`) may be gathered into one private struct so the
  functions take few arguments; no `#[allow(clippy::too_many_arguments)]`.
- Small shared helpers (for instance for the version gate or the "settings record seen
  twice" check) are welcome where they keep the order of checks.

## Tests

`app/crates/drydock-kernel/tests/format_split.rs`:

- `every_record_type_has_its_own_function` and `apply_line_only_dispatches` read the source
  of `format.rs` and fail until the split is done.
- The other tests pin error paths and already pass; they must stay passing.

All other format tests in the crate stay green and unchanged.

## Where to look

All in `app/crates/drydock-kernel/src/format.rs`: `apply_line`, `from_text`, `tokenize`,
`expect_count`, `parse_u64`, `parse_f64`, `quoted`, `bare`, `rejected`, `ReadErrorKind`,
`convert_v10_library_textures`. Test: `check` in `tests/format_split.rs`.
