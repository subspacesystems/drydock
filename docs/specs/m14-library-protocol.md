# m14-library-protocol: the `drydock-library` crate

A new crate, `app/crates/drydock-library`: the library protocol's types, its limits and hash
checks, and a client over the shared HTTP transport (`drydock_net::Transport`, from
`m14-net-transport`). The protocol itself is `docs/library-protocol.md`; read it first. This task
has no cache and no UI: the cache is `m14-library-cache`, the model-source hook and the panel
come after it.

Acceptance tests: `tests/types.rs` (types, limits, helpers), `tests/client.rs` (the client against
the fake), `tests/fake_server.rs` (pins the fake), with builders in `tests/common/mod.rs`.

## Already on the branch
- The crate (`Cargo.toml`, `lib.rs`, the exports), all types in `types.rs` with their serde
  derives and field docs, `LibraryError` and its `Display`, the limit constants, the
  `CatalogQuery` struct and the `Client` struct.
- `fake.rs`: **finished** (`FakeServer`, an in-memory `Transport`; tests of the cache and the
  panel will use it too). Do not change its behaviour. It does call `BlobHash::of` and
  serializes your types, so it works once those do.
- The license exception for `drydock-library` (and `drydock-net`) is on main's `deny.toml`.
- `Cargo.lock` is not on the branch: your first `cargo build` adds `drydock-library`, `serde_json`
  and its small dependencies (itoa, ryu, memchr, zmij; all MIT or Apache-2.0). Commit the lock.
  `sha2` is the workspace's 0.10 (as `drydock-update` uses it): `Sha256::digest(bytes)`.

## To do
Every stub says `unimplemented!("m14-library-protocol")`. The doc comment on each is part of this
spec; this section adds the rules they refer to.

### Types and limits
- `Id::new`, `BlobHash::new`/`of`, `validate_path`, `Version::validate`/`from_json`, the three
  `check_*` functions: as their docs say. Errors from bad text are `BadResponse` (naming the
  text); an over-limit size or length is `TooLarge`. `BlobHash::of` is the SHA-256 in lowercase
  hex. In `Version::validate` the version number is checked first, then each file's path, then
  its size.
- `LibraryError::from(TransportError)`: `Offline` to `Offline`, `Http(404)` to `NotFound`,
  `Http(n)` to `Http(n)`, `TooLarge` to `TooLarge`, anything else to `Transport(text)` where the
  text contains the original's message.
- `percent_encode` and `version_at_least`: as their docs say. `version_at_least` is for the
  handshake's `min_client`; it must not depend on `drydock-update`.

### `Client`
All requests go through `Transport::get` only (no `download`), with a body limit, and map errors
with the `From` above.

- **URLs:** the root without a trailing `/`, then the path from `docs/library-protocol.md`. A
  `CatalogQuery` becomes `?` plus these parameters, in this order, each `name=percent_encoded`,
  joined with `&`, and only those that are non-empty or `Some`: `q`, `kind` (the kind's text),
  `category`, `tag`, `region`, `cursor`, `limit` (clamped to `1..=MAX_CATALOG_LIMIT`). No
  parameters: no `?`. Categories: `?kind=` plus the kind's text, or nothing. Item ids go into
  the path as they are (they contain only safe characters).
- **Headers:** every JSON request (handshake, catalog, categories, item, version) sends exactly
  `Accept: application/json`. A blob request sends no headers. The transport adds its own
  `User-Agent`; the client adds nothing else.
- **Body limits (`max_bytes`):** handshake, catalog and categories `MAX_JSON_BYTES`; item
  `MAX_ITEM_RESPONSE_BYTES`; version `MAX_MANIFEST_BYTES`; blob the declared size, or
  `MAX_BLOB_BYTES` when none is given.
- **`connect(transport, root, app_version)`:**
  1. The root must start with `https://` or `http://` (the transport decides what it will
     actually connect to; `http` is for local tests), have a host, and contain no whitespace or
     control characters; otherwise `BadUrl`, with no request. A trailing `/` is dropped.
  2. Fetch `{root}/v1` and parse a `Handshake` (`BadResponse` on bad JSON or a missing field).
  3. Check, in this order: `api == API_VERSION` (`UnsupportedApi(api)`); `library` is non-empty
     and only letters, digits, `-` and `_` (`BadResponse`); `min_client` against `app_version`
     with `version_at_least` (`None` is `BadResponse`, `Some(false)` is
     `NeedsNewerClient { min_client }`).
  4. If `base` is set: drop its trailing `/`; if it equals the current root, stop here. Else it
     must start with `https://` and have a host, otherwise `BadUrl` **before any request to
     it**. Count the move; a fourth move in a row is `BadUrl` (this also ends loops). Use it as
     the new root and repeat from step 2. So the checks apply to every handshake in the chain
     and `root()` is the last root.
- **`catalog`:** parse a `CatalogPage` (a bad id or hash anywhere is `BadResponse` for the whole
  page), then drop the items whose kind is not known (`Kind::is_known`); `next` is kept.
- **`item(id)`:** parse an `ItemResponse`. If the item's kind is unknown: `UnknownKind(kind
  text)` (checked first). Then `BadResponse` unless the item's id and the version's id both equal
  `id`, the version's kind equals the item's, and the version's number equals the item's
  `latest`. Then `Version::validate` on the version.
- **`version(id, n)`:** `Version::from_json` on the body (so over 64 KiB is `TooLarge`), then
  `UnknownKind` for an unknown kind, then `BadResponse` unless the id and number are the ones
  asked for.
- **`blob(hash, size)`:** a `size` over `MAX_BLOB_BYTES` is `TooLarge` with no request. Fetch with
  the limit above (so a body longer than the declared size is `TooLarge`); if a size was given and
  the body's length differs, `SizeMismatch { expected, actual }`; then compute `BlobHash::of`
  and return `HashMismatch` unless it equals `hash`. The size check comes before the hash check.
- **`file(version, path)`:** `NoSuchFile(path)` unless `version.files` has it, else `blob` with
  that entry's hash and size.

Keep `Client` free of interior state: every call takes `&self` and the only mutable step is
`connect`. Do not add a cache, a thread or any I/O besides the transport.

## Decisions
- Hash and size checks happen in the client, never in the caller: nothing the client returns
  has been seen unchecked.
- The fake lives in the crate (`pub mod fake`), not in `tests/`, so later crates can use it.
- Unknown kinds: a catalog page drops them silently; asking for one by id says so by name.
- No typed views of material and stock attributes yet; `m14-library-source` adds them where they
  are used.

## Where to look
- `drydock_net::Transport` and `TransportError` (`show Transport drydock-net`): `get(url,
  headers, max_bytes)`.
- `drydock_update::verify_file_sha256` (`app/crates/drydock-update/src/verify.rs`) and
  `Manifest::parse` (`manifest.rs`): how the updater hashes and limits what it reads.
- `fake::FakeServer` (`urls`, `requests`, `set_raw`, `set_status`, `add_blob_as`): what the tests
  do to the server; `tests/common/mod.rs` `world()`: the six items they use.
- `types.rs`: every type and the stubs; `client.rs`: `Client`, `CatalogQuery`.
