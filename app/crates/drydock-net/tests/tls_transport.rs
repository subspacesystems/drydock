// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `m14-net-transport`: the non-Windows transport against fake servers on
//! 127.0.0.1 (plain http, any host, through `allowing_http`, and one TLS server with a
//! self-signed certificate).
#![cfg(not(windows))]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use drydock_net::{NativeTransport, Timeouts, TlsTransport, Transport, TransportError, USER_AGENT};

// ---- a small fake server ----

#[derive(Clone, Debug)]
struct Req {
    /// `GET /path HTTP/1.1`
    line: String,
    /// Header names lower-cased.
    headers: Vec<(String, String)>,
}

impl Req {
    fn path(&self) -> &str {
        self.line.split(' ').nth(1).unwrap_or("")
    }
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

struct Server {
    port: u16,
    log: Arc<Mutex<Vec<Req>>>,
}

impl Server {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
    fn requests(&self) -> Vec<Req> {
        self.log.lock().unwrap().clone()
    }
}

fn read_head(stream: &mut TcpStream) -> Option<Req> {
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => buf.push(byte[0]),
            _ => return None,
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = text.split("\r\n");
    let line = lines.next()?.to_string();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    Some(Req { line, headers })
}

/// Every connection: read the request head, log it, call `f`, close the connection.
fn serve<F>(f: F) -> Server
where
    F: Fn(&Req, &mut TcpStream) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let (log2, f) = (log.clone(), Arc::new(f));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (log, f) = (log2.clone(), f.clone());
            thread::spawn(move || {
                if let Some(req) = read_head(&mut stream) {
                    log.lock().unwrap().push(req.clone());
                    f(&req, &mut stream);
                }
            });
        }
    });
    Server { port, log }
}

/// Every connection: call `f` at once, without reading anything.
fn serve_raw<F>(f: F) -> u16
where
    F: Fn(&mut TcpStream) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let f = Arc::new(f);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let f = f.clone();
            thread::spawn(move || f(&mut stream));
        }
    });
    port
}

fn respond(stream: &mut TcpStream, status: &str, extra: &[&str], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {status}\r\nConnection: close\r\n");
    for h in extra {
        head.push_str(h);
        head.push_str("\r\n");
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn respond_chunked(stream: &mut TcpStream, chunks: &[&[u8]]) {
    let _ = stream
        .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n");
    for c in chunks {
        let _ = stream.write_all(format!("{:x}\r\n", c.len()).as_bytes());
        let _ = stream.write_all(c);
        let _ = stream.write_all(b"\r\n");
    }
    let _ = stream.write_all(b"0\r\n\r\n");
}

fn local() -> TlsTransport {
    TlsTransport::new().allowing_http()
}

fn h(n: &str, v: &str) -> (String, String) {
    (n.into(), v.into())
}

fn temp_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock-net-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn is_refusal<T: std::fmt::Debug>(r: &Result<T, TransportError>) -> bool {
    matches!(r, Err(TransportError::Other(_)))
}

// ---- get ----

#[test]
fn get_returns_the_body_and_sends_path_and_query() {
    let server = serve(|_, s| respond(s, "200 OK", &[], b"hello"));
    let got = local().get(&server.url("/a/b.txt?x=1&y=2"), &[], 1000);
    assert_eq!(got, Ok(b"hello".to_vec()));
    let reqs = server.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].line, "GET /a/b.txt?x=1&y=2 HTTP/1.1");
    assert_eq!(
        reqs[0].header("host"),
        Some(format!("127.0.0.1:{}", server.port).as_str())
    );
}

#[test]
fn get_empty_body_is_ok() {
    let server = serve(|_, s| respond(s, "200 OK", &[], b""));
    assert_eq!(local().get(&server.url("/"), &[], 10), Ok(Vec::new()));
}

#[test]
fn get_binary_body_is_not_altered() {
    let body: Vec<u8> = (0..=255u8).cycle().take(200_000).collect();
    let b2 = body.clone();
    let server = serve(move |_, s| respond(s, "200 OK", &[], &b2));
    assert_eq!(local().get(&server.url("/"), &[], 1_000_000), Ok(body));
}

