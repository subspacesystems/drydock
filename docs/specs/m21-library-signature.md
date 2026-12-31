# m21-library-signature: key ids, signature check and a verified version call

M21, signed library items (#91). Crate `drydock-library` and `docs/library-protocol.md` only:
no cache, app or UI change, and no built-in key yet (later tasks).

## Behaviour
- **Key id** (`PublicKey::key_id`): the first 16 lowercase hex digits of the SHA-256 of the 32
  raw key bytes.
- **Signature answer** (`VersionSignature::from_json`): `{"key_id":"…","signature":"…"}`,
  `key_id` exactly 16 and `signature` exactly 128 lowercase hex digits. Anything else (not
  JSON, a field missing, other length, upper case, sign characters, non-ASCII) is
  `BadResponse`, never a panic. Unknown fields are ignored.
- **The check** (`check_signed_version`), in this order:
  1. a manifest over 64 KiB is `TooLarge`;
  2. the key is the one in `keys` whose `key_id()` equals the answer's, else
     `UnknownKey(<the answer's id>)`;
  3. Ed25519 `verify_strict` over the manifest bytes exactly as given, else `BadSignature`
     (also for key bytes that are no Ed25519 key);
  4. only now parse: `Version::from_json`, then the same kind, id and number checks and errors
     as `Client::version`. Share that code rather than copying it.
- **`Client::signed_version`**: `GET /v1/items/{id}/versions/{n}`, then `…/signature`
  (answer limit `MAX_SIGNATURE_BYTES`), then `check_signed_version`. Returns the version, the
  manifest bytes as received and the signature. A `404` for the manifest is `NotFound`; a `404`
  for the signature is `NotSigned`; other failures pass through as usual. Keys come only from
  the caller: never from the server or the manifest. No certificate chain.
- **`Client::version` does not change**: unsigned libraries keep working.
- **`FakeServer::sign_with`**: afterwards `…/versions/{n}/signature` answers compact JSON as
  above for every version it has, signing the same bytes it serves at `…/versions/{n}`
  (`serde_json::to_vec` of the `Version`). `set_raw` and `set_status` still override both paths.
  Unsigned server, unknown item or unknown version: `404`.
- The error variants and their messages are already in the skeleton.

## Protocol doc
Add `### `GET /v1/items/{id}/versions/{n}/signature`` after the version request, and the check
to "What a client must check". It must say, with these phrases (`tests/protocol_doc.rs`, line
wraps don't matter):
- the answer `{ "key_id": "<16 lowercase hex>", "signature": "<128 lowercase hex>" }`;
- Ed25519, one signature per version; the key id is "the first 16 hex digits of the SHA-256 of
  the 32 raw public key bytes";
- the signed bytes are the body of `GET /v1/items/{id}/versions/{n}`, "byte for byte, after any
  HTTP content decoding", checked "before parsing it". "The manifest nested in
  `GET /v1/items/{id}` is not signed";
- unlike the manifest, the signature can change (a new key signs versions again): the server
  sends `max-age=300` and an ETag, and it "must not be cached as immutable";
- the `404` messages are "`no such item`, `no such version` or `not signed`"; a library that
  does not sign answers `not signed` for a version it has;
- "A library may be unsigned". Drydock will require signatures from the official library only,
  and a new public key ships in an app release before a library switches to it.

## Tests
`tests/signature.rs` and `version_signatures` in `tests/protocol_doc.rs`.

## Where to look
- `signature.rs` (skeleton: `PublicKey`, `VersionSignature`, `check_signed_version`)
- `Client::signed_version`, `Client::version` (`client.rs`)
- `FakeServer::sign_with`, `FakeServer::respond` (`fake.rs`; note its `rsplit_once("/versions/")`)
- `verify` in `drydock-update/src/verify.rs` (how `verify_strict` is used elsewhere)
- `BlobHash::of` (`types.rs`: SHA-256 as hex), `MAX_SIGNATURE_BYTES`, `check_manifest_len`
- `ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey}`
