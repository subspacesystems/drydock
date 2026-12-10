# m14-library-source: components, materials and stock from the library

Builds on `docs/library-protocol.md`, `m14-library-cache` (`CachedClient`, `Answer`, the fake
server in `drydock_library::fake`) and `m14-stock-items` / `m14-format-source-attr` (stock
items, `source` records). It adds, in the app crate (`crates/drydock`):

1. the library list (only the official library),
2. `LibrarySource: ModelSource` for component items, reusing `fetch_component` unchanged,
3. calls that read a material item or a stock item, and `Editor` calls that put components,
   materials and stock into the model with a `source` record.

No panel and no wiring of the real HTTP transport here (`m14-library-panel` does that). Everything
runs against the fake server. Everything inserted is copied into the model, so a saved file opens
without the library.

Acceptance tests (run `run-tests -p drydock --test library_source --test library_items`, and
`-p drydock-kernel --test undo_extend`):
- `crates/drydock/tests/library_source.rs` (23): the list, entry ids, listing, fetching and
  importing components.
- `crates/drydock/tests/library_items.rs` (22): materials, apply to selection, stock, saved file.
- `crates/drydock/tests/library_common/mod.rs`: the fake library the tests use (finished; read
  its doc comment for which items exist). Do not change it.
- `crates/drydock-kernel/tests/undo_extend.rs` (4): `UndoStack::extend_last`, already done.

## Already on the branch
- `UndoStack::extend_last(edit) -> bool` in `drydock-kernel/src/model.rs`, finished and tested:
  it adds an applied edit's records to the newest undo step, so one undo takes both back.
- `drydock/src/library_source.rs`: the skeleton with every type, field and signature; the doc
  comments are part of this spec. `unimplemented!("m14-library-source")` bodies; `libraries`,
  `library_url`, `LibraryEntry::source`, `entry_id`, `parse_entry_id` and `LibrarySource::{library,
  client}` and `name` are already done.
- `drydock/src/editor.rs`: four stubs after `import_component`: `import_component_sourced`,
  `add_library_material`, `apply_library_material`, `add_library_stock`.

## Changes outside the skeleton (do these first)
- `crates/drydock/Cargo.toml`: under `[dependencies]` add `drydock-library = { path =
  "../drydock-library" }` and `serde_json = "1"` (the tests and the attribute reading use it).
  `image` is already there. Commit the `Cargo.lock` change.
- `crates/drydock/src/lib.rs`: add `pub mod library_source;` (alphabetical, before `model_source`).
- `Cargo.toml` of the workspace needs nothing (members are `crates/*`).

## The library list
- `OFFICIAL_LIBRARY_ID` is `"official"`, the library id that goes into every `source` record.
- `OFFICIAL_LIBRARY_URL` is the one place the address is written (a test counts occurrences in
  `src/`). It is a placeholder until the server is deployed; changing it never touches a test.
- `libraries()` is the built-in list: exactly the official library. There is no UI and no setting
  to add libraries. `library_url(id)` looks one up.
- The native file records the library id in each `source` record; nothing else about the list is
  saved.

## `LibrarySource`
Holds an `Arc<CachedClient>`, the library id, the app's version text and a files folder. `new`
sends nothing and creates no folder. All calls are synchronous and may block; they are for
worker threads (module doc says so).

### Listing (`entries`, `list`)
- `entries(query, kind)` asks `CachedClient::catalog` with `CatalogQuery { q: query.trim(), kind:
  Some(kind), cursor, ..Default }` and follows `next` until it is `None` or `MAX_LIST_PAGES` (20)
  pages were read. The text goes to the library's own search, which matches titles, tags,
  categories and attributes; this side does no other matching and never requests a blob. Items
  whose kind is not `kind` are skipped. `LibraryEntry` copies the summary (`item`, `version =
  latest`, `kind`, `title`, `tags`, `thumb`).
- Failures come back as one line starting `Library: ` and the `LibraryError`'s text. A cached
  answer (fresh or stale) is returned like any other, so listing works offline after one visit.
- `ModelSource::list(query)` is `entries(query, Component)` as `SourceEntry { id: entry_id(item,
  latest), title, format: Some(Native) }`. `name()` is `"Library"`.
- Entry ids are `"<item id>#<version>"`. A fetch gets exactly that version (versions never
  change), and the source record is built from the same id (`source_of`), so what was fetched and
  what is recorded cannot differ even if a newer version appeared in between.

### Fetching a component (`ModelSource::fetch`)
1. Parse the id (`"<title>: not a library entry"` otherwise). Read the version with
   `CachedClient::version`, then check it (shared with materials and stock): its kind is the
   expected one (`"<title>: not a component item"`) and, when it has `min_client`,
   `version_at_least(app_version, min)` is `Some(true)` (`"<title>: needs Drydock <min> or newer"`;
   `None` is "bad min_client"). Library errors become `"<title>: <LibraryError text>"`.
2. Folder: `files_dir/components/<library>/<item id with '/' as "__">/<version>/`. For every file
   of the version except `thumb.png`, get it with `CachedClient::file` and write it at its own
   relative path under that folder (parents created), unless a file with the same bytes is already
   there. A file whose name ends in `.png`, `.jpg` or `.jpeg` (any case) must be a readable image
   no larger than `MAX_TEXTURE_PX` on a side (`check_texture_size`); otherwise the whole fetch is
   an `Err` that names the title.
