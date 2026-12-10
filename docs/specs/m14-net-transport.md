# m14-net-transport: the transport on Linux

`drydock-net` (moved out of `drydock-update` on main, with the WinHTTP code unchanged;
`drydock-update` re-exports the same names) holds the `Transport` trait and the platform-neutral
rules in `net.rs`. This task adds the implementation for every non-Windows platform, which the
library client (`m14-library-protocol`) and, later, a Linux updater use: `TlsTransport`.

Acceptance tests: `app/crates/drydock-net/tests/tls_transport.rs` (40 tests against fake servers
on 127.0.0.1, one of them a TLS server with a self-signed certificate). The existing
`update_winhttp.rs` and the rest of `drydock-update`'s tests must keep passing.

## Already on the branch
- `src/tls.rs` (skeleton, `#[cfg(not(windows))]`): `Timeouts`, `TlsTransport` (`new`,
  `with_timeouts`, `allowing_loopback_http`, `Default`) and its `Transport` impl as
  `unimplemented!()`. Only `Timeouts::default()` and the two trait methods are left to write; add
  private fields and helpers as you need.
- `lib.rs` exports `Timeouts`, `TlsTransport` and the alias `NativeTransport` (WinHTTP on
  Windows, `TlsTransport` elsewhere). Do not change the Windows side: `winclippy` must stay clean.
- `Cargo.toml`: dev-dependencies `rcgen` and `rustls` for the self-signed-certificate test.

## What it does
- **Stack:** `ureq` 3 with `default-features = false` and the feature `rustls-no-provider`, plus
  `rustls` itself (`default-features = false`, features `ring`, `std`) for the crypto provider,
  and `rustls-native-certs` for the system's roots; give ureq the ring provider and
  `RootCerts::Specific` with those roots. (ureq's `platform-verifier` feature was the first plan,
  but it pulls `webpki-root-certs`, whose license deny rejects; ADR-010.) `cargo tree` must show
  no `aws-lc-rs`, `webpki-roots` or `webpki-root-certs`. Do **not** enable ureq's `rustls` or
  `native-tls` features (they pull `aws-lc-rs` and `webpki-roots`), `gzip` or `cookies`.
- **Trust:** the system trust store, loaded with `rustls-native-certs`. TLS verification is never
  switched off, there is no option for it, and a certificate that does not verify is an error
  (`Other` or `Offline`, the test accepts both).
- **Identity:** `USER_AGENT` and the caller's headers only, plus whatever HTTP itself needs
  (`Host`, `Accept`, `Connection`). No cookies, referrer, compression or anything that names the
  user or machine; the test lists the headers allowed.
- **URLs and headers:** checked before any connection, with the rules of `parse_https_url` and
  `header_block` (use them, or the same rules): whitespace or control characters, user info and
  bad ports are refused with `Other`. `new()` accepts `https://` only. `allowing_loopback_http()`
  also accepts `http://` when the host is the literal `127.0.0.1` or `[::1]`; any other `http://`
  URL stays refused with `Other`, never tried. That constructor is for tests and the library
  client's tests; nothing in the app calls it.
- **Redirects:** the codes 301, 302, 303, 307 and 308 are followed, as a GET, at most 5 times
  (the sixth is `Other("too many redirects")`; mind that ureq's own redirects must be switched
  off so that every hop passes the URL rules). A `Location` may be absolute or start with `/`;
  a missing one is `Other`. The target must pass the same URL rules, so a redirect to plain
  `http://` (other than loopback in test mode) is `Other` and no connection is made. The
  caller's headers go to the original URL's origin (scheme, host and port) only: a hop to
  another origin gets `User-Agent` and nothing else, because channel headers can be secrets.
- **Status:** 200..=299 is success (`check_status`), anything else `Http(status)`, after the
  redirects.
- **Size:** `max_bytes` through `BodyBudget`: a declared `Content-Length` over the limit is
  `TooLarge` before reading the body; chunked and close-delimited bodies are counted as they
  arrive and stop at the limit (an endless body must not be buffered). A body that ends before
  its `Content-Length` is an error, never a short `Ok`.
- **Timeouts** (`Timeouts`; defaults are the Windows constants): `connect` covers lookup,
  connect and the TLS handshake; `receive` is the longest wait for the response head and for each
  read of the body; `get_total` limits the whole `get` including redirects. `download` has no
  total limit. A timeout, a refused connection, a failed lookup and a connection dropped
  mid-body are `Offline`; TLS failures and protocol errors are `Other`.
- **`download`:** checks `cancel` before connecting and before each chunk (`Cancelled`), creates
  or truncates `dest` only after the response head is accepted (a refused URL, an error status
  or a missing folder never leave a changed file; a missing folder is `Io(NotFound)`), writes in
  `CHUNK_BYTES` reads, calls `progress` with the running total after each write (strictly
  increasing), and never writes more than `max_bytes`.
- **No connection reuse** across calls, no global state; `TlsTransport` is `Send + Sync` and
  `Clone`.
- **Unsafe:** none. The crate keeps `unsafe_code = "deny"` and only `winhttp.rs` allows it.

## Also in this task
- **ADR-010** (`docs/adr/010-http-stack.md`): the HTTP stack for non-Windows platforms. Say why
  ureq + rustls + ring + the system's roots (a TLS stack with no `webpki-roots`, whose
  CDLA-Permissive-2.0 is outside the allowed licenses, and no `aws-lc-rs`, whose OpenSSL-licensed
  parts are too), list every new crate from `Cargo.lock` that the build adds with its license as
  `cargo deny` sees it (ring is `Apache-2.0 AND ISC`), and state the design limits above.
- **`app/deny.toml`:** run `cargo deny check licenses bans sources` if the tool is on your
  path. If a new crate has a license outside the allow list, stop and say which one in your
  final message (do not add exceptions on your own; the allow list needs Tyrel's approval).
- **Guide / README:** none; this is not user-visible.

## Where to look
- `drydock_net::Transport`, `TransportError` (`src/transport.rs`); the rules to reuse:
  `BodyBudget`, `check_status`, `header_block`, `parse_https_url`, `USER_AGENT`,
  `CONNECT_TIMEOUT_MS`, `RECEIVE_TIMEOUT_MS`, `GET_TOTAL_TIMEOUT`, `CHUNK_BYTES` (`src/net.rs`).
- `show WinHttpTransport` (`src/winhttp.rs`, read only): how the Windows side orders its checks
  and maps errors, to match it.
- `src/tls.rs`: the skeleton; `Cargo.toml` of `drydock-net`.
- Tests: the helpers `serve`, `serve_raw`, `respond`, `respond_chunked`, `local`, `quick` in
  `tests/tls_transport.rs`; `https_with_a_self_signed_certificate_is_refused` for the TLS case.
- ureq 3: `ureq::Agent::config_builder`, `ureq::tls::{TlsConfig, TlsProvider, RootCerts}`,
  `TlsConfigBuilder::unversioned_rustls_crypto_provider`, `max_redirects(0)`,
  `http_status_as_error(false)`, `timeout_connect`, `timeout_recv_response`,
  `timeout_recv_body`, `timeout_global` (`show <name> ureq` reads its source).
