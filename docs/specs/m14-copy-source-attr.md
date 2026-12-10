# m14-copy-source-attr: copies keep their source and attributes

`m14-format-source-attr` gave definitions and materials a `source` (which library item they
came from) and definitions typed attributes. Every way of copying them must carry both: a
pasted or imported copy is still that library item, and the attributes describe the part.
All copy paths live in `crates/drydock-kernel/src/copy.rs`; only that file changes.

## Rules
- A copy of a definition gets the original's source (if any) and every attribute, equal
  values and keys. A copy of a material gets the original's source (if any).
- Editing a definition never clears its source or attributes (nothing to do: just don't add
  any clearing). A copy of an edited definition still carries them.
- Wherever copying reuses an existing definition or material instead of making a new one,
  the meta must match too, so reuse never drops or swaps a source or an attribute:
  - **Material match:** two materials match when the `Material` values are equal (`==`, as
    today) and their sources are equal (both `None`, or both `Some` and `==`).
  - **Definition match:** the existing reuse test in `insert_inner` gains one more
    condition: the model's definition has the same source and the same attributes (same
    keys, `==` values) as the clipboard's.
- All meta goes in as ordinary records (`Model::set_source`, `Model::set_attr`) in the same
  `ModelEdit` as the copy, so undo, redo and the rollback on any error restore exactly. Never
  write the storage directly.

## To do (`copy.rs`)

### `extract` (the clipboard)
After each material is added to the snapshot, give it the source the material has in
`model` (same id). After each definition is added (`add_definition_with_body`), give it the
definition's source and attributes from `model`. Only what the selection reaches comes along
(definitions and materials that aren't copied leave their meta behind).

### `insert_inner` (paste, Move with copy, paste into another model, mesh import)
- Materials: by id when the model's material under the same id matches (value and source);
  else the first matching material in ascending id order; else a new material with a unique
  name (as today) that also gets the clipboard material's source.
- Definitions: reuse only when the existing conditions hold and the meta matches (above).
  A new definition (groups always, components when not reused) gets the clipboard
  definition's source and attributes, added right after `add_definition`.
- The "Clipboard" holder group made for loose geometry has no meta (it is exploded anyway).

### `import_component` (native and DAE component import)
- Materials: the same matching rule as `insert_inner`. Write it once (for example a private
  `map_materials(model, clip, edit) -> Result<BTreeMap<MaterialId, MaterialId>, ModelError>`)
  and use it in both; on an error in `import_component`, roll back as the other errors do.
- Every copied definition (they are always new) gets its clipboard definition's source and
  attributes. The new component made from the source's root gets none.

Suggested private helpers: `carry_definition_meta(model, to, source_model, from, log)` and
`carry_material_source(...)`, both `Result<(), ModelError>`, and
`same_definition_meta(a, a_id, b, b_id) -> bool`. Clipboard values are already valid, so the
setters won't refuse them; still pass their errors on as `CopyError::Model`.

## Out of scope
Stock items, "made from" and board parameters are not copied by this task (a later task).
No UI and no format change.

## Tests (on the task branch)
`crates/drydock-kernel/tests/copy_meta.rs`: the clipboard keeps the meta of what it reaches;
paste into another model and into the same model; copied groups; paste after the meta
changed makes its own copy; an identical definition is reused only when its meta matches;
material matching by value and source; undo and redo; a refused paste (a cycle) leaves no
meta behind; component import directly and from a saved file, with material matching and
name clashes; edited definitions keep their source; property tests that paste and import
followed by save and load keep sources and attributes, and that copy in place undoes exactly.

Run `run-tests -p drydock-kernel --test copy_meta`, then all of `run-tests -p drydock-kernel`:
no other test may change (`tests/copy.rs`, `tests/import_component.rs` keep passing as is).

## Where to look
- `copy.rs`: `extract`, `insert_inner`, `import_component`, `rollback`, `definition_order`,
  `used_materials`.
- `meta.rs`: `SourceTarget`, `Source`, `AttrValue`, `Model::source`, `Model::set_source`,
  `Model::attrs`, `Model::set_attr`.
- `model.rs`: `Model::add_definition_with_body`, `Model::add_material`,
  `Model::add_definition`, `ModelEdit`.
- `paint.rs`: `unique_material_name`; `component.rs`: `unique_definition_name`.
- Test helpers in `copy_meta.rs`: `table`, `assert_table_meta`, `build`,
  `assert_meta_carried`.
