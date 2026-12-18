# m14-library-protocol-doc: bring `docs/library-protocol.md` in line with the library server (#61)

Doc-only. Change `docs/library-protocol.md` and nothing else; no client code changes. Tyrel decided
(#61): the doc follows the server, not the other way round. Read the issue's list first; the rules
are below in the form the test checks. Wording may be adapted where the test phrase still appears
exactly (the test collapses line breaks, so wrapping is free). Keep the page's style.

## 1. Stock attributes (the "What each kind carries" > stock bullet)

- `thickness_m`: required for all stock, a positive number of meters (as now).
- Say: "`width_m` is for lumber only" (stock with `lengths_m`): the actual width in meters. A sheet's
  width is `sheet_size_m[1]` and a server rejects a sheet that has `width_m`.
- Say: "`grain` is required and has no default" (`length`, `width` or `none`).
- Say: "A `region` attribute is an error"; the region is the item's `region` field.
- The old text "`thickness_m` and `width_m` (required" must not remain.

## 2. Blobs

- Replace the "Status codes" line: `404` for an unknown item or version; for a blob, a well-formed
  hash always gets a redirect `307` to the file host "without looking the blob up", a malformed hash
  gets `400`, and "the `404` may come from the host the server redirects to". A client that follows
  redirects sees the same result either way. The text "`404` for an unknown item, version or blob"
  must go.
- Update the `GET /v1/blobs/{sha256}` section the same way (it now says the server "may" redirect).

## 3. New section "Server behavior (informative)" (before "What a client must check")

Open by saying it is informative: a client still treats any status other than `200` or `404` as "the
library is not available", so another server may differ. Then, as bullets:

- **Error body:** `{"error": <code>, "message": <text>}` with the codes `bad_request`, `not_found`
  and `internal`.
- **`400` cases:** a malformed item id, version or hash; a duplicate or over-long query parameter; a
  `limit` of 0 or non-digits; a `cursor` from a different query.
- **Page size:** the official server defaults `limit` to 50 and clamps it to 200; 100 items per page
  is the client's own cap and stays (write it so the exact phrases "defaults `limit` to 50 and clamps
  it to 200" and "100 items per page is the client's own cap" appear).
- **Categories:** an unknown `kind` returns an empty tree, not an error (the phrase "an unknown
  `kind` returns an empty tree").
- **Empty fields:** the server writes `description` and `category` as `""` when empty, `base`,
  `notice` and `next` as `null`, `children` as `[]`; empty and absent mean the same thing.

## Test

`app/crates/drydock-library/tests/protocol_doc.rs` reads the page and checks these phrases (plain
string presence). It fails now and passes when the page is edited. Do not edit it.

## Where to look

- `docs/library-protocol.md`: "Ground rules" (Status codes), `GET /v1/blobs/{sha256}`, "What each
  kind carries" (stock bullet), "What a client must check".
- `tests/protocol_doc.rs`: `doc`, `must_contain`, the three tests.
- Run: `run-tests -p drydock-library --test protocol_doc`.