#[test]
fn get_sends_the_given_headers_and_only_a_generic_identity() {
    let server = serve(|_, s| respond(s, "200 OK", &[], b"x"));
    let headers = [h("X-Channel", "dev-7"), h("Accept-Language", "de")];
    local().get(&server.url("/"), &headers, 100).unwrap();
    let req = &server.requests()[0];
    assert_eq!(req.header("user-agent"), Some(USER_AGENT));
    assert_eq!(USER_AGENT, "Drydock-Updater");
    assert_eq!(req.header("x-channel"), Some("dev-7"));
    assert_eq!(req.header("accept-language"), Some("de"));
    // Nothing else: no cookies, no referrer, no compression (the body is read as sent).
    let allowed = [
        "host",
        "user-agent",
        "accept",
        "connection",
        "x-channel",
        "accept-language",
    ];
    for (name, _) in &req.headers {
        assert!(allowed.contains(&name.as_str()), "unexpected header {name}");
    }
}

#[test]
fn get_status_errors() {
    let server = serve(|req, s| match req.path() {
        "/missing" => respond(s, "404 Not Found", &[], b"nope"),
        "/boom" => respond(s, "500 Internal Server Error", &[], b""),
        "/gone" => respond(s, "410 Gone", &[], b""),
        _ => respond(s, "200 OK", &[], b"ok"),
    });
    let t = local();
    assert_eq!(
        t.get(&server.url("/missing"), &[], 100),
        Err(TransportError::Http(404))
    );
    assert_eq!(
        t.get(&server.url("/boom"), &[], 100),
        Err(TransportError::Http(500))
    );
    assert_eq!(
        t.get(&server.url("/gone"), &[], 100),
        Err(TransportError::Http(410))
    );
}

#[test]
fn get_other_2xx_is_success() {
    let server = serve(|_, s| respond(s, "203 Non-Authoritative Information", &[], b"fine"));
    assert_eq!(
        local().get(&server.url("/"), &[], 100),
        Ok(b"fine".to_vec())
    );
}

#[test]
fn get_connection_refused_is_offline() {
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let url = format!("http://127.0.0.1:{port}/");
    assert_eq!(local().get(&url, &[], 100), Err(TransportError::Offline));
}

