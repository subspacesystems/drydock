# m14-library-material-reuse: equal library materials become one model material

## Problem
Two library components painted with the same library wood, for example a round leg and a
square leg that are both Walnut, give the model two materials, "Walnut" and "Walnut 2". The cut
list's materials list then shows two Walnut rows. Applying library Walnut after that adds a
third material.

Why it happens: a component's materials carry the component item's `source` (library, item,
version). Copies (`map_materials` in `copy.rs`, used by paste, `import_component` and
`import_library_item`) reuse a model material only when the material is equal (`material_matches`)
AND the source is equal. The editor's library-material calls reuse only on an equal source. So
every component brings its own copy of the same look, and library Walnut never matches a leg's
Walnut.

## The library rule
Two materials `a` (with source `sa`) and `b` (with source `sb`) are the **same library look**
(`copy::same_library_look`) when all of these hold:
- both have a texture with a library blob (`Texture::blob` is `Some`), and the blobs have the
  same `sha256`. The blob's `file` name does not count.
- the texture sizes differ by at most 1e-6 m on each axis.
- the colors differ by at most 0.5/255 on each channel, alpha (opacity) included.
- `sa` and `sb` are both `Some`, with the same `library`. Item and version do not count.

The name and the local texture `path` do not count either. A renamed library material is still
the same look: a user who renamed library Walnut to "Tabletop" gets the legs' Walnut in
"Tabletop". The rule is symmetric. A material without a library blob, or without a source, is
never a library look; it keeps today's rule.

## Which material is reused
`copy::reusable_material(model, material, source)` returns the material of `model` that
`material` with `source` becomes, or `None` when it must be added:
1. the lowest-id material that `material_matches` it with an equal source (today's rule);
2. else the lowest-id material that is the `same_library_look`;
3. else `None`.

The reused material keeps its own value (name, color, texture, local path) and its own source.
Nothing about it is changed.

## Copies (kernel)
`map_materials` keeps its first branch: the same id, if that material matches with an equal
source. After that it uses `reusable_material` in place of its own `find`. Otherwise it adds the
material as today: unique name, then `carry_material_source`. Materials added earlier in the
same paste count. So one paste that holds two equal library looks adds one material.

Paste, `copy_selection`, `import_component` and `import_library_item` all get the rule this way.
Their undo steps don't change. A paste that reuses a material adds no material record.

## The editor (app)
Add `drydock::editor::existing_library_material(model, material, from)`. It returns:
- a material of `model` whose source equals `from`, even if it was edited since (today's
  behavior, see `a_reused_material_is_the_one_in_the_model_even_if_it_was_edited`);
- else `copy::reusable_material(model, material, Some(from))`.

Use it in three places, each replacing that place's own lookup by source:
- `Editor::add_library_material`, and through it `apply_library_material`;
- `Editor::add_library_stock_with_material`, for the stock item's default material;
- the material arm of `library_panel::apply_batch` ("Add N to Model"). A material that is
  already in the model counts as skipped there, as it does now for an equal source.

The result: library Walnut applied after a Walnut leg was inserted paints with the leg's Walnut,
and a leg inserted after library Walnut uses that Walnut. Nothing else in these functions
changes: messages, undo labels, the current material, refusals of bad sources and materials.

## Out of scope
- Materials without a library blob still match only by equal value (name included) and equal
  source. Pasting a renamed plain copy twice still gives "Red 3". Leave that alone.
- No format change. Files saved earlier with "Walnut" and "Walnut 2" stay as they are; nothing
  merges materials already in a model.

## Tests
Written; they fail now on the `unimplemented!()` skeletons.
- `crates/drydock-kernel/tests/library_material_reuse.rs`: the rule (including tolerances, other
  libraries, no source, the user's own textures), preference order, paste and component import,
  names, undo, and two property tests: the rule, and that a paste adds a material exactly when
  `reusable_material` finds none and never changes the existing ones.
- `crates/drydock/tests/library_material_reuse.rs`: `add_library_material`,
  `apply_library_material`, `add_component_sourced` and `add_library_stock_with_material`
  against the fake server, plus `existing_library_material` directly.

Existing tests must keep passing, in particular `library_texture.rs` (kernel),
`copy_meta.rs`, `library_items.rs`, `library_stock_material.rs` and `library_multi_add.rs`.

## Where to look
- Kernel, `copy.rs`: `same_library_look` and `reusable_material` (skeletons, fill them in),
  `material_matches`, `map_materials`, `carry_material_source`, `insert_inner`, `import_inner`.
- Kernel types: `Material`, `Texture`, `TextureBlob`, `Source`, `SourceTarget`, `Model::source`,
  `Model::materials`, `paint::unique_material_name`.
- App, `editor.rs`: `existing_library_material` (skeleton, fill it in),
  `Editor::add_library_material`, `Editor::apply_library_material`,
  `Editor::add_library_stock_with_material`, `Editor::add_component_sourced`.
- App, `library_panel.rs`: `apply_batch` (the `Fetched::Material` arm).
- Test helpers: `tests/library_common/mod.rs` (`world`, `World::entry`, `OAK`, `RED`, `SPF`,
  `LIB`); in the kernel tests, `painted_model`, `clip_of`, `paste`, `import_leg`, `used`.