3. No `model.drydock` in the version: `"<title>: the item has no model.drydock"`.
4. Result: `SourceModel { file_name: "<stem>.drydock", bytes: the model's bytes, format: Native,
   origin: Some(<folder>/model.drydock) }`. The stem is the title with each control character and
   each of `/ \ : * ? " < > |` replaced by `_`, then trimmed of whitespace and of trailing dots
   and spaces; empty becomes the item id's last segment. `fetch_component` then names the
   definition after the stem, and the native reader finds textures next to `origin`.

`import_library_component(editor, model, source, entry)` is `fetch_component` followed by
`Editor::import_component_sourced` with `source.source_of(entry)`. Nothing changes on any `Err`.

### Materials (`fetch_material`)
Reads the version named by the entry (checks as above, kind `material`). Attributes (JSON `null`
counts as absent; unknown keys are ignored; all lengths are meters):
- `color`: required, four finite numbers each in 0..=1 (`[r, g, b, a]`, the same as a native
  material). Else `"<title>: the color is not four numbers from 0 to 1"`.
- `texture` (a file name of the version) and `texture_size_m` (`[w, h]`, both finite and > 0) come
  together: one without the other is an `Err`. The texture file name must end in `.png`, `.jpg` or
  `.jpeg`, the file must be a readable image within `MAX_TEXTURE_PX`, and its bytes are written to
  `files_dir/textures/<sha256 of the bytes>.<png|jpg|jpeg>` (not rewritten when already there).
  `Material::texture` is `Texture { path: that file's path as text, size }`. On an `Err` nothing
  stays in the textures folder (check before writing).
- `wood.species`, `wood.cut`, `finish`: strings, copied to the result for display when they are
  strings. The model keeps no attributes on materials, so they go no further.
- The material is named after the item's title, with `Stock::Board`. `LibraryMaterial::source` is
  `entry.source(library)`.

### Stock (`fetch_stock`)
Reads the version (kind `stock`) into a `StockItem`: `name` = the title, `nominal` (required
string), `thickness` from `thickness_m` (required), `grain` (required: `"length"`, `"width"`,
`"none"`), `material: None` (`default_material` is read by nobody here; the panel may offer it
later), `source: Some(entry.source(library))`. Kind: lumber when `width_m` is present (and then
`lengths_m` must be a non-empty list of numbers: `StockKind::Board { width, lengths }`, in the
order given); sheet when `sheet_size_m` (`[length, width]`) is present and `width_m` and
`lengths_m` are not (`StockKind::Sheet`). Both, neither, a wrong type, a missing required key or a
result `stock_item_is_good` refuses is an `Err` naming the title. Extra keys are ignored.

## The `Editor` calls (`editor.rs`)
All four keep the editor's usual contract: an `Err` is one line, also kept as `editor.message()`,
and nothing changed (model and undo stack).
- `import_component_sourced(model, source, name, from)`: refuses a `from` that
  `meta::source_is_good` refuses with `"Can't import <name>: bad library source"` (name trimmed,
  blank = "Component") before doing anything; else `import_component`, then `set_source` on the new
  definition in the same undo step through `UndoStack::extend_last` (one step, label "Import
  Component"; undo removes both, redo restores both).
- `add_library_material(model, material, from)`: a material that already has the source `from`
  (search `model.sources()`) is reused: no change, no undo step, and it becomes the current Paint
  Bucket material. Otherwise `paint::create_material` with the label "Add Library Material"
  (unique name: `White oak`, then `White oak 2`; a user's own material of the same name is never
  reused, only a source match is), `set_source` in the same step, current material set. Reuse is
  by item and version, so another version is another material.
- `apply_library_material`: the same, then `paint::paint` on the selection with `Side::Front`
  and label "Paint" (a second undo step, only when it changes something). Empty or edge-only
  selection: the material is still added, result `Ok`. The selection is left alone.
- `add_library_stock(model, item)`: `item.source` must be `Some` and `source_is_good`, else `Err`.
  A stock item of the model with an equal source is reused (same id, no step). Otherwise
  `add_stock_item` (label "Add Stock").

## Not here
The library panel and its threads, the real HTTP transport and cache folder wiring, thumbnails,
following `default_material`, applying a material to a face side other than the front, adding other
libraries, and the "texture files in a saved model" question (a texture is an image file next to the
model, as for every material; the panel decides where `files_dir` is, for example beside the open
document).

## Where to look
- `model_source.rs`: `ModelSource`, `SourceEntry`, `SourceModel` (`into_model` uses `origin`),
  `SourceFormat`, `fetch_component`, `import_component_from`; `tests/model_source_wire.rs` for how
  a source is tested.
- `drydock-library`: `cache::{CachedClient, Cache, ManualClock, Answer}` (`catalog`, `version`,
  `file`), `CatalogQuery`, `Version`, `Kind`, `Id`, `BlobHash::of`, `check_texture_size`,
  `version_at_least`, `LibraryError`, `fake::FakeServer`; `docs/library-protocol.md` for the
  attribute keys.
- Kernel: `meta::{Source, SourceTarget, source_is_good}`, `Model::{set_source, source, sources}`,
  `stock_items::{StockItem, StockKind, Grain, stock_item_is_good}`, `paint::{create_material, paint,
  Side}`, `UndoStack::extend_last`, `Material`, `Texture`, `Stock`.
- `editor.rs`: `Editor::{import_component, create_material, add_stock_item, place_definition}`,
  `selection`, `self.material`, `self.undo`; tests use `Editor::key(EditKey::Undo | Redo, ..)`,
  `undo_stack()`, `select`.
