# The official library's key, refusal messages, guide and README

M21, signed library items (#91). Builds on `m21-library-signed-cache`
(`CachedClient::with_trusted_keys`). No change to `drydock-library` or the protocol.

## Built-in key
`library_source.rs` holds `OFFICIAL_LIBRARY_KEYS` (already written in the skeleton): the
official library's Ed25519 public key, key id `3dfe4d1a80cbfb61`.

- `LibraryChoice::trusted_keys()`: `OFFICIAL_LIBRARY_KEYS` when `id` is `OFFICIAL_LIBRARY_ID`,
  otherwise empty. So `DRYDOCK_LIBRARY_URL` (always `TEST_LIBRARY_ID`) needs no signatures.
- `library_client(choice, transport, app_version, cache)`: `CachedClient::new` at `choice.url`
  with `with_trusted_keys(choice.trusted_keys())`.
- `make_library_source` (`app/windows.rs`, part of the binary, so tests cannot call it) must
  make its client with `library_client`, not `CachedClient::new`.

Keys come only from the app, never from the server or a manifest.

## Messages
In `LibrarySource::read_version` (every install goes through it) these three client errors get
their own text, exactly as follows; other errors stay `"{title}: {error}"`.

| Error | Message |
| --- | --- |
| `NotSigned` | `{title}: refused because the library has not signed it` |
| `UnknownKey(id)` | `{title}: refused because it is signed with a key this Drydock does not know ({id}); update Drydock and try again` |
| `BadSignature` | `{title}: refused because its signature does not match; it may have been changed` |

The window already shows that text under the results after Insert, Apply, Add to Model and Add N.

## Details pane
Descriptions work without signatures, and the reason must show as soon as the item is selected.
`ItemDetails` has a new field `refused: Option<String>`. When the selected version fails with
one of the three errors above, `LibrarySource::details` returns `Ok` with the item's
description, empty `rows` and `refused` set to the message. All other failures behave as now.
The details pane shows `refused` as a wrapped label in `ui.visuals().warn_fg_color`, under the
tags. The buttons stay as they are (pressing one shows the same message).

## Guide and README
- `docs/guide/library.md`: a `## Signed items` section in plain words. The official library
  signs every version of every item; Drydock checks the signature before it adds anything, also
  when it reads from its cache; a missing or wrong signature means the item is refused and the
  window says why; searching, thumbnails and descriptions work regardless.
- Same section, or Offline: items stored by an earlier version of Drydock have to be fetched
  once while online before they work offline again. Make sure the Offline section no longer
  promises otherwise.
- `README.md`, **Library** bullet: say that Drydock checks each item's signature before adding
  it.

## Tests
`tests/library_official_key.rs` (in `tests/it.rs`) and
`drydock-guide/tests/signed_library_guide.rs`. The other library and guide tests stay green.

## Where to look
- `OFFICIAL_LIBRARY_URL`, `LibraryChoice`, `choose_library`, `LibrarySource::read_version`,
  `LibrarySource::details`, `ItemDetails` (`library_source.rs`)
- `make_library_source` (`app/windows.rs`)
- `details_pane` (`library_panel.rs`)
- `CachedClient::with_trusted_keys`, `LibraryError`
- test helpers: `world`, `FakeServer::sign_with`, `FakeServer::set_raw`
