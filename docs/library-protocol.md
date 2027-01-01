# Library protocol (version 1)

How Drydock talks to a library: a read-only service that lists models (components), materials
and woodworking stock and hands out their files. Anyone can run a server that follows this page;
the app ships with one official library. The app side lives in the `drydock-library` crate
(`app/crates/drydock-library`), whose tests run against an in-memory fake of this protocol.

## Ground rules

- **Transport:** JSON over HTTPS, `GET` only. No accounts, no cookies, no request bodies. The
  client sends the same fixed, generic `User-Agent` the updater uses and nothing that
  identifies the user or the machine.
- **Paths:** every path starts with `/v1`. A library is addressed by its *root URL*, such as
  `https://example.org`; the handshake is `GET {root}/v1`.
- **Growth:** a client ignores JSON fields it does not know. An item or version whose `kind` it
  does not know is skipped (left out of lists, refused if asked for by id). A server may add
  fields, add kinds and add endpoints without a new protocol version; it never renames,
  retypes or removes a field of version 1.
- **Status codes:** `200` with the body below; `404` for an unknown item or version; for a blob, a
  well-formed hash always gets a redirect `307` to the file host without looking the blob up, a
  malformed hash gets `400`, and the `404` may come from the host the server redirects to. A client
  that follows redirects sees the same result either way. Any other status is a failure the client
  reports as "the library is not available". Redirects (for example from a blob to a file host) are
  followed by the transport, over HTTPS only.
- **Limits** (the client enforces them whatever the server says):
  - a manifest (the JSON of one version) is at most **64 KiB**;
  - a blob is at most **32 MiB**;
  - a texture is at most **4096 px** on each side;
  - a handshake, a catalog page and a category tree are each at most 1 MiB.

## Names

- **Item id:** one or more `/`-separated segments, each made of `a-z`, `0-9`, `-` and `_`, at
  most 200 bytes in all, for example `stock/us/lumber/2x4-spf`. An id never changes meaning and
  is never reused.
- **Version number:** a positive integer. A published version never changes; a model that used
  version 3 can always fetch version 3 again.
- **Hash:** the SHA-256 of a file's bytes as 64 lowercase hex digits. Hashes are how blobs are
  named.
- **Path inside a version:** relative, `/`-separated, at most 255 bytes; no empty, `.` or `..`
  segment, no backslash, colon or control character.
- **Kind:** `component`, `material` or `stock`. Anything else is unknown (see above).

## Requests

### `GET /v1`: handshake
```json
{ "api": 1, "library": "official", "title": "Official library",
  "base": null, "min_client": "0.15.0", "notice": null }
```
- `api`: the protocol version; a client that does not speak it stops here.
- `library`: the library's stable id (letters, digits, `-` and `_`). Models record it with where
  an inserted item came from.
- `title`: the name to show.
- `base`: when present, the root URL the client uses from then on (and stores), so a service can
  move without a new app release. The client asks the new root for its handshake before
  trusting it, follows at most 3 moves in a row, and only accepts an `https://` URL.
- `min_client`: the oldest Drydock that should use this library. An older app says the library
  needs a newer Drydock instead of using it.
- `notice`: optional short text to show the user.

### `GET /v1/catalog`
Query parameters, all optional and left out when empty: `q` (words matched against titles, tags,
categories and attributes, never model contents), `kind`, `category` (a category path, such as
`Hardware/Hinges`, matching it and everything below it), `tag`, `region`, `cursor` and `limit`.
Values are percent-encoded. The answer:
```json
{ "items": [ { "id": "stock/us/lumber/2x4-spf", "kind": "stock", "title": "2x4 SPF",
               "tags": ["lumber"], "latest": 2, "thumb": "<hash>" } ],
  "next": "opaque-cursor-or-null" }
```
`thumb` is optional (the hash of a small PNG blob). `next` is absent or `null` on the last page;
otherwise it is passed back as `cursor` to get the next page. A cursor is opaque to the client.
The client asks for at most 100 items per page; a server may return fewer.

### `GET /v1/categories?kind=`
The category tree, optionally for one kind:
```json
{ "categories": [ { "name": "Hardware", "count": 12,
                    "children": [ { "name": "Hinges", "count": 5 } ] } ] }
```
`name` is one path segment; a node's path is its ancestors' names and its own joined with `/`.
`count` is the number of items in the node and everything below it. `children` may be absent.

