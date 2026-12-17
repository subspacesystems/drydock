# m14-library-stock-material: a library stock item brings its default material

Try-it fix (#59): boards and panels made from a library stock item were white, and no material
came into the model. A library stock item may name a default material (`default_material`, the
item id of a material in the same library, see `docs/library-protocol.md`, stock). Adding the
stock item now brings that material too.

Skeletons are on the branch (they compile; bodies are `unimplemented!`). Tests:
`app/crates/drydock/tests/library_stock_material.rs` (new). Two existing assertions in
`tests/library_panel.rs` were adapted to the new `Fetched::Stock` field. `tests/library_common`
now exports `item` and `version` for building fake-server items.

## 1. `LibrarySource::fetch_stock_with_material(&self, entry) -> Result<LibraryStock, String>`

(`library_source.rs`; types `LibraryStock { item, material }` and `DefaultMaterial` are
declared.)

- Read the stock item exactly as `fetch_stock` does (share the code: have both call one private
  reader that also returns the optional `default_material` text). `fetch_stock` itself does not
  change in behavior. Any error of the stock item is an `Err`, as now.
- `item.material` stays `None`; the editor sets it.
- No `default_material` attribute (or an empty one, as `present` treats it) gives
  `DefaultMaterial::None`.
- Otherwise the attribute names an item in this library. Fetch the item with `client.item(&id)`
  (its latest version, same as the Materials tab lists), build a `LibraryEntry` of kind
  `Material` from the answer (item id, `latest`, title) and call `fetch_material` on it. Success
  is `DefaultMaterial::Ready(Box::new(material))`. Every failure is `DefaultMaterial::Skipped(reason)`, never an
  `Err`:
  - the text is not an item id, the item doesn't exist, the library can't be reached (including
    offline with the material not cached), or `fetch_material` refuses it (bad color, texture
    too big, `min_client`...): the reason is one line, starting with the attribute's text (the
    item id), then `: `, then the underlying error's one line;
  - the item exists but is not a material: the reason is `<item id>: not a material item`.
- The reason has no newline and is never empty.

## 2. `Editor::add_library_stock_with_material(model, item, material: Option<(Material, Source)>)`

(`editor.rs`, next to `add_library_stock`.)

- Same refusals as `add_library_stock` for the item's source (`Err`, nothing changed, the message
  kept as the editor's message).
- When a model stock item already has the item's source: return its id, change nothing (no
  material added, no undo step), as `add_library_stock` does.
- Otherwise, with `Some((material, from))`: add the material the way `add_library_material`
  does (unique name, `source` record `from`, reuse of a model material whose source equals
  `from`), set the new stock item's `material` to it, and add the stock item. The result is ONE
  undo step: a single undo removes the stock item and the material and its source record when
  this call added them (a reused material stays); redo brings them back with the stock item
  still pointing at its material. Use `UndoStack::extend_last` as `add_library_material` does,
  or build one `ModelEdit`; the step is labelled `Add Stock` when the call added only the stock
  item, and any label is fine when it also added the material.
- If the material is refused (the source is not good, or the kernel refuses the material),
  return `Err` with nothing changed, including no material or undo step left behind. The caller
  then calls `add_library_stock`.
- With `None` it is `add_library_stock` (one step `Add Stock`).

## 3. The panel (`library_panel.rs`)

- The fetch job already runs off the UI thread; it now calls `fetch_stock_with_material`.
  Both fetches (stock, then the material) happen in that one worker job. `Fetched::Stock` carries
  `item` and `material: DefaultMaterial`.
- `apply_fetched` for `Fetched::Stock`:
  - `DefaultMaterial::None`: as now, `Added <name> to the model's stock`.
  - `Ready(m)`: `add_library_stock_with_material(item, Some((m.material, m.source)))`. On success
    the message is `Added <name> to the model's stock, made of <material name>` (the library
    material's name as fetched). If the editor refuses the material (`Err`), add the stock item
    alone with `add_library_stock` and say
    `Added <name> to the model's stock without a material: <the editor's message>`.
  - `Skipped(reason)`: `add_library_stock`, message
    `Added <name> to the model's stock without a material: <reason>`.
  - If adding the stock item itself fails, `Err` as now.
- Messages are one line. The app already shows the returned text as the panel's status and
  restarts texture fetching after a change; no change in `app.rs` is needed.

## Not here

Applying the default material to existing stock items, changing a stock item's material later,
choosing a different default in the panel, the Stock window.

## Where to look

- `LibrarySource::fetch_stock`, `fetch_material`, `read_version`, `present`, `required_string`
  (`library_source.rs`); `LibraryEntry`, `LibraryEntry::source`, `DefaultMaterial`, `LibraryStock`.
- `CachedClient::item`, `ItemResponse` (`drydock-library`: `client.rs`, `types.rs`).
- `Editor::add_library_material`, `Editor::add_library_stock`, `paint::create_material`,
  `Model::set_source`, `Model::add_stock_item`, `UndoStack::extend_last`, `source_is_good`
  (`editor.rs`, kernel `meta.rs`, `stock_items.rs`).
- `LibraryPanel::fetch`, `Fetched`, `apply_fetched` (`library_panel.rs`).
- Test helpers: `world()`, `World::fresh_source`, `item`, `version` (`tests/library_common/mod.rs`);
  `world_with_bad_defaults`, `add_through_panel` (`tests/library_stock_material.rs`).