#[test]
fn get_body_cut_short_is_an_error_not_a_short_body() {
    let port = serve_raw(|s| {
        let _ = read_head(s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n0123456789");
    });
    let url = format!("http://127.0.0.1:{port}/");
    let got = local().get(&url, &[], 1000);
    assert!(got.is_err(), "got {got:?}");
    assert_ne!(got, Err(TransportError::TooLarge));
}

// ---- size limit ----

#[test]
fn get_declared_length_over_the_limit_is_too_large() {
    let server = serve(|_, s| respond(s, "200 OK", &[], &[7u8; 1000]));
    assert_eq!(
        local().get(&server.url("/"), &[], 100),
        Err(TransportError::TooLarge)
    );
}

#[test]
fn get_exactly_the_limit_is_fine_and_one_more_is_not() {
    let server = serve(|_, s| respond(s, "200 OK", &[], &[7u8; 100]));
    assert_eq!(local().get(&server.url("/"), &[], 100), Ok(vec![7u8; 100]));
    assert_eq!(
        local().get(&server.url("/"), &[], 99),
        Err(TransportError::TooLarge)
    );
}

#[test]
fn get_chunked_body_over_the_limit_is_too_large() {
    let chunk = [1u8; 60];
    let server = serve(move |_, s| respond_chunked(s, &[&chunk, &chunk, &chunk]));
    assert_eq!(
        local().get(&server.url("/"), &[], 100),
        Err(TransportError::TooLarge)
    );
    assert_eq!(
        local().get(&server.url("/"), &[], 180).map(|b| b.len()),
        Ok(180)
    );
}

#[test]
fn get_close_delimited_body_over_the_limit_is_too_large() {
    let port = serve_raw(|s| {
        let _ = read_head(s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
        let _ = s.write_all(&[9u8; 5000]);
    });
    let url = format!("http://127.0.0.1:{port}/");
    assert_eq!(local().get(&url, &[], 1000), Err(TransportError::TooLarge));
    assert_eq!(local().get(&url, &[], 5000).map(|b| b.len()), Ok(5000));
}

#[test]
fn get_does_not_buffer_an_endless_body() {
    // The server sends until the client hangs up; the limit must stop the client first.
    let port = serve_raw(|s| {
        let _ = read_head(s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
        let block = [0u8; 8192];
        while s.write_all(&block).is_ok() {}
    });
    let url = format!("http://127.0.0.1:{port}/");
    let start = Instant::now();
    assert_eq!(
        local().get(&url, &[], 100_000),
        Err(TransportError::TooLarge)
    );
    assert!(start.elapsed() < Duration::from_secs(10));
}

// ---- redirects ----

#[test]
fn redirects_are_followed_whatever_the_code() {
    for code in [
        "301 Moved Permanently",
        "302 Found",
        "303 See Other",
        "307 Temporary Redirect",
        "308 Permanent Redirect",
    ] {
        let server = serve(move |req, s| match req.path() {
            "/start" => respond(s, code, &["Location: /final?from=start"], b""),
            "/final?from=start" => respond(s, "200 OK", &[], b"arrived"),
            _ => respond(s, "404 Not Found", &[], b""),
        });
        assert_eq!(
            local().get(&server.url("/start"), &[], 100),
            Ok(b"arrived".to_vec()),
            "{code}"
        );
        assert_eq!(server.requests().len(), 2, "{code}");
    }
}

#[test]
fn absolute_redirect_to_loopback_http_is_followed_in_test_mode() {
    let target = serve(|_, s| respond(s, "200 OK", &[], b"there"));
    let target_url = target.url("/x");
    let first =
        serve(move |_, s| respond(s, "302 Found", &[&format!("Location: {target_url}")], b""));
    assert_eq!(
        local().get(&first.url("/"), &[], 100),
        Ok(b"there".to_vec())
    );
}

#[test]
fn redirect_to_another_origin_drops_the_given_headers_but_keeps_the_user_agent() {
    let target = serve(|_, s| respond(s, "200 OK", &[], b"there"));
    let target_url = target.url("/x");
    let first = serve(move |req, s| match req.path() {
        "/same" => respond(s, "302 Found", &["Location: /same-target"], b""),
        "/away" => respond(s, "302 Found", &[&format!("Location: {target_url}")], b""),
        _ => respond(s, "200 OK", &[], b"same"),
    });
    let headers = [h("X-Channel", "secret-token")];
    // Same origin: the header travels along.
    assert_eq!(
        local().get(&first.url("/same"), &headers, 100),
        Ok(b"same".to_vec())
    );
    let reqs = first.requests();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].header("x-channel"), Some("secret-token"));
    // Another origin (other port): it does not.
    assert_eq!(
        local().get(&first.url("/away"), &headers, 100),
        Ok(b"there".to_vec())
    );
    let hop = &target.requests()[0];
    assert_eq!(hop.header("x-channel"), None);
    assert_eq!(hop.header("user-agent"), Some(USER_AGENT));
}

#[test]
fn redirect_to_another_scheme_is_refused_before_connecting() {
    let first = serve(|_, s| respond(s, "302 Found", &["Location: ftp://192.0.2.1/x"], b""));
    let got = local().get(&first.url("/"), &[], 100);
    assert!(is_refusal(&got), "got {got:?}");
    let second = serve(|_, s| respond(s, "302 Found", &["Location: file:///etc/passwd"], b""));
    let got = local().get(&second.url("/"), &[], 100);
    assert!(is_refusal(&got), "got {got:?}");
}

#[test]
fn redirect_without_location_is_an_error() {
    let server = serve(|_, s| respond(s, "302 Found", &[], b""));
    let got = local().get(&server.url("/"), &[], 100);
    assert!(is_refusal(&got), "got {got:?}");
}

#[test]
fn redirect_loop_stops_after_five_redirects() {
    let server = serve(|req, s| match req.path() {
        "/a" => respond(s, "302 Found", &["Location: /b"], b""),
        _ => respond(s, "302 Found", &["Location: /a"], b""),
    });
    let got = local().get(&server.url("/a"), &[], 100);
    assert!(is_refusal(&got), "got {got:?}");
    let n = server.requests().len();
    assert!((5..=6).contains(&n), "{n} requests");
}

#[test]
fn five_redirects_in_a_row_are_fine() {
    let server = serve(|req, s| {
        let n: u32 = req.path().trim_start_matches("/r").parse().unwrap_or(0);
        if n < 5 {
            respond(s, "302 Found", &[&format!("Location: /r{}", n + 1)], b"");
        } else {
            respond(s, "200 OK", &[], b"end");
        }
    });
    assert_eq!(
        local().get(&server.url("/r0"), &[], 100),
        Ok(b"end".to_vec())
    );
}

#[test]
fn redirect_target_is_checked_for_size_and_status() {
    let server = serve(|req, s| match req.path() {
        "/big" => respond(s, "302 Found", &["Location: /huge"], b""),
        "/huge" => respond(s, "200 OK", &[], &[0u8; 500]),
        "/nf" => respond(s, "302 Found", &["Location: /nothing"], b""),
        _ => respond(s, "404 Not Found", &[], b""),
    });
    assert_eq!(
        local().get(&server.url("/big"), &[], 100),
        Err(TransportError::TooLarge)
    );
    assert_eq!(
        local().get(&server.url("/nf"), &[], 100),
        Err(TransportError::Http(404))
    );
}

// ---- which URLs and headers are accepted ----

#[test]
fn plain_http_needs_the_explicit_constructor() {
    let server = serve(|_, s| respond(s, "200 OK", &[], b"x"));
    let got = TlsTransport::new().get(&server.url("/"), &[], 100);
    assert!(is_refusal(&got), "got {got:?}");
    let got = TlsTransport::default().get(&server.url("/"), &[], 100);
    assert!(is_refusal(&got), "got {got:?}");
    assert!(server.requests().is_empty(), "nothing may be sent");
}

#[test]
fn http_is_accepted_for_a_host_name_when_allowed() {
    // `localhost` is not one of the literals the old rule allowed; it reaches the fake server.
    let server = serve(|_, s| respond(s, "200 OK", &[], b"named"));
    let url = format!("http://localhost:{}/x", server.port);
    assert_eq!(local().get(&url, &[], 100), Ok(b"named".to_vec()));
    // The default transport still refuses it without connecting.
    let got = TlsTransport::new().get(&url, &[], 100);
    assert!(is_refusal(&got), "got {got:?}");
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn http_with_a_bad_host_is_refused_before_connecting() {
    let t = local();
    for url in ["http:///x", "http://:80/x", "http://[::1/x", "http://a b/x"] {
        let got = t.get(url, &[], 100);
        assert!(is_refusal(&got), "{url}: got {got:?}");
    }
}

#[test]
fn bad_urls_are_refused_with_other() {
    let t = local();
    for url in [
        "",
        "ftp://127.0.0.1/x",
        "file:///etc/passwd",
        "127.0.0.1:80/x",
        "http://user@127.0.0.1:80/x",
        "http://127.0.0.1:80/a b",
        "http://127.0.0.1:99999/",
        "https://",
        "https://user:pw@example.invalid/",
    ] {
        let got = t.get(url, &[], 100);
        assert!(is_refusal(&got), "{url:?}: got {got:?}");
    }
}

#[test]
fn bad_headers_are_refused_and_nothing_is_sent() {
    let server = serve(|_, s| respond(s, "200 OK", &[], b"x"));
    let t = local();
    for headers in [
        vec![h("Bad Name", "v")],
        vec![h("", "v")],
        vec![h("X-A", "")],
        vec![h("X-A", "line\r\nInjected: yes")],
    ] {
        let got = t.get(&server.url("/"), &headers, 100);
        assert!(is_refusal(&got), "{headers:?}: got {got:?}");
    }
    assert!(server.requests().is_empty());
}

// ---- timeouts ----

fn quick(connect_ms: u64, receive_ms: u64, total_ms: u64) -> Timeouts {
    Timeouts {
        connect: Duration::from_millis(connect_ms),
        receive: Duration::from_millis(receive_ms),
        get_total: Duration::from_millis(total_ms),
    }
}

#[test]
fn default_timeouts_match_the_windows_transport() {
    let d = Timeouts::default();
    assert_eq!(
        d.connect,
        Duration::from_millis(drydock_net::CONNECT_TIMEOUT_MS as u64)
    );
    assert_eq!(
        d.receive,
        Duration::from_millis(drydock_net::RECEIVE_TIMEOUT_MS as u64)
    );
    assert_eq!(d.get_total, drydock_net::GET_TOTAL_TIMEOUT);
}

#[test]
fn a_server_that_never_answers_times_out_as_offline() {
    let server = serve(|_, _s| thread::sleep(Duration::from_secs(30)));
    let t = local().with_timeouts(quick(2000, 300, 20_000));
    let start = Instant::now();
    assert_eq!(
        t.get(&server.url("/"), &[], 100),
        Err(TransportError::Offline)
    );
    assert!(
        start.elapsed() < Duration::from_secs(8),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_server_that_stalls_mid_body_times_out_as_offline() {
    let port = serve_raw(|s| {
        let _ = read_head(s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\nabc");
        thread::sleep(Duration::from_secs(30));
    });
    let t = local().with_timeouts(quick(2000, 300, 20_000));
    let start = Instant::now();
    let got = t.get(&format!("http://127.0.0.1:{port}/"), &[], 5000);
    assert_eq!(got, Err(TransportError::Offline));
    assert!(start.elapsed() < Duration::from_secs(8));
}

#[test]
fn a_slow_trickle_hits_the_total_limit_of_get() {
    // One byte every 100 ms never trips the receive timeout, but the whole call may not
    // outlast `get_total`.
    let port = serve_raw(|s| {
        let _ = read_head(s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\n");
        while s.write_all(b"x").is_ok() {
            thread::sleep(Duration::from_millis(100));
        }
    });
    let t = local().with_timeouts(quick(2000, 5000, 700));
    let start = Instant::now();
    let got = t.get(&format!("http://127.0.0.1:{port}/"), &[], 1_000_000);
    assert_eq!(got, Err(TransportError::Offline));
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
}

// ---- download ----

fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

#[test]
fn download_writes_the_file_and_reports_progress() {
    let body = payload(300_000);
    let b2 = body.clone();
    let server = serve(move |_, s| respond(s, "200 OK", &[], &b2));
    let dest = temp_file("ok.bin");
    std::fs::write(&dest, vec![1u8; 1_000_000]).unwrap(); // an old, longer file
    let mut seen = Vec::new();
    let cancel = AtomicBool::new(false);
    local()
        .download(
            &server.url("/f"),
            &[],
            1_000_000,
            &dest,
            &cancel,
            &mut |n| seen.push(n),
        )
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), body);
    assert!(seen.len() >= 3, "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
    assert_eq!(*seen.last().unwrap(), body.len() as u64);
    let req = &server.requests()[0];
    assert_eq!(req.header("user-agent"), Some(USER_AGENT));
}

#[test]
fn download_status_error() {
    let server = serve(|_, s| respond(s, "404 Not Found", &[], b"no"));
    let cancel = AtomicBool::new(false);
    let got = local().download(
        &server.url("/"),
        &[],
        100,
        &temp_file("nf.bin"),
        &cancel,
        &mut |_| {},
    );
    assert_eq!(got, Err(TransportError::Http(404)));
}

#[test]
fn download_over_the_limit_is_too_large_declared_or_not() {
    let declared = serve(|_, s| respond(s, "200 OK", &[], &payload(10_000)));
    let chunk = [3u8; 6000];
    let chunked = serve(move |_, s| respond_chunked(s, &[&chunk, &chunk]));
    let cancel = AtomicBool::new(false);
    for server in [&declared, &chunked] {
        let dest = temp_file("big.bin");
        let got = local().download(&server.url("/"), &[], 5000, &dest, &cancel, &mut |_| {});
        assert_eq!(got, Err(TransportError::TooLarge));
        // At most `max_bytes` were ever written.
        let len = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        assert!(len <= 5000, "{len} bytes on disk");
    }
}

#[test]
fn download_cancelled_before_the_call_is_cancelled() {
    let server = serve(|_, s| respond(s, "200 OK", &[], &payload(1000)));
    let cancel = AtomicBool::new(true);
    let got = local().download(
        &server.url("/"),
        &[],
        10_000,
        &temp_file("c0.bin"),
        &cancel,
        &mut |_| {},
    );
    assert_eq!(got, Err(TransportError::Cancelled));
}

#[test]
fn download_cancelled_from_the_progress_callback_stops_soon() {
    let total = 4_000_000usize;
    let server = serve(move |_, s| respond(s, "200 OK", &[], &payload(total)));
    let cancel = AtomicBool::new(false);
    let mut last = 0u64;
    let got = local().download(
        &server.url("/"),
        &[],
        10_000_000,
        &temp_file("c1.bin"),
        &cancel,
        &mut |n| {
            last = n;
            cancel.store(true, Ordering::SeqCst);
        },
    );
    assert_eq!(got, Err(TransportError::Cancelled));
    assert!(
        last > 0 && (last as usize) < total / 2,
        "last progress {last}"
    );
}

#[test]
fn download_to_a_missing_folder_is_an_io_error() {
    let server = serve(|_, s| respond(s, "200 OK", &[], b"data"));
    let dest = temp_file("no-such-dir").join("deeper").join("f.bin");
    let cancel = AtomicBool::new(false);
    let got = local().download(&server.url("/"), &[], 100, &dest, &cancel, &mut |_| {});
    assert_eq!(got, Err(TransportError::Io(std::io::ErrorKind::NotFound)));
}

#[test]
fn download_follows_redirects() {
    let server = serve(|req, s| match req.path() {
        "/old" => respond(s, "301 Moved Permanently", &["Location: /new"], b""),
        _ => respond(s, "200 OK", &[], b"new file"),
    });
    let dest = temp_file("redir.bin");
    let cancel = AtomicBool::new(false);
    local()
        .download(&server.url("/old"), &[], 100, &dest, &cancel, &mut |_| {})
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), b"new file");
}

#[test]
fn download_refuses_bad_urls_without_touching_the_file() {
    let dest = temp_file("untouched.bin");
    std::fs::write(&dest, b"keep").unwrap();
    let cancel = AtomicBool::new(false);
    let got = TlsTransport::new().download(
        "http://127.0.0.1:1/x",
        &[],
        100,
        &dest,
        &cancel,
        &mut |_| {},
    );
    assert!(is_refusal(&got), "got {got:?}");
    assert_eq!(std::fs::read(&dest).unwrap(), b"keep");
}

// ---- TLS: verification is never off ----

#[test]
fn https_to_a_server_that_does_not_speak_tls_fails() {
    let port = serve_raw(|s| {
        let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
    });
    let got = TlsTransport::new().get(&format!("https://127.0.0.1:{port}/"), &[], 100);
    assert!(
        matches!(got, Err(TransportError::Offline | TransportError::Other(_))),
        "got {got:?}"
    );
}

#[test]
fn https_with_a_self_signed_certificate_is_refused() {
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

    #[allow(deprecated)] // the plain ring provider is what the transport uses too
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cert =
        rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string(), "localhost".to_string()])
            .unwrap();
    let der = cert.cert.der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()));
    let config = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![der], key)
            .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = Arc::new(AtomicBool::new(false));
    let served2 = served.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut tcp) = stream else { continue };
            let Ok(mut conn) = rustls::ServerConnection::new(config.clone()) else {
                continue;
            };
            let mut tls = rustls::Stream::new(&mut conn, &mut tcp);
            // The handshake fails when the client rejects the certificate; if it ever
            // succeeds and the request arrives, the transport skipped verification.
            let mut buf = [0u8; 1024];
            if tls.read(&mut buf).map(|n| n > 0).unwrap_or(false) {
                served2.store(true, Ordering::SeqCst);
                let _ = tls.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi",
                );
            }
        }
    });
    let t = TlsTransport::new().with_timeouts(quick(3000, 3000, 10_000));
    let got = t.get(&format!("https://127.0.0.1:{port}/"), &[], 100);
    assert!(
        matches!(got, Err(TransportError::Offline | TransportError::Other(_))),
        "a self-signed certificate must not be accepted: {got:?}"
    );
    assert!(
        !served.load(Ordering::SeqCst),
        "the request reached the server"
    );
}

// ---- the shape ----

#[test]
fn it_is_a_shareable_transport() {
    fn needs_send_sync<T: Send + Sync + 'static>(_: &T) {}
    let t = TlsTransport::new();
    needs_send_sync(&t);
    let shared: Arc<dyn Transport> = Arc::new(t.clone());
    let _also: Arc<dyn Transport> = Arc::new(NativeTransport::new());
    drop(shared);
}
