# m14-library-cache: the library's on-disk cache and offline use

Adds `drydock_library::cache` (file `app/crates/drydock-library/src/cache.rs`): a cache folder per
library and a `CachedClient` that puts it in front of `Client` (from `m14-library-protocol`; read
`docs/library-protocol.md` and that crate first). No UI and no app wiring here: the library source
and the panel come after.

Acceptance tests: `app/crates/drydock-library/tests/cache.rs` (31 tests; they use the builders in
`tests/common/mod.rs` and the fake server, with a `ManualClock`). Run `run-tests -p drydock-library`.

## Already on the branch
`src/cache.rs` is a skeleton: every type, field and signature, with doc comments that are part of
this spec, and `unimplemented!("m14-library-cache")` bodies. Fill it in. Remove the
`#[allow(dead_code)]` lines as the fields get used.

## Two small changes outside `cache.rs`
- `src/lib.rs`: add `pub mod cache;` (tests import from `drydock_library::cache`; nothing is
  re-exported at the crate root).
- `src/client.rs`: add
  `Client::resume(transport: Arc<dyn Transport>, root: &str, handshake: Handshake, app_version: &str) -> Result<Client, LibraryError>`:
  a client from a handshake read earlier, with no request. It runs the same checks as `connect`
  does on a handshake it has just read (`api`, then `min_client`, in that order; the root is
  trimmed and validated like `connect`'s) and does not follow `base` (the stored root already is
  the final one). Add a test for it in `client.rs`'s own `#[cfg(test)]` module only if you like;
  `tests/cache.rs` exercises it.

## The cache folder (`Cache`)
- **Where:** `Cache::open(root, library, config, clock)` uses `root/<library>/`. The app will pass
  the folder the updater's settings live in plus `library-cache` (`recent::config_dir`, the same
  place `update-downloads` is); this crate takes the root as an argument and never looks at the
  environment. `library` is the library's id: 1 to 64 of `a-z A-Z 0-9 - _`, else
  `ErrorKind::InvalidInput` (it becomes a folder name, so nothing else is allowed).
- **Layout** is yours (for example `blobs/<first two hex>/<hash>` and `meta/<sha256 of key>`); the
  tests reach files only through `blob_path` (file name = the hash) and `entry_path`.
- **Blobs:** stored by SHA-256, immutable. `put_blob` hashes the bytes itself. `get_blob` hashes
  the file again on every read: if it is not the hash it is named by, delete the file and answer
  `None` (so the caller fetches it again). A file that cannot be read (missing, being evicted by
  another process) is just `None`.
- **Entries:** a small keyed record holding the body and the clock's seconds when it was stored.
  The file also holds its key; `get_entry` answers `None` and deletes the file when it cannot parse
  it or the key inside is not the one asked for (damage, or a stray copy).
- **Atomic writes:** every write (blob or entry) goes to a temporary file in the same folder, named
  with a `.tmp` prefix and unique per process and call (pid plus a counter), then is renamed over
  the final name. A reader never sees half a file. `open` deletes `.tmp*` files anywhere under the
  library's folder whose modification time is more than `TEMP_MAX_AGE_SECS` before the clock's now
  (a crashed run's leftovers); younger ones may belong to another process and stay.
- **Two instances:** no lock files and no shared in-memory state. Blob names are content hashes, so
  two writers of the same blob write the same bytes; entries are replaced whole by rename. Every
  delete tolerates the file already being gone. `tests/cache.rs` runs 8 handles on one folder.
- **Use order for eviction:** a blob's modification time is its last use. `put_blob` (new or
  existing) and a successful `get_blob` set it to the clock's now (`File::set_modified`; the
  seconds count from the Unix epoch, so a `ManualClock` gives exact orderings).
- **Cap and eviction:** after a `put_blob`, while the total size of all blobs is over
  `config.max_blob_bytes`, delete the blob with the oldest use time (ties: the smaller file name
  first), never the one just put. A single blob over the cap stays, alone. Entries do not count.

## The client (`CachedClient`)
`CachedClient::new` sends nothing. It holds the transport, the root to start at, the app version,
the `Cache`, an offline flag and (behind a `Mutex`) the connected `Client` with the time it was
made. Calls return `Answer<T>`: the value, its `Origin`, its age and an `offline` flag.

- **Freshness:** an entry stored `age` seconds ago is fresh while `age < config.fresh_secs`
  (300 by default): 299 is fresh, 300 is not. It applies to the handshake, catalog pages,
  category trees and `item` answers.
- **Keys:** one entry per distinct request: a catalog entry is keyed by every field of the
  `CatalogQuery` (use `percent_encode` for the text; a different cursor, query, kind, category, tag,
  region or limit is a different entry), a category tree by its kind (or none), an item by its id.
  Key strings must not contain a newline.
