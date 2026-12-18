# m14-library-thumbnails: thumbnails on the Library window's rows

Builds on `m14-library-panel` (merged before this starts: `LibraryPanel`, `library_ui`, the result
rows, `LibraryEntry`) and `m14-library-cache` (`CachedClient::blob`). Each result row that has a
thumbnail shows it: the PNG blob comes through the cached client (blobs are stored by hash, so a
thumbnail seen once shows again offline), is decoded **on a worker thread**, and is uploaded as an
egui texture on the UI thread. While it loads, when it fails, or when the item has none, the row
shows a placeholder square. The UI thread never reads the network, the disk cache or decodes.

Acceptance tests (run `run-tests -p drydock --test library_thumbs`, `-p drydock-guide --test
library_thumbnails_guide`; no real window is needed, the others use egui_kittest in-process):
- `crates/drydock/tests/library_thumbs.rs` (19): `decode_thumbnail`, `ThumbCache` against the fake
  server (`library_common`, from `m14-library-source`; do not change it), and the window.
- `drydock-guide/tests/library_thumbnails_guide.rs` (1): the `Searching` section of `library.md`
  says "thumbnail" and mentions the grey placeholder.

## Already on the branch (skeleton)
`drydock/src/library_thumbs.rs`: every type, constant and signature; the doc comments are part of
this spec. Bodies are `unimplemented!("m14-library-thumbnails")`. It is **not** in `lib.rs` yet.

## Do these first
- `crates/drydock/src/lib.rs`: `pub mod library_thumbs;` right after `library_panel`.
- Nothing is added to `Cargo.toml` (`image` with `png` and `jpeg` is already a dependency).

## `decode_thumbnail` (pure)
`decode_thumbnail(bytes) -> Result<ThumbImage, String>`, an RGBA8 image at most `THUMB_MAX_SIDE`
(64) pixels on each side:
- more than `THUMB_MAX_BYTES` (512 KiB) of input: `Err` without decoding;
- read the image header first (`image::ImageReader` with `with_guessed_format`, then
  `into_dimensions`) and refuse a side over `THUMB_MAX_SOURCE_SIDE` (1024) before decoding, so a
  small file cannot demand a huge buffer;
- PNG and JPEG are accepted (whatever the `image` features allow); anything else, empty or
  truncated data is an `Err` of one line (no newline), never a panic;
- larger than 64 on a side: scaled down keeping the aspect ratio so the longer side is exactly 64
  (`DynamicImage::resize` with `FilterType::Triangle`); smaller images are **not** enlarged;
- the result's `rgba.len() == width * height * 4`, `width` and `height` at least 1.

## `ThumbCache`
Owns the textures and the worker jobs for thumbnails, keyed by the blob hash (so rows with the
same thumbnail share one texture and one fetch).

- `ThumbCache::new()` is `with_capacity(DEFAULT_THUMB_CAPACITY)` (128); `with_capacity(n)` keeps at
  most `n` entries (`n` of 0 is treated as 1). `new`/`with_capacity` start nothing.
- `request(ctx, source, hash)`: does nothing when the hash is `Loading`, `Ready` or `Failed`
  already (it only marks it recently used). Otherwise the hash becomes `Loading` and a job is
  started: **at most `MAX_THUMB_JOBS` (4) threads run at once**; the rest wait in a queue, oldest
  first, and start when `poll` finds a free slot. A job is `source.client().blob(hash, None)`
  then `decode_thumbnail`, sends its result back on a channel and calls `ctx.request_repaint()`.
  `request` returns at once.
- `poll(ctx) -> bool`: never blocks. Takes the finished jobs: a decoded image is uploaded with
  `ctx.load_texture(.., egui::TextureOptions::LINEAR)` and the hash becomes `Ready`; an `Err` (the
  fetch or the decode) makes it `Failed`. Then starts queued jobs for free slots. Returns true
  when some entry changed state. A result for a hash that was evicted or cleared meanwhile is
  dropped.
