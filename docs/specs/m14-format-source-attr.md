# m14-format-source-attr: library sources and typed attributes, native format v10

The library client (later tasks) inserts components and materials from a library server.
A model must remember which library item each one came from, so it stays self-contained and
opens without the network. Definitions also get typed attributes (text, number, length, bool)
that later tasks and the UI use. This task adds both to the model, as undoable edits, and to
the native file as version 10.

## Already on main (skeleton)
- `meta.rs` (new module `drydock_kernel::meta`):
  - `Source { library, item, version }` (three `String`s) and `Source::new`.
  - `SourceTarget::{Definition(DefinitionId), Material(MaterialId)}`; its derived `Ord` puts
    every definition before every material.
  - `AttrValue::{Text(String), Number(f64), Length(f64), Bool(bool)}`; a length is meters.
  - Limits `MAX_SOURCE_FIELD` (256), `MAX_ATTR_KEY` (64), `MAX_ATTR_TEXT` (4096), all bytes.
  - `MetaRecord::{SetSource { target, from, to }, SetAttr { definition, key, from, to }}` with
    `inverse` done: `from` is the stored value before (`None` = there was none), `to` the
    value after (`None` = remove).
  - `Meta` (the storage: a map of sources by target, and per definition a map of attributes
    by key) with `is_empty`. Fields are private to `meta.rs`.
  - `impl Model` stubs (`unimplemented!`): `source`, `sources`, `set_source`, `attr`,
    `attrs`, `set_attr`, `remove_attr`, `apply_meta_record`; free functions
    `source_is_good`, `attr_key_is_good`, `attr_value_is_good`. Their doc comments are part
    of this spec.
- `model.rs`: `ModelRecord::Meta(MetaRecord)` (its `inverse` done), `Model::meta()` and
  `meta_mut()` (crate-private; drop its `#[allow(dead_code)]` once used), the `meta` field
  compared by `Model`'s `PartialEq`, `apply_record` sends `ModelRecord::Meta` to
  `apply_meta_record`, and new `ModelError`s `BadSource`, `BadAttrKey`, `BadAttrValue`,
  `DefinitionHasMeta(id)`, `MaterialHasSource(id)`. `Model::apply` already bumps the revision
  for meta records (they are not settings).
- `docs/format.md` already describes version 10 (records, rules, writer order). Follow it.

## To do

### Validity (`meta.rs`)
- `source_is_good`: every field not empty, at most `MAX_SOURCE_FIELD` bytes, and no
  character for which `char::is_control` is true (that includes U+0085).
- `attr_key_is_good`: 1 to `MAX_ATTR_KEY` bytes; one or more segments joined by single `.`;
  each segment is a lowercase ASCII letter followed by any number of lowercase ASCII letters,
  ASCII digits, `_` or `-`. So `a..b`, `.a`, `a.`, `a.1b`, `Width` and `é` are all bad.
- `attr_value_is_good`: text at most `MAX_ATTR_TEXT` bytes (empty is fine; control
  characters are fine, the file escapes them); a number or length must be finite; a bool is
  always good.

### Records (`apply_meta_record`)
On any error nothing changes. Check in this order:
1. The target exists: `MissingDefinition(id)` / `MissingMaterial(id)`.
2. For `SetAttr`, the key is good (`BadAttrKey`), whatever `from` and `to` are.
3. `to`, when `Some`, is good: `BadSource` / `BadAttrValue`.
4. The stored value equals `from` (`None` when there is none): else `Mismatch`.
Then store `to` (or remove the entry when `None`). When a definition's last attribute goes,
remove its (now empty) attribute map too, so `Meta`'s derived equality holds: a model that
gained and lost an attribute equals one that never had it.

### Model operations (`meta.rs`)
Each appends at most one record to `log` and applies it; on error nothing changes and nothing
is appended.
- `source(target)`, `sources()` (ascending target), `attr(def, key)`, `attrs(def)` (ascending
  key, byte order): reads; unknown ids give `None` / nothing.
