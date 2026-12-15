// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The transport for Linux and every other non-Windows platform: HTTPS over rustls with the
//! system's trust store. Behaviour: `docs/specs/m14-net-transport.md`.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ureq::http::Response;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body};

use crate::net::{
    BodyBudget, CHUNK_BYTES, CONNECT_TIMEOUT_MS, GET_TOTAL_TIMEOUT, HttpsUrl, RECEIVE_TIMEOUT_MS,
    USER_AGENT, check_status, header_block, parse_https_url,
};
use crate::{Transport, TransportError};

/// How long each phase may take. `Default` is the Windows transport's values
/// (`CONNECT_TIMEOUT_MS`, `RECEIVE_TIMEOUT_MS`, `GET_TOTAL_TIMEOUT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeouts {
    /// Name lookup plus TCP connect plus TLS handshake.
    pub connect: Duration,
    /// Longest wait for the next bytes of the response (the head, then each read of the body).
    pub receive: Duration,
    /// Longest a whole `get` may take, from the call to the last body byte. `download` has no
    /// total limit (installers are large), only `receive`.
    pub get_total: Duration,
}

impl Default for Timeouts {
    fn default() -> Timeouts {
        Timeouts {
            connect: Duration::from_millis(CONNECT_TIMEOUT_MS as u64),
            receive: Duration::from_millis(RECEIVE_TIMEOUT_MS as u64),
            get_total: GET_TOTAL_TIMEOUT,
        }
    }
}

/// HTTPS client for non-Windows platforms. Cheap to create and to clone; holds no connection
/// between calls (every call opens its own and closes it).
#[derive(Clone, Debug)]
pub struct TlsTransport {
    timeouts: Timeouts,
    allow_loopback_http: bool,
    roots: RootCerts,
}

impl TlsTransport {
    /// `https://` only, system trust store, default timeouts.
    pub fn new() -> TlsTransport {
        TlsTransport {
            timeouts: Timeouts::default(),
            allow_loopback_http: false,
            roots: platform_roots(),
        }
    }

    /// The same transport with other timeouts.
    pub fn with_timeouts(self, timeouts: Timeouts) -> TlsTransport {
        TlsTransport { timeouts, ..self }
    }

    /// The same transport that also accepts plain `http://` URLs whose host is the literal
    /// `127.0.0.1` or `[::1]` (for tests against a local fake server). Nothing else changes:
    /// every other `http://` URL, in a request or a redirect, is still refused.
    pub fn allowing_loopback_http(self) -> TlsTransport {
        TlsTransport {
            allow_loopback_http: true,
            ..self
        }
    }

    /// The same transport that also accepts plain `http://` URLs for any host.
    /// Skeleton (m14-library-http-test): still the loopback rule; the worker implements it and
    /// removes `allowing_loopback_http`.
    pub fn allowing_http(self) -> TlsTransport {
        self.allowing_loopback_http()
    }

    /// Parse a request or redirect target. HTTPS always goes through `parse_https_url`; an
    /// `http://` URL is only accepted by the test constructor, and only for a loopback literal.
    fn parse_url(&self, raw: &str) -> Result<NetUrl, TransportError> {
        let bad = || TransportError::Other("invalid URL".into());
        let (scheme, rest) = raw.split_once("://").ok_or_else(bad)?;
        if scheme.eq_ignore_ascii_case("https") {
            return Ok(NetUrl {
                url: parse_https_url(raw)?,
                https: true,
            });
        }
        if !scheme.eq_ignore_ascii_case("http") || !self.allow_loopback_http {
            return Err(bad());
        }

        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        let tail = &rest[authority_end..];
        let has_port = match authority.strip_prefix('[') {
            Some(after_open) => after_open
                .find(']')
                .map(|close| !after_open[close + 1..].is_empty())
                .unwrap_or(false),
            None => authority.rsplit_once(':').is_some(),
        };
        let with_default_port = if has_port {
            format!("https://{rest}")
        } else {
            format!("https://{authority}:80{tail}")
        };
        let url = parse_https_url(&with_default_port)?;
        if url.host != "127.0.0.1" && url.host != "::1" {
            return Err(bad());
        }
        Ok(NetUrl { url, https: false })
    }

    /// The HTTP agent for one hop. It never follows redirects itself: the caller checks every
    /// `Location` first. A fresh agent per hop means no connection outlives the call.
    fn agent(&self, total: Option<Duration>) -> Agent {
        #[allow(deprecated)] // the plain ring provider is what ADR-010 selects
        let crypto = Arc::new(rustls::crypto::ring::default_provider());
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(self.roots.clone())
            .unversioned_rustls_crypto_provider(crypto)
            .build();
        Agent::config_builder()
            .proxy(None)
            .tls_config(tls)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .timeout_resolve(Some(self.timeouts.connect))
            .timeout_connect(Some(self.timeouts.connect))
            .timeout_recv_response(Some(self.timeouts.receive))
            .timeout_per_read(Some(self.timeouts.receive))
            .timeout_global(total)
            .build()
            .new_agent()
    }