- `state(hash)` is `Idle` (never requested, evicted or cleared), `Loading`, `Ready` or `Failed`.
- `texture(hash) -> Option<egui::load::SizedTexture>`: the texture of a `Ready` hash (size is the
  decoded size in points: one pixel is one point), marking it recently used.
- Bounded: `len()` counts the `Ready` and `Failed` entries. When a finished job would take it over
  the capacity, the **least recently used** `Ready` or `Failed` entry (by `request` and `texture`
  calls) is dropped first; its texture is freed (the handle is dropped). `Loading` entries are
  never evicted. `pending()` is the number of `Loading` hashes (running plus queued).
- `retry_failed()` forgets every `Failed` entry (they become `Idle`), so the next `request` tries
  again; `clear()` forgets everything and drops the queue (running jobs' results are dropped).

## The panel and the rows (`library_panel.rs`)
- `LibraryPanel` gets a `ThumbCache` (default capacity) and `pub fn thumbs(&self) -> &ThumbCache`.
  `LibraryPanel::search` also calls `retry_failed()`, so a search after a connection came back
  tries the failed thumbnails again. Switching tabs does not clear the cache.
- `library_ui` calls `panel.thumbs.poll(ctx)` at its start (the textures need the egui context)
  and draws, at the left of each result row, a **40 x 40 point** square:
  - entry `Ready` (`entry.thumb` is `Some` and `texture` returns one): the texture, fitted into the
    square and centred, as an `egui::Image` with alt text **`Thumbnail: <title>`**;
  - otherwise a placeholder: the square filled with a weak colour and a thin border, an
    accessible `Role::Image` widget labelled **`No thumbnail: <title>`** (use `allocate_response`
    and `widget_info` with `WidgetType::Image`). This covers loading, failed and "the item has
    none" alike.
  - Only rows that are on screen (`ui.is_rect_visible`) call `request`, and only entries with
    `thumb: Some`. The source comes from the panel (`panel` holds it); with no source nothing is
    requested. The jobs call `request_repaint` when they finish, so the
    window needs no timer to poll.
  - The title selectable label and the tags keep their labels and behaviour from `m14-library-panel`
    (the selection tests still pass); the square is simply added before them in the row.
- The offline notice and the other messages are unchanged. A thumbnail that could not be fetched
  does not set `error` (a placeholder is its only sign).

## Guide
`docs/guide/library.md` (written by `m14-library-panel`): add one sentence to **Searching** saying
each item shows a small picture when it has one, that a grey square stands in while it loads or
when there is none, and that pictures seen before also show without a network. The
`Searching` section must contain the words `thumbnail` and `grey` (the new guide test checks
them); `text_more.rs` keeps passing.

## Not here
Larger previews, hover zoom, a grid view, prefetching rows off screen, a cache-size setting,
thumbnails in other windows, animated images, SVG.

## Where to look
- `library_thumbs.rs` (skeleton): every item above.
- `library_panel.rs` (after `m14-library-panel`): `LibraryPanel`, `library_ui` (the results column
  and its row drawing), `LibraryPanel::search`, `Listing`.
- `library_source.rs`: `LibraryEntry::thumb`, `LibrarySource::client`.
- `drydock-library` `cache.rs`: `CachedClient::blob`, `CachedClient::set_offline`, `Answer`;
  `types.rs`: `BlobHash`; `fake.rs`: `FakeServer::{add_blob, add_blob_as, urls}`.
- `look.rs` / `cutlist_ui.rs`: how colours and weak text are drawn (`ui.visuals().weak_text_color`,
  `faint_bg_color`).
- Tests: `tests/library_common/mod.rs` (`world`, `World::fresh_source`, `HINGE`, `png`);
  `tests/library_panel.rs` (`harness`, `pump`, `loaded`: the kittest pattern).
