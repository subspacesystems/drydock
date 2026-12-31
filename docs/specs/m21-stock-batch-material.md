# m21-stock-batch-material: stock added several at once gets its default material

A library stock item can name a default material. **Add** on one item attaches it (`apply_fetched`);
**Add N to Model** (`apply_batch`) drops it. Fix that, and let adding an item again give a material
to a model stock item that has none.

## Editor: `add_library_stock_with_material`
When the model already has a stock item with the same source:
- it has no material and `material` is `Some`: give it that material. The material is reused or
  added by the same rules as for a new stock item (`existing_library_material`, else added under a
  unique name with its source). Only `material` of the stock item changes (the user's own edits to
  the item stay). One undo step "Add Stock" covers the material and the change. Boards made from the
  item stay boards and follow (`Model::set_stock_item` does this).
- if the material is refused: `Err`, nothing changes, no undo step.
- it already has a material, or `material` is `None`: nothing changes (as today). Never replace.

## `apply_fetched` (one item)
After adding, the status says what the model's stock item really has:
- it has a material: `Added {name} to the model's stock, made of {that material's name}`. This holds
  whatever `DefaultMaterial` says, so an item the user made of something else is not reported as
  made of the library's material.
- it has none: `... without a material: {reason}` (skipped or refused), or the plain
  `Added {name} to the model's stock` (`DefaultMaterial::None`), as today.

## `apply_batch` (several)
For each stock item:
- **New:** `Ready` adds it with the material, as one item does. If the material is refused, add the
  item without it and record (name, the editor's message) in `without_material`. `Skipped(reason)`
  adds it and records (name, reason). `None` adds it. All count in `added`; if the item itself is
  refused it goes to `failed` only.
- **Already in the model:** counts in `skipped`, as today. With `Ready` and no material on the model's
  item, give it the material as above. If it still has no material and one was meant (skipped or
  refused), record it in `without_material`. An item that has a material is never recorded.
- Everything, materials given to existing items included, stays in one undo step
  `Add from Library` (a single step may keep its own label, as today).
- `editor.message()` is `None` afterwards.

## `batch_summary`
When `without_material` is not empty, add the part
`{n} without a material ({name}: {reason}; {name}: {reason})` after "already in the model" and before
"failed". Other parts are unchanged.

## `apply_library_replies` (`tool_windows.rs`)
A batch that only gave materials (`added == 0`) still returns true: the model changed (for example,
the undo count grew).

No README change.

## Tests
`tests/library_multi_add_material.rs` (part of `it`). `tests/library_multi_add.rs` and
`tests/library_stock_material.rs` stay green.

## Where to look
- `apply_batch`, `apply_fetched`, `BatchReport`, `batch_summary` (`library_panel.rs`)
- `Editor::add_library_stock_with_material`, `Editor::add_library_stock`,
  `existing_library_material` (`editor/library_ops.rs`)
- `Editor::set_stock_item` (`editor/stock_ops.rs`), `Model::set_stock_item`,
  `Editor::merge_undo_since`
- `apply_library_replies` (`tool_windows.rs`)
- `DefaultMaterial` (`library_source.rs`)
- test helpers in `tests/library_multi_add_material.rs`: `stock_world`, `batch`, `single`, `add_bare`
