# m14-library-test-server: a local test library and a way to point Drydock at it

Sign-off of M14 must try the library panel (search, browse, insert a component, a material and a stock item, and offline from the cache), but the official server is not deployed yet and `make_library_source` always uses the official address over https. This task adds (1) an environment variable that points the app at another library, (2) an example server with sample data that speaks the protocol (`docs/library-protocol.md`), and (3) a short note in the protocol document. No UI: adding libraries in the UI stays out of scope.

## 1. `DRYDOCK_LIBRARY_URL` (app)

- `choose_library(env_url: Option<&str>) -> LibraryChoice` in `drydock/src/library_source.rs` (skeleton there, with `TEST_LIBRARY_ID = "local-test"` and `LibraryChoice { id, url, loopback_http }`). It is pure; its rules are in its doc comment and `tests/library_choice.rs`.
- `make_library_source` (app.rs) calls it with `std::env::var("DRYDOCK_LIBRARY_URL").ok().as_deref()`. The choice's `id` is what it passes to `Cache::open` and `LibrarySource::new` (so test items are cached and recorded under their own library id, never mixed with the official ones), and its `url` is the root for `CachedClient::new`.
- Transport: for the official choice `drydock_net::NativeTransport::new()`, as now. When `loopback_http` is true: on non-Windows `drydock_net::TlsTransport::new().allowing_loopback_http()` (http only for `127.0.0.1` and `[::1]`, https for anything); on Windows `NativeTransport::new()` (the loopback constructor exists only for `TlsTransport`; the test server is tried on Linux). Keep the platform split in a small `fn` with `#[cfg]` arms so the other platform's arm still compiles in `winclippy`.
- The official URL stays written in one place (`OFFICIAL_LIBRARY_URL`); `tests/library_source.rs` counts occurrences of it in the sources. Do not add another literal.
- Keep the files folder as it is (`root.join("files")`).
- When the variable is set, log one line to stderr naming the address (`eprintln!`), so a tester sees which library is in use.

## 2. The example server (`drydock-library`)

`cargo run -p drydock-library --example test_server -- [--port N]` (default port 0: a free one). It prints the root URL on stdout as `Library test server listening on http://127.0.0.1:PORT` (flush it), then serves until killed. An unknown argument or a bad port prints a usage line to stderr and exits with status 2.

Layout (skeletons exist; keep it): `examples/test_server/main.rs` (arguments, printing), `server.rs` (`TestServer`), `sample.rs` (`LIBRARY_ID`, the id constants, `build(root) -> FakeServer`). `tests/test_server.rs` includes `sample.rs` and `server.rs` with `#[path]`, so they must not depend on `main.rs`.

**Server (`server.rs`).** std `TcpListener` bound to `127.0.0.1` only, never `0.0.0.0`. `TestServer::start(port)` binds, builds the sample `FakeServer` for the root `http://127.0.0.1:<bound port>` (the port is known only after binding), and serves each connection on its own thread (a few clients at once must work). Dropping the `TestServer` stops accepting and frees the port (set a flag and connect to yourself to wake `accept`, then join).

Minimal HTTP/1.1, one request per connection (`Connection: close`):
- Read the request line and headers (up to 16 KiB, with a read timeout of a few seconds so a stuck client cannot hold a thread). Ignore the headers.
- `GET` only: another method gets `405` (with `Allow: GET`). A request line that is not `METHOD target HTTP/1.x` gets `400`. The target is the path and query as sent.
- Answer by calling the `FakeServer` as a `drydock_net::Transport`: `get(&format!("{root}{target}"), &[], u64::MAX)`. Do not write the protocol a second time. `Ok(bytes)` is `200` with `Content-Length`, `Connection: close` and `Content-Type: application/json` (`/v1/blobs/…` bodies: `application/octet-stream`). `Err(TransportError::Http(code))` is that status (with a short plain-text body); any other error is `500`. Status lines need the standard reason phrase for 200, 400, 404, 405 and 500.
- Write the whole response, then shut the connection down. A write or read error on one connection never stops the server.