- **Short-lived calls** (`catalog`, `categories`, `item`; `handshake` has its own flow below):
  1. entry fresh: answer it, `Origin::Cache`, `age_secs` = its age, no request;
  2. otherwise ask the library (see "The connection"): on success store it and answer
     `Origin::Network`, age 0, `offline` false;
  3. when that fails with `Offline`, `Http(_)` (other than the 404 that already became `NotFound`)
     or `Transport(_)` and there is an old entry, answer it as `Origin::Stale`, `offline: true`;
  4. every other failure is returned as it is and never replaced by an old entry: `NotFound`, a
     `NeedsNewerClient`, `UnsupportedApi`, `BadResponse`, `TooLarge`, and so on. With no old
     entry, even an unavailable library returns its own error.
  An entry that does not parse back into its type counts as no entry.
- **Versions:** `version(id, n)` is immutable: a stored manifest is always answered
  (`Origin::Cache`, no request, whatever its age). `item` also stores its answer's version under
  that version's key, so the item's latest manifest is available afterwards.
- **Blobs:** `blob(hash, size)`: `get_blob` first (`Origin::Cache`, `age_secs` 0; a stored blob
  never goes stale; if `size` is given and the stored length differs, `SizeMismatch`); a miss, and
  a damaged file `get_blob` has just deleted, go to the library, and the verified result (`Client`
  already checks hash and size) is stored with `put_blob`. A failed write to the cache does not
  fail the call. A blob that fails its hash check is never stored. `file(version, path)` looks
  the path up as `Client::file` does (`NoSuchFile`) and calls `blob` with the manifest's hash
  and size.
- **The connection:** `Client` values come from `Client::connect` or `Client::resume`. When a call
  needs the library, the connected client is reused while it is younger than `fresh_secs`;
  otherwise: a stored handshake that is fresh is `resume`d (no request, at its stored root), else
  `connect` starts at `root()` and, on success, stores the handshake together with the root the
  client ended at (after any `base` move). So a new run asks only for what it needs, and a moved
  library is found again without asking the old address. `root()` is the stored root (fresh or
  not) or, with none, the one given to `new`.
- **Handshake:** `handshake()` answers a fresh stored one (`Origin::Cache`), else reads it with
  `connect` (`Network`, and stores it), else falls back to the old one as `Stale` under the same
  rule as above. A handshake whose `library` is not the cache's library id is
  `BadResponse` and nothing is stored (one library can never fill another's folder); the same check
  applies when a stored handshake is resumed.
- **Offline mode:** `set_offline(true)` means no request is ever sent (`FakeServer::urls()` stays
  empty), whatever the entry's age. Entries answer as in step 1 or as `Origin::Stale` when older
  than the limit, with `offline: true` either way (the library was not asked). Blobs and versions
  answer as `Origin::Cache` with `offline: true`. What is not stored is `Err(LibraryError::Offline)`.
  `set_offline(false)` returns to normal at once.
- **`offline` flag:** true for `Origin::Stale`, and for any answer in offline mode; false for
  `Network` and for a cache hit while online. The panel's offline notice reads it; an error
  `LibraryError::Offline` is what it shows for something that was never fetched.

## Not in this task
No eviction of entries, no background refresh, no cache-clearing UI, no `SystemClock`-dependent
test, no change to the fake server (it is finished), no change to any protocol behaviour. The
library list and the model-source hook (`m14-library-source`) will create one `CachedClient` per
library with `SystemClock` and `CacheConfig::default()`.

## Where to look
- `app/crates/drydock-library/src/cache.rs`: the skeleton to fill in (all names above are in it).
- `Client::{connect, root, handshake, catalog, categories, item, version, blob, file}`,
  `CatalogQuery`, `percent_encode`, `LibraryError`, `BlobHash::{of, new, as_str}` in
  `src/client.rs`, `src/error.rs`, `src/types.rs` (`show Client::connect`, `show percent_encode`).
- `drydock_library::fake::FakeServer` (`set_offline`, `set_status`, `urls`, `clear_requests`,
  `add_blob_as`, `set_root`) and `tests/common/mod.rs` (`world`, `handshake`, `id`, `ROOT`, `APP`,
  `HINGE`, `PLY`, `SPF_2X4`): how the tests build their library.
- `app/crates/drydock/src/recent.rs` `config_dir` and `update_ui::download_dir`: where the app
  keeps its per-user files today (the cache folder will sit beside `update-downloads`; wiring is
  the next task's).
- `drydock_net::Transport` and `TransportError` (`app/crates/drydock-net/src/transport.rs`).