    /// Follow redirects and return the accepted response head and its size budget.
    fn fetch(
        &self,
        start: NetUrl,
        headers: &[(String, String)],
        max_bytes: u64,
        deadline: Option<Instant>,
    ) -> Result<(Response<Body>, BodyBudget), TransportError> {
        let original = start.clone();
        let mut current = start;
        let mut redirects = 0u32;
        loop {
            let remaining = match deadline {
                Some(deadline) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return Err(TransportError::Offline);
                    }
                    Some(remaining)
                }
                None => None,
            };
            let agent = self.agent(remaining);
            let mut request = agent.get(&current.to_uri());
            if current.same_origin(&original) {
                for (name, value) in headers {
                    request = request.header(name.as_str(), value.as_str());
                }
            }
            let response = request.call().map_err(map_ureq_error)?;
            let status = response.status().as_u16();

            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if redirects >= 5 {
                    return Err(TransportError::Other("too many redirects".into()));
                }
                let location = response
                    .headers()
                    .get("location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| TransportError::Other("missing redirect location".into()))?;
                let target = if location.starts_with('/') {
                    format!("{}://{}{}", current.scheme(), current.authority(), location)
                } else {
                    location.to_string()
                };
                current = self.parse_url(&target)?;
                redirects += 1;
                continue;
            }

            check_status(status)?;
            let budget = BodyBudget::new(max_bytes);
            budget.check_declared(response.body().content_length())?;
            return Ok((response, budget));
        }
    }
}

impl Default for TlsTransport {
    fn default() -> TlsTransport {
        TlsTransport::new()
    }
}

/// The operating system's trust store, as roots for rustls. An unreadable store leaves few or
/// no roots, which makes verification fail closed rather than trusting anything.
fn platform_roots() -> RootCerts {
    let certs: Vec<ureq::tls::Certificate<'static>> = rustls_native_certs::load_native_certs()
        .certs
        .into_iter()
        .map(|der| ureq::tls::Certificate::from_der(der.as_ref()).to_owned())
        .collect();
    RootCerts::Specific(Arc::new(certs))
}

impl Transport for TlsTransport {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        max_bytes: u64,
    ) -> Result<Vec<u8>, TransportError> {
        let deadline = Instant::now() + self.timeouts.get_total;
        let url = self.parse_url(url)?;
        header_block(headers)?;
        let (mut response, mut budget) = self.fetch(url, headers, max_bytes, Some(deadline))?;

        let mut reader = response.body_mut().as_reader();
        let mut body = Vec::new();
        let mut buffer = vec![0u8; CHUNK_BYTES];
        loop {
            let read = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(body_error(error)),
            };
            budget.add(read as u64)?;
            body.extend_from_slice(&buffer[..read]);
        }
        Ok(body)
    }

    fn download(
        &self,
        url: &str,
        headers: &[(String, String)],
        max_bytes: u64,
        dest: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), TransportError> {
        let url = self.parse_url(url)?;
        header_block(headers)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(TransportError::Cancelled);
        }
        let (mut response, mut budget) = self.fetch(url, headers, max_bytes, None)?;

        let mut file = File::create(dest).map_err(|error| TransportError::Io(error.kind()))?;
        let mut reader = response.body_mut().as_reader();
        let mut buffer = vec![0u8; CHUNK_BYTES];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(TransportError::Cancelled);
            }
            let read = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(body_error(error)),
            };
            budget.add(read as u64)?;
            file.write_all(&buffer[..read])
                .map_err(|error| TransportError::Io(error.kind()))?;
            progress(budget.total());
        }
        file.flush()
            .map_err(|error| TransportError::Io(error.kind()))?;
        Ok(())
    }
}

/// A validated URL and whether it is TLS.
#[derive(Clone, Debug)]
struct NetUrl {
    url: HttpsUrl,
    https: bool,
}

impl NetUrl {
    fn scheme(&self) -> &'static str {
        if self.https { "https" } else { "http" }
    }

    fn default_port(&self) -> u16 {
        if self.https { 443 } else { 80 }
    }

    fn authority(&self) -> String {
        let host = if self.url.host.contains(':') {
            format!("[{}]", self.url.host)
        } else {
            self.url.host.clone()
        };
        if self.url.port == self.default_port() {
            host
        } else {
            format!("{host}:{}", self.url.port)
        }
    }

    fn to_uri(&self) -> String {
        format!("{}://{}{}", self.scheme(), self.authority(), self.url.path)
    }

    fn same_origin(&self, other: &NetUrl) -> bool {
        self.https == other.https
            && self.url.port == other.url.port
            && self.url.host.eq_ignore_ascii_case(&other.url.host)
    }
}

fn map_ureq_error(error: ureq::Error) -> TransportError {
    match &error {
        ureq::Error::StatusCode(code) => TransportError::Http(*code),
        ureq::Error::Timeout(_)
        | ureq::Error::HostNotFound
        | ureq::Error::Io(_)
        | ureq::Error::ConnectionFailed => TransportError::Offline,
        _ => TransportError::Other(error.to_string()),
    }
}

fn body_error(error: std::io::Error) -> TransportError {
    if error.kind() == std::io::ErrorKind::InvalidData {
        TransportError::Other(error.to_string())
    } else {
        TransportError::Offline
    }
}