- `set_source(target, Some(s) | None, log)`: sets or removes. Nothing appended when the stored
  value already equals the argument (including removing a source that isn't there). Errors:
  `MissingDefinition`, `MissingMaterial`, `BadSource`.
- `set_attr(def, key, value, log)`: adds or replaces (the type may change). Nothing appended
  when the stored value is `==` the new one. Errors: `MissingDefinition`, `BadAttrKey`,
  `BadAttrValue`.
- `remove_attr(def, key, log)`: returns the old value; `Ok(None)` and nothing appended when the
  key isn't set (a bad key is simply not set). Error: `MissingDefinition`.
The caller pushes `log` onto an `UndoStack` as usual; undo and redo then restore exactly.

### Removing what carries a source or attributes (`model.rs`)
- `ModelRecord::RemoveDefinition` is refused with `DefinitionHasMeta(id)` while the
  definition has a source or any attribute; `ModelRecord::RemoveMaterial` with
  `MaterialHasSource(id)` while the material has a source. Keep the existing checks
  (missing, mismatch, in use, not empty) first.
- `Model::remove_definition` first appends records that clear the source and then each
  attribute (ascending key), then the `RemoveDefinition`. `Model::remove_material` first
  clears the source, then removes. If the removal itself fails (in use, not empty, ...), undo
  the clearing: the model is unchanged, `log` gets nothing, and the error is the removal's.
  This keeps explode (which removes an exploded group's definition) and purging unused
  materials working, with undo bringing the source and attributes back.

### Copies
Decided: copies of a definition or material keep its source and attributes (a pasted
or imported copy is still that library item, and attributes describe the part). That
is done in a follow-up task (`m14-copy-source-attr`) in `copy.rs`; leave copying alone here.

### Native file, version 10 (`format.rs`)
- `FORMAT_VERSION` becomes 10.
- Writer (`to_text`): version `10` when `model.meta()` isn't empty, above the existing `9`
  rung; otherwise unchanged. Right after each material's line (and after its `stock` line
  if any): `source material <id> "<library>" "<item>" "<version>"` when it has a source.
  Right after each `definition` line: its `source definition ...` line when it has one, then
  one `attr <id> "<key>" <type> <value>` line per attribute in ascending key order. Types:
  `text "<escaped>"`, `number <real>`, `length <real>`, `bool on|off`. Strings go through
  `push_quoted` like names; reals print with `f64`'s `Display` like every other real (exact
  round trip, `-0` included). A non-finite number is a `WriteError::NonFinite` (the model
  never holds one, but keep the check like the other reals).
- Reader (`apply_line`): new `"source"` and `"attr"` arms, both `UnknownRecord` in versions 1
  to 9. Anywhere before `end`, inside a body or not.
  - `source`: exactly 6 tokens; token 1 the bare word `definition` or `material`, token 2 a
    `u64`, tokens 3 to 5 quoted strings; anything else `BadField`. A missing target is
    `Rejected(MissingDefinition(id))` / `Rejected(MissingMaterial(id))`. A second `source`
    for a target that already has one is `BadField`. Apply with a `SetSource` record from
    `None`; a field the model refuses comes back as `Rejected(BadSource)`.
  - `attr`: exactly 5 tokens; token 1 a `u64`; token 2 a quoted string (the key); token 3 the
    bare type word; token 4 per type: quoted string for `text`, a finite real (`parse_f64`)
    for `number` and `length`, `on`/`off` (`parse_flag`) for `bool`; anything else `BadField`.
    A missing definition is `Rejected(MissingDefinition(id))`; the same key a second time on
    the same definition is `BadField`; then apply a `SetAttr` from `None`, so a bad key is
    `Rejected(BadAttrKey)` and a too long text `Rejected(BadAttrValue)`.
  - Errors carry the record's line, as everywhere else.
- Files of version 9 and older load with no sources and no attributes.

## Tests (on the task branch)
- `crates/drydock-kernel/tests/meta.rs`: validity rules, sources and attributes through the
  model API, records logged, errors leave everything unchanged, ordering, equality, revision,
  undo/redo, raw records that mismatch, removal of definitions and materials that carry meta
  (directly, failed, through explode and purge), and a property test that any sequence of
  edits undoes exactly.
- `crates/drydock-kernel/tests/meta_format.rs`: version 10 written and read exactly, escaping,
  version choice, older versions, records anywhere before `end`, malformed and rejected
  records with their lines, duplicates, and a property test for exact round trips.
- `tests/stock.rs` and `tests/background.rs` no longer pin version 9 as the newest.

Run `run-tests -p drydock-kernel --test meta --test meta_format`, then all of
`run-tests -p drydock-kernel`: no other test may change.

## Where to look
- `meta.rs`: everything in it (`Source`, `SourceTarget`, `AttrValue`, `MetaRecord`, `Meta`,
  the stubs and their doc comments).
- `model.rs`: `ModelRecord`, `ModelError`, `Model::apply`, `apply_record` (the
  `RemoveMaterial` and `RemoveDefinition` arms), `Model::remove_material`,
  `Model::remove_definition`, `Model::apply_edit`, `Model::meta`, `Model::meta_mut`.
  `tags.rs` `apply_tag_record` is the same pattern for another sub-record.
- `format.rs`: `FORMAT_VERSION`, `to_text` (version rungs, the `material` loop with its
  `stock` line, the `definition` loop), `push_quoted`, `check_finite`, `apply_line` (the
  `"stock"` and `"definition"` arms), `expect_count`, `bare`, `quoted`, `parse_u64`,
  `parse_f64`, `parse_flag`, `rejected`.
- `docs/format.md`: the `source` and `attr` rows, their rules, writer order items 1, 3, 4.
- Tests to imitate: `tests/stock.rs` (`read_err`, the version tests),
  `tests/tags_format.rs`.