### `GET /v1/items/{id}`
The item and its latest version:
```json
{ "item": { "id": "…", "kind": "…", "title": "…", "description": "…", "tags": [],
            "category": "Hardware/Hinges", "region": "us", "license": "CC0-1.0",
            "provenance": { "author": "…", "source_url": "…", "method": "…" },
            "latest": 3 },
  "version": { …a manifest, see below… } }
```
`description`, `tags`, `category` and `region` may be absent; `license` and `provenance.author`
are always present (where a thing came from is part of every item).

### `GET /v1/items/{id}/versions/{n}`
One version's manifest, which never changes.

### `GET /v1/items/{id}/versions/{n}/signature`
The signature of one version's manifest:
```json
{ "key_id": "<16 lowercase hex>", "signature": "<128 lowercase hex>" }
```
The signature is Ed25519, one signature per version. The key id is the first 16 hex digits of the
SHA-256 of the 32 raw public key bytes. The signed bytes are the body of
`GET /v1/items/{id}/versions/{n}` exactly as received, byte for byte, after any HTTP content
decoding, and the client checks the signature before parsing it. The manifest nested in
`GET /v1/items/{id}` is not signed. Unlike the manifest, the signature can change (a new key signs
versions again): the server sends `max-age=300` and an ETag, and it must not be cached as
immutable. A `404` means `no such item`, `no such version` or `not signed`; a library that does
not sign answers `not signed` for a version it has. A library may be unsigned. Drydock will
require signatures from the official library only, and a new public key ships in an app release
before a library switches to it.

### `GET /v1/blobs/{sha256}`
The bytes of one file, which never change either, so a client may keep a blob forever. The server
answers with a `307` redirect to the file host without looking the blob up; a malformed hash gets
`400`. The client follows redirects over HTTPS only (see above).

## The manifest (one version)
```json
{ "id": "…", "version": 3, "kind": "component", "schema": 1,
  "files": { "model.drydock": { "sha256": "<hash>", "size": 18342 },
             "textures/steel.png": { "sha256": "<hash>", "size": 40211 } },
  "attributes": { "hardware.type": "hinge" },
  "min_client": "0.15.0" }
```
- `files` maps a path inside the version to the file's hash and size. The client checks every
  path, and every size against the 32 MiB limit, before it downloads anything.
- `attributes` holds typed facts per kind (below). Unknown keys are ignored.
- `min_client` is optional, as in the handshake, for this version only.
- `schema` is the manifest layout for the kind.

### What each kind carries
- **component:** `model.drydock`, a model in Drydock's native format (`docs/format.md`) whose
  root holds one instance of the item's definition. A material on that root instance is the
  item's default finish; leave faces unpainted where it should show. Only the single-instance
  shape has one. Builds that read format 13 apply it (earlier ones ignore it). Textures it
  names sit at the paths it uses. Optionally `thumb.png`.
- **material:** no model file. Attributes: `color` (required: `[r, g, b, a]`, each 0 to 1,
  sRGB, straight alpha); `texture` (a path inside the version, a texture within the size limit)
  with `texture_size_m` (`[width, height]` in meters one tile covers, both positive; each needs
  the other); optional strings `wood.species`, `wood.cut` and `finish`.
- **stock:** no model file; the app builds the item's shape from the attributes. Attributes:
  `nominal` (required, a name such as `"2x4"`); `thickness_m` (required, the actual thickness in
  meters, positive); **exactly one** of `lengths_m` (a non-empty list of standard lengths in
  meters, for boards) and `sheet_size_m` (`[length, width]` in meters, for sheet goods).
  `width_m` is for lumber only: the actual width in meters, required for a stock item with
  `lengths_m`; a sheet's width is `sheet_size_m[1]`, and a server rejects a sheet that has
  `width_m`. `grain` is required and has no default (`length`, `width` or `none`); optional
  `default_material` (an item id). `profile` is optional and for lumber only: the cross-section
  of a trim board, as a list of 3 to 128 `[x, y]` points in meters, where `x` runs from 0 to
  `width_m`, `y` runs from 0 to `thickness_m`, and `y = 0` is the back face. The points are in
  counter-clockwise order, implicitly closed (`the first point is not repeated at the end`), form
  a simple outline (no crossing or touching edges) that `reaches all four sides` of the width by
  thickness rectangle, and neighbouring points, as well as edges that don't share a point, are
  `more than 1e-5 m apart`. A client refuses an item whose profile breaks these rules or sits on
  sheet goods; a client older than this key ignores it and draws the box. A `region` attribute is
  an error; the region is the item's `region` field.

