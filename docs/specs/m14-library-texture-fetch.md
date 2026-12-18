# m14-library-texture-fetch: opening a model fetches its library textures

## Problem
After `m14-library-texture-ref`, a library material's texture is saved as a reference to the
library blob (`Texture::blob`, with its `sha256` and file name) and has no local file when the
model is opened on a computer that never fetched it. Such a material draws in its color. This
task gets the image: from the library cache, else from the library, off the UI thread, then the
scene is uploaded again with the texture.

## Behavior
- **When.** After a model is opened, after a paste into it, and after a library material is added
  or applied, every texture that has a library blob and no usable local file (empty `path`, or a
  `path` that is not an existing file) is looked for. Nothing is looked for when there are none.
- **Where from.** The library is the one named by the material's `source` record (its `library`
  id). The libraries this computer knows are the ones the Library window has (`libraries()`:
  the official library, or the `DRYDOCK_LIBRARY_URL` test library under `TEST_LIBRARY_ID`; one
  `LibrarySource` each, built the way `make_library_source` does). A material with no `source`
  belongs to library `"unknown"`, which no computer knows.
- **Order.** `LibrarySource::fetch_texture(sha256, file)`: if `<files>/textures/<sha256>.<ext>`
  exists, return it without any request. Else get the blob with `CachedClient::blob(hash, None)`
  (cache by hash first, else a download whose sha-256 the client checks), check the image like a
  material's (`check_image`: readable, within `MAX_TEXTURE_PX`), write it to that same path (the
  file `fetch_material` writes, so the same computer finds it either way) and return the path.
  `<ext>` comes from `file` (png, jpg or jpeg as in `image_extension`; anything else is an error
  and nothing is requested). A refused blob (wrong hash, not an image, too large) writes nothing
  and is not cached.
- **Off the UI thread.** `TextureJob::start` runs `fetch_textures` on a new thread; the UI polls
  `TextureJob::poll` each frame (once finished it returns the result once, then `None`). The
  thread asks for a repaint with `library_panel::request_library_repaint`.
- **Then.** The UI calls `set_texture_files` on the document's model with the result (no undo
  step, the document is not marked modified: the file on disk has not changed), then shows the
  scene again (`refresh_document` / `show_scene`, the same re-upload a library material gets).
  Until then the material draws in its color.
- **Failures.** A library this computer doesn't know, one that can't be reached, or one whose
  bytes are refused leaves that texture in its color. Each such library appears once in
  `Fetched::failed` (order of first need) and the status bar shows, until the next open or the
  next file action, one note per open: `Some library textures could not be loaded: <library> not
  reachable`, with several libraries joined as `<a> not reachable, <b> not reachable`. One failing
  texture does not stop the others, and a library that failed once in a fetch is still tried for
  its other textures (each is a separate request).
- **Retry.** Opening the model again looks again. So does the Library window next reaching its
  library (a search or list that is not offline): when the model has textures still missing from
  that library, start a job for them. The status note is cleared when a retry finds everything.
- A model with no library textures behaves exactly as before; nothing is sent.

## Code
### `drydock/src/texture_fetch.rs` (skeleton on the branch; docs there)
- `Missing { library, sha256, file }`, `Fetched { found, failed, note }`, `TextureJob`.
- `missing_textures(model)`: one `Missing` per distinct `(library, sha256)`, in ascending material
  id of the first material that needs it; `library` from `Model::source(SourceTarget::Material(id))`
  or `"unknown"`; `file` from the blob. Materials with own textures, no texture, or a usable local
  file are left out.
- `fetch_textures(libraries, missing)`: for each `Missing`, find the source whose `library()`
  equals `missing.library`; none: the library fails, no request. Otherwise `fetch_texture`; `Ok`
  goes into `found` as `(sha256, path)`, `Err` fails the library. `note` is built from `failed`.