**Sample data (`sample.rs`).** `build(root)` returns a `FakeServer` with handshake `{ api: 1, library: LIBRARY_ID, title: "Local test library", base: None, min_client: "0.1.0", notice: None }` (the handshake's `library` must equal the id the app caches under, `local-test`), page size 50, and these items, each at version 1, license `CC0-1.0`, provenance author `Drydock test data`, a short description and tags:

| Id | Kind | Category | Content |
| --- | --- | --- | --- |
| `component/furniture/legs/round-leg` | component | `Furniture/Legs` | `model.drydock` |
| `component/furniture/legs/square-leg` | component | `Furniture/Legs` | `model.drydock` |
| `component/hardware/hinges/butt-hinge` | component | `Hardware/Hinges` | `model.drydock` |
| `material/wood/walnut` | material | `Wood` | color, a PNG texture and `texture_size_m`, `wood.species` = `walnut` |
| `material/paint/blue` | material | `Paint` | color only |
| `stock/us/lumber/1x4-pine` | stock | `Lumber` | a board: `nominal` `1x4`, actual cross-section 3/4 x 3-1/2 in as meters, `lengths_m` of 6, 8 and 10 ft, `grain` `length` |
| `stock/us/sheet/ply-3-4` | stock | `Sheet goods` | a sheet: `nominal` `3/4 plywood`, `thickness_m` 3/4 in, `sheet_size_m` 8 ft x 4 ft (length, width), `grain` `length` |

Every item also has a `thumb.png` file (a small PNG, 64 x 64 or so, a different flat color or simple pattern per item so the panel rows can be told apart), listed in its version's `files` so the catalog shows its hash as `thumb`. Blobs are added with `FakeServer::add_blob` so hashes and sizes are real. Give the two leg components, the hinge, the walnut and the blue paint different titles (`Round leg`, `Square leg`, `Butt hinge`, `Walnut`, `Blue paint`, `1x4 pine board`, `3/4 in plywood sheet`) and useful tags (for example `leg`, `hinge`, `wood`).

- **Components.** Each `model.drydock` is a native-format file (`drydock_kernel::format::to_text`) built in code with the kernel: a definition holding a small solid with faces of its own (round leg: a prism or cylinder approximation of about 40 mm across and 700 mm high; square leg: a 40 x 40 x 700 mm box; hinge: a flat 30 x 60 x 2 mm plate), and the root holding exactly one instance of it. Name the definition after the item. The app imports these through `import_library_component`, so check that the instance sits at the origin and the definition has faces (the test does). Build them with the kernel's own drawing tools or `Model` API, whichever is shortest; `show make_component` and the tools in `drydock-kernel/src/tools` are the starting points. Units are meters in the file; see `docs/format.md`.
- **Material texture.** A small PNG (for example 64 x 64, a wood-like stripe pattern made in code), encoded with the `image` crate (a dev-dependency already; examples may use dev-dependencies). Path in `files` and in `attributes.texture`: `walnut.png`. `texture_size_m` `[0.3, 0.3]`.
- Attributes follow the "What each kind carries" section of `docs/library-protocol.md` exactly: stock has exactly one of `lengths_m` and `sheet_size_m`; a sheet has no `width_m`.

## 3. Docs

Add a section "Trying a library locally" to `docs/library-protocol.md`: how to run the example, the `DRYDOCK_LIBRARY_URL` variable (plain `http://` works only for `127.0.0.1` and `[::1]`; any other address needs https; on Windows only https works), that the items are cached under their own id `local-test`, and the list of sample items. Say that the example is test data for developers. Do not name the official server's host or internals, and do not edit `docs/guide/` (the user guide does not mention this).

## Tests (already written, do not edit)

- `drydock/tests/library_choice.rs`: `choose_library` rules.
- `drydock-library/tests/test_server.rs`: the server on port 0 in the test process, driven by the real `Client` and `CachedClient` over `TlsTransport::new().allowing_loopback_http()` (handshake, search, kind and category filters, category tree, thumbnails as PNGs with matching hashes, every item and file with sha256 checks, components as native models with one instance and faces, material and stock attributes, a raw-socket check of blob bytes and of the 400, 404 and 405 answers, six concurrent clients, drop frees the port, cached items listed with the server gone).
- `cargo clippy` (`-D warnings`) must pass for the example too. Run: `run-tests -p drydock-library --test test_server`, `run-tests -p drydock --test library_choice`, then the library and `library_source` tests to check nothing else moved.

## Where to look

- `show make_library_source` (app.rs) and its caller `LibraryPanel::new(make_library_source()...)`
- `show OFFICIAL_LIBRARY_ID`, `show OFFICIAL_LIBRARY_URL`, `show TEST_LIBRARY_ID`, `show choose_library`, `show LibraryChoice` (library_source.rs)
- `show TlsTransport::allowing_loopback_http` (drydock-net `tls.rs`), `show NativeTransport`, `show Transport`, `show TransportError`
- `show FakeServer` (`drydock-library/src/fake.rs`): `new`, `add_item`, `add_blob`, `set_page_size`, and its `Transport` impl; `show Handshake`, `Item`, `Version`, `FileEntry`, `Provenance`, `Id::new`, `Kind`
- `show Cache::open`, `show CachedClient::new` (the cache id must equal the handshake's `library`)
- `show to_text` and `from_text` (`drydock-kernel/src/format.rs`), `show make_component`, `show Model::root`, `show Body::instances`, `show DefinitionInfo`
- `drydock-library/tests/common/mod.rs` and `drydock/tests/library_common/mod.rs`: how items, versions and PNGs are built for the other library tests (`item`, `version`, `png`)
