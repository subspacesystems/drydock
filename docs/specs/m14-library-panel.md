# m14-library-panel: the Library window

Builds on `m14-library-source` (`LibrarySource`, `LibraryEntry`, `Editor::{import_component_sourced,
add_library_material, apply_library_material, add_library_stock}`), `m14-library-cache`
(`CachedClient`, `Answer`) and `m14-net-transport` (`drydock_net::NativeTransport`). It adds
**Tools > Library...**: a window to search the library, browse its categories, and put a component,
a material or a stock item into the open model. Network work never runs on the UI thread. With no
network the window shows what the cache holds and says so; with nothing cached it shows a message.

Thumbnails are **not** in this task (`m14-library-thumbnails`): rows show the title and tags only.
Do not fetch or decode blobs for display here.

Acceptance tests (run `run-tests -p drydock --test library_panel`, and
`-p drydock-guide --test text_more`, `-p drydock --test guide_coverage`):
- `crates/drydock/tests/library_panel.rs` (30): the pure helpers, the panel against the fake server
  (`library_common`, from `m14-library-source`; do not change it), the window with egui_kittest,
  the offline cases and the Tools menu item.
- `tests/guide_coverage.rs` (the `Tools > Library` entry) and `drydock-guide/tests/text_more.rs`
  (the `library.md` page: title, headings, words, contents order).

## Already on the branch (skeleton)
- `Action::Library` / `Effect::Library` (`input.rs`, `viewstate.rs`), the **Tools > Library...**
  menu item right after Stock (`chrome.rs`), and an empty `Effect::Library => {}` arm in
  `app.rs` for you to fill. The menu test passes already.
- `drydock/src/library_panel.rs`: every type, field and signature; the doc comments are part of
  this spec. Bodies are `unimplemented!("m14-library-panel")`. It is **not** in `lib.rs` yet.

## Do these first
- `crates/drydock/src/lib.rs`: `pub mod library_panel;` after `library_source`.
- `crates/drydock/Cargo.toml`: `drydock-net.workspace = true` under `[dependencies]` (the
  `drydock-library` and `serde_json` lines come with `m14-library-source`). Commit `Cargo.lock`.
- `docs/guide/SUMMARY.md`: `- [Library](library.md)` right after Stock (the page order is tested).

## `LibrarySource` additions (`library_source.rs`)
The window needs the offline flag and a category filter, which `entries` does not give.
```rust
pub struct SearchResult { pub entries: Vec<LibraryEntry>, pub offline: bool, pub truncated: bool }
impl LibrarySource {
    pub fn search(&self, query: &str, kind: Kind, category: &str) -> Result<SearchResult, String>;
    pub fn category_tree(&self, kind: Kind) -> Result<(CategoryTree, bool), String>;
}
```
- `search` is today's `entries` with `CatalogQuery.category` set (trimmed; empty = none).
  `offline` is true when any page's `Answer.offline` was; `truncated` when `MAX_LIST_PAGES` cut the
  list off. `entries(q, kind)` becomes `search(q, kind, "")` without the flags; its tests stay green.
- `category_tree` is `CachedClient::categories(Some(&kind))` as `(value, answer.offline)`.
- Errors are one line starting `Library: `, as for `entries`.

## The panel (`library_panel.rs`)
`LibraryPanel` is the window's state plus one channel (`std::sync::mpsc`) the worker threads
answer on. `new` sends nothing and starts nothing.

- **Search** (`search`, `set_tab`, `set_category`): bumps `serial`, sets `searching`, clears
  `selected`, `status` and `error`, and starts a `std::thread` that runs
  `source.search(query.trim(), tab.kind(), &category)` and `source.category_tree(tab.kind())`.
  Reply `Search { serial, result }`: `Ok` carries a `Listing` (`categories` from `category_rows`;
  a failed tree call only leaves `categories` empty, it does not fail the search; `offline` is
  the OR of both flags). The thread calls `ctx.request_repaint()` last. A search with no source
  sets `error = "The library is not available"` and starts nothing.
- **Fetch** (`fetch`): the thread runs `fetch_component` (on a `SourceEntry { id:
  entry_id(item, version), title, format: Some(Native) }`; `from = source.source_of(&entry)`),
  `fetch_material` or `fetch_stock`, wrapping the result as `Fetched`. `fetching` holds the title
  meanwhile. Fetching is the slow part (blobs, textures); the model is changed only later, on the
  UI thread, by `apply_fetched`.
- **`poll`**: drains the channel without blocking. `Search` replies whose serial is not the newest
  are dropped (and do not end `searching`). A fetch failure sets `error` and keeps the listing.
  `busy()` is `searching || fetching.is_some()`, so it stays true until `poll` has taken the
  reply; the tests rely on that.
- **`apply_fetched`** as its doc comment says. Messages: `Inserted <name>`, `Applied <title>`,
  `Added <title>`, `Added <title> to the model's stock`, where `<title>` is the material's or the
  stock item's `name`. The editor's own refusal text is the `Err`.

`library_root` is pure (no folder is made): Windows `<local_app_data>\Drydock\library`; elsewhere
`<xdg_cache_home>/drydock/library` when the variable is set, non-empty and absolute, else
`<home>/.cache/drydock/library`; `None` without the variable the platform needs.

## The window (`library_ui`, `library_window`)
Top to bottom (every label exact, tests find them by it):
1. **Tabs:** three `selectable_label`s `Components`, `Materials`, `Stock` (`LibraryTab::label`); a
   click calls `set_tab`.
