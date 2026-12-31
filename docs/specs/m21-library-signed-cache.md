# m21-library-signed-cache: trusted keys in the cached client

M21, signed library items (#91). Crate `drydock-library`, `cache.rs` only. No app, UI or protocol
change, and no built-in key (the next task passes it in).

## Behaviour
`CachedClient::with_trusted_keys(keys)` is a builder on top of `new`. The keys come from the
caller only. **Without keys (never called, or an empty list) nothing changes.**

With keys:
- **`version(id, n)`** returns only a version whose signature checks out against those keys.
  - It looks up the cache entry `signed-version:{id}@{n}`. Its body is JSON
    `{"key_id":"<16 hex>","signature":"<128 lowercase hex>","manifest":"<text>"}`, where
    `manifest` is the bytes exactly as the library sent them (as a JSON string; never
    re-serialized from a `Version`).
  - **Every read** runs `check_signed_version` for this id and number (nothing is remembered
    in memory). If it passes, the answer is `Origin::Cache`, with `offline` as `is_offline()`,
    at any age and without any request.
  - No entry, or one that fails (unreadable, altered, another version's, a key no longer
    trusted): fetch with `Client::signed_version`, store it and answer `Origin::Network`. In
    offline mode this is `Offline`. A failed fetch returns its own error (`NotSigned`,
    `BadSignature`, `UnknownKey`, `Offline`, `Http`, ...); the failing stored entry is never
    used as a fallback, and nothing is stored for a version that did not check out.
  - Entries `version:{id}@{n}` (written without keys, also by older Drydock versions) are
    ignored and not written.
- **`item(id)`** no longer stores the version nested in the answer (it is unsigned). It is
  otherwise unchanged and needs no signature: the returned `ItemResponse.version` is for
  display only. `catalog`, `categories`, `handshake` and `blob` are unchanged.

Store with `Cache::put_entry`; write errors are ignored, as elsewhere.

## Tests
`tests/cache_signed.rs`; `tests/cache.rs` must stay green unchanged.

## Where to look
- `CachedClient`, `CachedClient::new`, `CachedClient::version`, `CachedClient::item`,
  `version_key`, `CachedClient::connected_client` (`cache.rs`)
- `Cache::get_entry`, `Cache::put_entry`
- `Client::signed_version`, `SignedVersion`, `VersionSignature::from_json` (it ignores other
  fields, so it reads a stored body too), `check_signed_version`, `PublicKey` (`signature.rs`)
- test helpers: `world`, `FakeServer::sign_with`, `set_raw`, `set_offline`
