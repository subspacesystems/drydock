# ADR-010: the HTTP stack for non-Windows platforms

Status: Accepted, 2026-12-09

## Context
`drydock-net` has a WinHTTP transport for Windows (ADR-009). Linux, macOS and the other
non-Windows targets need the same `Transport` behaviour for the library client (M14) and, later,
a Linux updater. The transport must verify server certificates against the system trust store,
must not have an option to switch verification off, and must stay inside the dependency license
allow list (ADR-007), which rules out the CDLA-Permissive-2.0 `webpki-roots` crate and the
OpenSSL-licensed parts of `aws-lc-rs`.

## Decision
- Use `ureq` 3 with `default-features = false` and only the `rustls-no-provider` and
  `platform-verifier` features. Do not enable its `rustls` or `native-tls` features (they pull
  `aws-lc-rs` and `webpki-roots`), `gzip` or `cookies`.
- Use `rustls` with `default-features = false` and the `ring` and `std` features, and hand
  ureq the ring crypto provider (`rustls::crypto::ring::default_provider()`).
- Trust the platform's verifier (`RootCerts::PlatformVerifier`), so certificates are checked
  against the operating system's trust store. TLS verification is never disabled and there is
  no API to disable it.
- Keep the transport safe Rust: no new `unsafe`; the crate's `unsafe_code = "deny"` stays and
  only `winhttp.rs` allows it.
- New crates in `Cargo.lock` that the build adds, with the licenses `cargo deny` sees:

  | Crate | License |
  | --- | --- |
  | `core-foundation` 0.9.4, 0.10.1 | MIT OR Apache-2.0 |
  | `http` 1.6.0 | MIT OR Apache-2.0 |
  | `httparse` 1.10.1 | MIT OR Apache-2.0 |
  | `itoa` 1.0.19 | MIT OR Apache-2.0 |
  | `openssl-probe` 0.2.2 | MIT OR Apache-2.0 |
  | `ring` 0.17.14 | Apache-2.0 AND ISC |
  | `rustls` 0.23.48 | Apache-2.0 OR ISC OR MIT |
  | `rustls-native-certs` 0.8.5 | Apache-2.0 OR ISC OR MIT |
  | `rustls-pki-types` 1.15.1 | MIT OR Apache-2.0 |
  | `rustls-platform-verifier` 0.7.1 | MIT OR Apache-2.0 |
  | `rustls-platform-verifier-android` 0.2.0 | MIT OR Apache-2.0 |
  | `rustls-webpki` 0.103.15 | ISC |
  | `schannel` 0.1.31 | MIT |
  | `security-framework` 3.7.0 | MIT OR Apache-2.0 |
  | `security-framework-sys` 2.17.0 | MIT OR Apache-2.0 |
  | `ureq` 3.6.0 | MIT OR Apache-2.0 |
  | `ureq-proto` 0.7.2 | MIT OR Apache-2.0 |
  | `utf8-zero` 0.8.1 | MIT OR Apache-2.0 |
  | `webpki-root-certs` 1.0.12 | CDLA-Permissive-2.0 |

  `rustls-platform-verifier-android`, `schannel`, the security-framework/core-foundation pair
  and `webpki-root-certs` are target-specific. `webpki-root-certs` is a wasm32-only transitive
  dependency of the platform verifier and is not compiled into the Linux build, but
  `cargo deny check licenses` still sees it. Its CDLA-Permissive-2.0 licence is outside the
  allow list and needs Tyrel's approval (or a target-scoped deny graph); no exception was added
  here. There is no `webpki-roots` and no `aws-lc-rs` in the tree.

## Design limits
- HTTPS only by default. The test-only constructor also accepts `http://` for the literal
  loopback hosts `127.0.0.1` and `[::1]`; every other plain-HTTP URL is refused before a
  connection is made.
- URLs and headers are checked before connecting, and every redirect target is checked again.
  Redirects (301, 302, 303, 307, 308) are followed manually as GET, at most five times, so
  ureq's own redirect following is off. Caller headers only go to the original URL's origin;
  another origin gets the generic `User-Agent` and nothing else.
- The body budget is enforced from the declared `Content-Length` before reading and counted as
  bytes arrive for chunked and close-delimited bodies.
- Connect covers lookup, connect and the TLS handshake; receive covers the response head and
  each body read; `get` has a total limit across redirects and `download` has none. Timeouts,
  refused connections, failed lookups and dropped connections map to `Offline`; TLS and
  protocol failures map to `Other`.
- The transport sends only `USER_AGENT` and the caller's headers besides what HTTP itself
  needs. It keeps no cookies, no global state and no connection between calls.

## Consequences
- Non-Windows builds gain a pure-Rust TLS stack with the system trust store and no
  `unsafe`.
- The Windows build is unchanged and keeps WinHTTP.
- The licence gate flags the wasm32-only `webpki-root-certs`; until that is resolved the
  dependency gate needs a decision from Tyrel or a target-scoped graph.
