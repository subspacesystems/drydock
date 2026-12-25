# m17-cutlist-cache: build the cut list only when its inputs change

The open Cut List window calls `tool_windows::cut_list_table` every frame, which walks the whole
model. Keep the last tables and build them again only when an input changes. Nothing the user
sees changes: same rows, same text, same frame on which a change shows, same CSV.

## What to do

The skeleton is in `cutlist_ui.rs`: `CutListCache`, held in `CutListDialog::cache`.

1. Implement `CutListCache::get(model, scope, format)`. The key is
   `(model.cache_key(), scope, format)`. When it equals the stored key, return a clone of the
   stored `Arc` (the same allocation). Otherwise build with `cut_list_table(model, scope, format)`,
   store it in a new `Arc` with the key, add 1 to `computed`, and return it.
2. In `tool_windows::cut_list_window`, get the scope and `can_select` from `cut_list_scope`
   (once), and the tables from `dialog.cache.get(model, &scope, Model::length_format(model))`.
   `can_select` is worked out every frame, as now: it is not part of what is cached.

## Why the key has these three parts

- `Model::cache_key()` is (identity, revision). Every change to geometry, instances, names,
  materials, tags, stock and board values bumps the revision, also through undo and redo, and a
  new, loaded or cloned model has a new identity.
- It does **not** change when the length format is set, undone or redone, so the format is its
  own part of the key.
- The selection matters only through the scope: with "Selection only" off the scope is the whole
  model whatever is selected, so selecting things then builds nothing.

## Not changed

- `tool_windows::cut_list_table` and the CSV save (`app/windows.rs`) keep building fresh tables.
- No kernel changes.

## Where to look

- `CutListCache`, `CutListDialog`, `cut_list_table` (in `cutlist_ui.rs`)
- `cut_list_window`, `cut_list_scope` (in `tool_windows.rs`)
- `Model::cache_key`, `Model::length_format`
- `DescribeCache` (`entity_info.rs`): the same pattern, already in the app
- Tests: `tests/cutlist_cache.rs`