2. **Search row:** the label **Search:** (`dialog::field_label`) with a single-line text field
   `labelled_by` it bound to `panel.query`, and a button **Search**. The button and Enter in the
   field (`lost_focus` with Enter pressed) call `search`. A `egui::Spinner` and the text
   `Searching...` (or `Getting <title>...` while fetching) show while `busy()`.
3. **Two columns:** left, in a `ScrollArea`, the categories: a selectable **All** (selected when
   `category` is empty), then one selectable row per `listing.categories` entry, indented by
   `depth`, text `<name> (<count>)`; a click calls `set_category` with the row's path. Right, in
   a `ScrollArea`, one selectable row per entry: the title (a `selectable_label`; a click sets
   `selected`), the tags in small weak text after it. Keep the row layout simple: a later task
   puts thumbnails in it.
4. **Actions**, disabled (`add_enabled`) until a row is selected and while a fetch runs; the set
   depends on the tab: Components **Insert**; Materials **Apply** and **Add to Model**; Stock
   **Add to Model**. **Apply** is `fetch(index, true)`, the others `fetch(index, false)`.
5. **Messages**, each a label, in this order when it applies:
   - `listing.offline`: **`Offline: showing what is stored on this computer.`**
   - `listing.truncated`: `Only the first items are shown. Narrow the search to see more.`
   - the listing exists and has no entries: **`No items found`**.
   - `panel.error()` in the warning colour, exactly its text; when there is no listing as well, a
     second label **`Nothing for this search is stored on this computer.`**
   - `panel.status` as plain text.

`library_window` is `library_ui` in a `dialog::dialog_window` titled `Library`, about 640 x 460,
bound to `panel.open`, like `cut_list_window`.

## The app (`app.rs`)
- `App` holds a `LibraryPanel`, built at start with `source = None` and made on first use: a
  `make_library_source()` that reads `library_root` from the environment (`cfg!(windows)`,
  `XDG_CACHE_HOME`, `HOME`, `LOCALAPPDATA`), creates `<root>/cache` and `<root>/files`
  (`create_dir_all`; `None` when that fails), opens `Cache::open(<root>/cache, OFFICIAL_LIBRARY_ID,
  CacheConfig::default(), Arc::new(SystemClock))`, builds `CachedClient::new(Arc::new(
  drydock_net::NativeTransport::new(..)), OFFICIAL_LIBRARY_URL, <app version text>, cache)` and
  `LibrarySource::new(Arc::new(client), OFFICIAL_LIBRARY_ID, <app version text>, <root>/files)`.
  Check `show TlsTransport::new` and `show WinHttpTransport::new` for the constructor; nothing
  Windows-only may be written without `winclippy` staying clean. The app version is the one
  the updater and About use.
- `Effect::Library`: needs an open model (as Cut List); sets `open`, makes the source when there is
  none yet, and starts the first `search` when there is no listing and nothing is running.
- Each frame: `library_window(ctx, &mut panel)`; then `panel.poll()`, and for each `Fetched`,
  `apply_fetched` with the editor and the open kernel model. `Ok(message)` goes to `panel.status`,
  `Err(message)` to `panel.error` (it is a field of the panel, so give it a setter `set_error`),
  and a changed model is refreshed like the Stock window's changes (`refresh_document`).
  A component starts placing, as for Components > Import.
- The panel closes with its model (as the Stock window does).
- Settings, an offline toggle and other libraries are not here. The textures a material fetch
  writes live under `<root>/files/textures`; that is known and accepted for now.

## Guide
Write `docs/guide/library.md` titled **Library**, level-2 headings **Searching**, **Putting items
in your model** and **Offline**, in plain words (no other product's names), mentioning every word
in the `text_more.rs` entry: Tools > Library, the three kinds, the categories, Search, Insert, Apply
and Add to Model, that items are copied into the model so the saved file opens without the library,
and that the window shows stored results when there is no network. Also name where the official
library's items come from only generically (it is run by Drydock's publisher).

## Not here
Thumbnails, following a stock item's default material, paging beyond `MAX_LIST_PAGES`, filtering
by tag or region, other libraries, a setting for the cache size, clearing the cache.

## Where to look
- `cutlist_ui.rs`: `cut_list_ui`, `cut_list_window` (a recent window); `stock_ui.rs`:
  `stock_window`; `app.rs`: `cut_list_window`, `stock_window`, `Effect::Stock`, `import_component_file`
  and `PanelAction::Component(ComponentAction::Place)` (placing after an import), `update_transport`.
- `dialog.rs`: `dialog_window`, `DialogWindow`, `field_label`.
- `library_source.rs` (after `m14-library-source`): `LibrarySource`, `LibraryEntry`, `entry_id`,
  `OFFICIAL_LIBRARY_ID`, `OFFICIAL_LIBRARY_URL`; `model_source.rs`: `fetch_component`, `SourceEntry`.
- `editor.rs`: `import_component_sourced`, `add_library_material`, `apply_library_material`,
  `add_library_stock`, `placing`.
- `drydock-library`: `cache::{Cache, CacheConfig, CachedClient, SystemClock, Answer}`,
  `CategoryTree`, `CategoryNode`, `Kind`; `drydock_net::NativeTransport`.
- Tests: `tests/library_common/mod.rs` (`world`, `World`, the item ids and titles),
  `tests/cutlist_ui.rs` and `tests/stock_ui.rs` (kittest harness patterns, the menu test).
- `drydock-guide/tests/text_more.rs` and `tests/guide_coverage.rs` for what the page must hold.