## Server behavior (informative)

This section is informative: a client still treats any status other than `200` or `404` as "the
library is not available", so another server may differ.

- **Error body:** `{"error": <code>, "message": <text>}`, where `error` is one of `bad_request`,
  `not_found` and `internal`.
- **`400` cases:** a malformed item id, version or hash; a duplicate or over-long query parameter;
  a `limit` of 0 or non-digits; a `cursor` from a different query.
- **Page size:** the official server defaults `limit` to 50 and clamps it to 200; 100 items per
  page is the client's own cap.
- **Categories:** an unknown `kind` returns an empty tree, not an error.
- **Empty fields:** the server writes `description` and `category` as `""` when empty, `base`,
  `notice` and `next` as `null`, `children` as `[]`; empty and absent mean the same thing.

## What a client must check
1. Parse JSON strictly where this page says a value is required (ids, hashes, version numbers,
   paths) and leniently everywhere else.
2. Refuse a manifest over 64 KiB before parsing it, and one whose `id`, `version` or `kind` does
   not match the request.
3. Check a version's signature before parsing the manifest: find the trusted key whose id matches
   the answer, verify the Ed25519 signature over the manifest bytes as received, and only then
   parse and check the manifest. An unsigned library answers `not signed`, not a signature.
4. Download a blob only when its size is within the limit, stop reading at the limit, and
   compare the SHA-256 of what arrived with the hash that named it. A mismatch is an error and
   the bytes are thrown away; neither a CDN nor a cache is trusted.
5. Check a texture's pixel size against the 4096 limit before handing it to the renderer.
6. Treat a server's text (titles, descriptions, notices) as plain text.

## Privacy
A client sends only the request and the fixed `User-Agent`. A search is sent to the library the
user is searching and no other. There are no accounts and no telemetry in version 1.

## Trying a library locally

The `drydock-library` crate ships an example server with sample data, so a developer can try the
library panel without the official service:

```
cargo run -p drydock-library --example test_server -- --port 4000
```

The port is optional; without `--port` the server picks a free one. It prints the root URL on
stdout, such as `Library test server listening on http://127.0.0.1:4000`, and serves until it is
stopped.

Point the app at it with `DRYDOCK_LIBRARY_URL`:

```
DRYDOCK_LIBRARY_URL=http://127.0.0.1:4000 cargo run -p drydock
```

Plain `http://` works for any host with a test library named by `DRYDOCK_LIBRARY_URL` (on Linux
and Windows). It is not encrypted, so use it only on a network you trust. The official library and
updates are `https://` only, and an `https://` address is never redirected to `http://`. The app
caches the items under the library's own id, `local-test`, so they never mix with the official
library's cache. Unset or blank, the variable leaves the official library in use.

The example is test data for developers, not a published library. It holds these items:

| Id | Kind | Category |
| --- | --- | --- |
| `component/appliances/refrigerator` | component | `Appliances` |
| `component/furniture/legs/round-leg` | component | `Furniture/Legs` |
| `component/furniture/legs/square-leg` | component | `Furniture/Legs` |
| `component/hardware/hinges/butt-hinge` | component | `Hardware/Hinges` |
| `material/metal/brass` | material | `Metal` |
| `material/paint/blue` | material | `Paint` |
| `material/wood/birch-ply` | material | `Wood` |
| `material/wood/pine` | material | `Wood` |
| `material/wood/walnut` | material | `Wood` |
| `stock/us/lumber/1x4-pine` | stock | `Lumber` |
| `stock/us/sheet/ply-3-4` | stock | `Sheet goods` |
| `stock/us/trim/1x4-pine-baseboard` | stock | `Trim` |

The stock items name a default material with `default_material`, the legs and the hinge carry
a material on their faces, and the refrigerator carries its material on the root instance as a
default finish. Every item's `thumb.png` is a 128 px picture of the item.
