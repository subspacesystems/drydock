# m14-library-http-test: a test library over plain `http://`, on Windows too, for any host

Tyrel's try (#59, Windows): `DRYDOCK_LIBRARY_URL=http://127.0.0.1:4000` made the Library panel say
"network error: invalid https URL". The Windows transport (WinHTTP) only knows https, and the Linux
one only let `http://` through for the literals `127.0.0.1` and `[::1]`.

Rule now: a library named by `DRYDOCK_LIBRARY_URL` may be plain `http://` for **any host** (a test
server on the LAN must work), on Linux and on Windows. The official library and the updater stay
https only. An https request is never redirected down to http.

## 1. Platform-neutral URL rules (`drydock-net/src/net.rs`, skeleton there)

- `parse_url(url, allow_http) -> Result<ParsedUrl, TransportError>`: the rules of `parse_https_url`
  (no whitespace or control characters, no user info, bracketed IPv6, port 1..=65535, fragment
  dropped, path starts with `/`) for both schemes; `http` (any case) only when `allow_http`, default
  port 80 (https: 443), any host. Everything else is `Other(..)`. Share the code with
  `parse_https_url` (which stays, https only, unchanged for the updater and its tests).
- `redirect_allowed(from_secure, to_secure)`: false only for https down to http.
- Both are exported from `lib.rs` (done in the skeleton). Tests: `drydock-net/tests/url_rules.rs`.

## 2. Linux (`tls.rs`)

- Rename `allowing_loopback_http` to `allowing_http` (field `allow_http`); it accepts `http://` for any
  host. `TlsTransport::new()` stays https only. Rewrite `parse_url` on top of the new function (drop
  the loopback check).
- In `fetch`, a redirect target is parsed with the same rules and then checked with
  `redirect_allowed(current.https, target.https)`; when refused return `Other(..)` before any
  connection. (http to http, http to https and https to https are followed as before.)
- Updated tests: `tests/tls_transport.rs` (the host-name case uses `localhost`).

## 3. Windows (`winhttp.rs`, `lib.rs`)

- `WinHttpTransport` gets a field `allow_http: bool`; `new()` and `Default` leave it false (the
  updater's `WinHttpTransport::new()` is unchanged); add `allowing_http(self) -> WinHttpTransport`
  with the same meaning as on Linux. Keep `Clone, Copy, Debug, Default`.
- `get` and `download` parse with `parse_url(url, self.allow_http)`; `Request::open` takes the parsed
  URL and passes `WINHTTP_FLAG_SECURE` to `WinHttpOpenRequest` only when `secure` (otherwise `0`).
  Keep `WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP`; it is the Windows form of
  `redirect_allowed`. Keep the unsafe code in `winhttp.rs` only. It cannot run here: the oracle's
  `winclippy` gate must pass (no unused imports; `HttpsUrl` is no longer used there if you replace it).

## 4. The app

- `library_source.rs`: rename `LibraryChoice::loopback_http` to `allow_http` (doc: "the transport
  may use plain `http://`"); `choose_library` sets it as before (false for the official library,
  true for a `DRYDOCK_LIBRARY_URL` one). Tests: `drydock/tests/library_choice.rs`.
- `app.rs` `library_transport(allow_http)`: no per-platform split any more. With `allow_http`:
  `drydock_net::NativeTransport::new().allowing_http()`, else `NativeTransport::new()`. Both
  `TlsTransport` and `WinHttpTransport` have the constructor, so this compiles on both.
- `drydock-library/tests/test_server.rs` uses the new name (done).
- The text for the user: `eprintln!` in `make_library_source` stays; do not add UI.

## 5. Docs

`docs/library-protocol.md`, "Point the app at it": replace the paragraph about loopback and Windows
with: plain `http://` works for any host with a test library named by `DRYDOCK_LIBRARY_URL` (on
Linux and Windows) and is not encrypted, so use it only on a network you trust; the official library
and updates are https only, and an https address is never redirected to http.

## Done when

`run-tests -p drydock-net -p drydock-library`, `run-tests -p drydock --test library_choice`, clippy
and the `winclippy` gate are green. Tyrel then checks `http://127.0.0.1:4000` on Windows.

## Where to look

- `show parse_https_url`, `show parse_url`, `show redirect_allowed`, `show ParsedUrl` (drydock-net `net.rs`)
- `show TlsTransport::allowing_loopback_http`, `show TlsTransport::parse_url`, `show TlsTransport::fetch`, `show NetUrl` (`tls.rs`)
- `show Request::open`, `show WinHttpTransport` (`winhttp.rs`)
- `show library_transport`, `show make_library_source` (`app.rs`); `show choose_library`, `show LibraryChoice` (`library_source.rs`)
- tests: `serve`, `respond`, `local`, `is_refusal` in `drydock-net/tests/tls_transport.rs`
