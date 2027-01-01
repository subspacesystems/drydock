# m22-library-instance-material: a library item's default finish

Milestone M22 (issue #101). Kernel (`meta.rs`, `model.rs`, `copy.rs`, `paint.rs`,
`format.rs`), one editor file, the sample library server and docs.

## The problem

A library component's `model.drydock` holds one instance of the item's definition. A publisher
can put a material on that instance and leave the faces unpainted, so that the item arrives
with a default finish and one paint-bucket click on the instance changes it. Today
`import_library_item` copies only the definition and placing makes `material: None`, so the
finish is lost.

## What to build

A definition may have a **finish**: a material that new instances of it are placed with. It is
stored in the model, so it survives save and reopen, and placing from the Components panel
gets it too. It is not a rendering fallback: it only sets `Instance::material` when an
instance is created by placing.

### Kernel: the record (`meta.rs`; skeletons `finish`, `set_finish`)

- `Model::finish(definition) -> Option<MaterialId>` and
  `Model::set_finish(definition, material, log)`, a new `MetaRecord` variant (with its
  inverse), checked in `apply_meta_record` like `SetSource` (`MissingDefinition`,
  `MissingMaterial`, `Mismatch`). No record when unchanged.
- `remove_definition` clears the finish in the same edit; applying `RemoveDefinition` while
  one is set is `DefinitionHasMeta`.
- A finish **uses** its material: `material_in_use` (so `remove_material` refuses) and
  `paint::unused_materials` (so Purge keeps it). Purging the definition frees the material.

### Kernel: copying (`copy.rs`)

- A definition's finish goes with it wherever `carry_definition_meta` runs (`extract`, paste,
  import), its material mapped by the same material map as face materials. `extract` puts
  the finish materials of the definitions it takes into the clipboard.
- `same_definition_meta` compares the (mapped) finish too.
- `import_library_item`, when `sole_definition(source)` is `Some(d)` and the root instance has
  a material: the new definition's finish is that material, mapped (reused or renamed as for a
  face material, texture and source record included). It wins over a finish `d` itself has in
  `source`. Same single undo step. Every other source is unchanged.
- Also fix: the `CopyError::Empty` returns in `import_inner` that come after `map_materials`
  must `rollback` first, so an empty item leaves no material behind.
- `adopt_finish(model, definition, source, undo, label) -> Result<bool, CopyError>`
  (skeleton): when `definition` has no finish, `source` has a sole definition and its root
  instance has a material, bring that one material in (same reuse and naming; nothing else of
  `source`) and set it as the finish, in one undo step, and return `true`. Otherwise `false`,
  with the model and undo stack untouched.

### Kernel: the file (`format.rs`, `docs/format.md`)

- `finish <definition id> <material id>`, version 13: both must already exist, at most one per
  definition (`BadField` for a second), anywhere before `end`; unknown in versions 1 to 12.
- `FORMAT_VERSION` is 13. A writer uses 13 only when a definition has a finish. The record is
  the definition's last, after `board` or `panel`.
- Update the record table, the version rules, the writer order and the version list in
  `docs/format.md`.

### Editor (`editor/component_ops.rs`)

- `click_place`: the new instance's `material` is `model.finish(definition)`.
- `add_component_sourced`, reuse path (a definition already has the source `from`): call
  `copy::adopt_finish(model, id, source, &mut self.undo, "Import Component")` before
  returning. It matters only for a definition an earlier release inserted; errors map to
  messages as the import's do. It still returns `(id, false)`.
- Instances already placed are never repainted. Copy, paste and duplicate of instances are
  unchanged.

### Sample library server (`drydock-library/examples/test_server/sample.rs`)

Add a component `component/appliances/refrigerator`, "Refrigerator", category `Appliances`: a
box 0.9 m wide, 0.75 m deep, 1.8 m tall, **no face materials**, with an untextured material
"Stainless steel" (about `[0.72, 0.73, 0.74, 1.0]`) on the one root instance. Add it to
`ALL_IDS` in the order the catalog lists items. The other components stay as they are.

### Docs

- `docs/library-protocol.md`, "What each kind carries", component: a material on the root
  instance is the item's default finish; leave faces unpainted where it should show. Only
  the single-instance shape has one. Builds that read format 13 apply it (earlier ones ignore
  it).
- `docs/guide/library.md`, Insert: some components arrive with a finish; click the component
  with the paint bucket to change it.

## Tests (frozen)

- `crates/drydock-kernel/tests/library_finish.rs`
- `crates/drydock/tests/library_insert_finish.rs`
- `crates/drydock-library/tests/test_server.rs` and `sample_assets.rs` (the new item)
- `crates/drydock-kernel/tests/library_texture.rs` (the format version)

Run: `run-tests -p drydock-kernel --test it`, `run-tests -p drydock --test it library_`,
`run-tests -p drydock-library`.

## Where to look

- `sole_definition`, `import_library_item`, `import_inner`, `map_materials`,
  `reusable_material`, `carry_material_source`, `carry_definition_meta`,
  `same_definition_meta`, `extract`, `insert_inner`, `rollback`
- `MetaRecord`, `Model::set_source`, `Model::apply_meta_record`, `Model::remove_definition`,
  `Model::material_in_use`, `unused_materials`
- `FORMAT_VERSION`, `to_text`, `read_madefrom`
- `Editor::add_component_sourced`, `Editor::click_place`
- `component_model`, `add_component`, `ALL_IDS` (sample server)