- `set_texture_files(model, found)`: for each material whose texture has a blob listed in
  `found` and no usable local file, set `path` to the found file (a `ModelRecord::SetMaterial`
  as `document::map_texture_paths` does); returns the count. A material that has its file is not
  touched (so the call is idempotent).
- `TextureJob::start` / `poll`: as described.

### `drydock/src/library_source.rs`
- `LibrarySource::fetch_texture(sha256, file)` as above. Factor the write-to-textures-folder part
  of `fetch_material` out and share it; `fetch_material` behaves as before.

### App (`drydock/src/app.rs`, `drydock/src/library_panel.rs`)
- `LibraryPanel` gives out its `Arc<LibrarySource>` (add an accessor if missing) so the app can
  hand it to jobs; with no library source (`None`) a job fails every library as unreachable.
- `App` holds the running `TextureJob`, and the note. Start a job where a document is shown
  (`show_document` after `poll_loading`), after paste, and after `apply_fetched` adds a library
  material; poll it each frame near `poll_loading`; keep the note next to the other status-bar
  notes (`export_note` and friends) and clear it on open. At most one job runs: when one is
  running, a new request waits for it to finish and then re-reads `missing_textures`.
- Retry from the Library window as in "Retry".
- The status bar and scene code need no other change; `build_scene` already draws a texture that
  has a file and the color for one that has not.

## Tests (on the branch)
`drydock/tests/library_texture_fetch.rs`, against the fake server (`library_common::world`):
what `missing_textures` lists (once each, in order, own textures and existing files left out,
`"unknown"` for no source); an empty cache downloads the blob once, writes
`textures/<sha>.png`, `set_texture_files` puts it in the scene (color before); a cached blob and
an existing file need no request; two materials with one blob download it once; a server that is
down, a library not known here, several failing libraries (one note, in order), one failure not
stopping the others; wrong bytes refused and not cached (the next fetch asks again); a bad,
oversized or non-image-named blob writes nothing; `fetch_texture` and `fetch_material` write the
same file; a `TextureJob` reports once and asks for a repaint, also for the failure note.

The tests need `m14-library-texture-ref` merged (`Texture::blob`, `TextureBlob`). The App wiring
has no test of its own (the app is a binary); the sign-off checks it in the real window: save a
model with the Walnut material applied from a library, open it from another folder with an empty
cache (`XDG_CACHE_HOME` pointing at an empty folder, `DRYDOCK_LIBRARY_URL` at the test server),
and the texture appears; with the server stopped the color stays and the note shows.

Run `run-tests -p drydock`.

## Where to look
- `LibrarySource::fetch_material`, `image_extension`, `check_image`, `LibrarySource::client`,
  `libraries`, `choose_library`, `TEST_LIBRARY_ID` (`drydock/src/library_source.rs`)
- `CachedClient::blob`, `BlobHash::new`, `BlobHash::of` (`drydock-library/src/cache.rs`, `types.rs`)
- `Model::source`, `SourceTarget::Material`, `Model::materials`, `ModelRecord::SetMaterial`,
  `Texture::local_file`, `TextureBlob` (`drydock-kernel`; from `m14-library-texture-ref`)
- `map_texture_paths`, `Document::open` (`drydock/src/document.rs`)
- `App::start_loading`, `App::poll_loading`, `App::show_document`, `App::refresh_document`,
  `App::library_window`, `App::make_library_source`, the status-bar notes (`export_note`)
  (`drydock/src/app.rs`)
- `LibraryPanel::new`, `LibraryPanel::poll`, `apply_fetched`, `request_library_repaint`
  (`drydock/src/library_panel.rs`); `ThumbCache::spawn` (`library_thumbs.rs`) is the model for a
  worker job
- Test helpers: `library_common::world`, `World::fresh_source`, `World::entry`, `png`, `temp_dir`;
  `FakeServer::{add_blob, add_blob_as, set_offline, urls, clear_requests}`
