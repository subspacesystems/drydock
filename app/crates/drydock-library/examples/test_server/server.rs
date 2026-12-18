// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The HTTP side of the test library: a std `TcpListener` on 127.0.0.1 that hands each GET to the
//! `FakeServer` built by `sample::build`. Also compiled into `tests/test_server.rs`.
#![allow(dead_code)]

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use drydock_net::{Transport, TransportError};

const MAX_REQUEST_BYTES: usize = 16 * 1024;

/// A running server. Dropping it stops it and frees the port.
pub struct TestServer {
    addr: SocketAddr,
    stopped: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl TestServer {
    /// Binds 127.0.0.1:`port` (0 picks a free one) and serves in background threads.
    pub fn start(port: u16) -> io::Result<TestServer> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let addr = listener.local_addr()?;
        let root = format!("http://{addr}");
        let fake = Arc::new(crate::sample::build(&root));
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stopped);
        let join = thread::spawn(move || {
            for incoming in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(stream) = incoming {
                    let fake = Arc::clone(&fake);
                    let root = root.clone();
                    thread::spawn(move || {
                        let _ = serve(stream, &*fake, &root);
                    });
                }
            }
        });
        Ok(TestServer {
            addr,
            stopped,
            join: Some(join),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr().port()
    }

    /// The root URL, `http://127.0.0.1:PORT`, no trailing slash.
    pub fn url(&self) -> String {
        format!("http://{}", self.addr())
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// One request: either the method and target, or the status to answer with.
type Request = Result<(String, String), u16>;

fn serve(mut stream: TcpStream, fake: &dyn Transport, root: &str) -> io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let response = match read_request(&mut stream) {
        Ok(Ok((method, target))) => answer(fake, root, &method, &target),
        Ok(Err(status)) => response(status, b"Bad Request\n", "text/plain; charset=utf-8", false),
        Err(_) => response(400, b"Bad Request\n", "text/plain; charset=utf-8", false),
    };
    stream.write_all(&response)?;
    stream.flush()?;
    let _ = stream.shutdown(Shutdown::Both);
    Ok(())
}

fn read_request(stream: &mut TcpStream) -> io::Result<Request> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if bytes.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if bytes.len() >= MAX_REQUEST_BYTES {
            return Ok(Err(400));
        }
        let read = match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        bytes.extend_from_slice(&chunk[..read]);
    }
    let text = String::from_utf8_lossy(&bytes);
    let line = text.lines().next().unwrap_or("");
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() != 3 || !parts[2].starts_with("HTTP/1.") {
        return Ok(Err(400));
    }
    Ok(Ok((parts[0].to_owned(), parts[1].to_owned())))
}

fn answer(fake: &dyn Transport, root: &str, method: &str, target: &str) -> Vec<u8> {
    if method != "GET" {
        return response(
            405,
            b"Method Not Allowed\n",
            "text/plain; charset=utf-8",
            true,
        );
    }
    match fake.get(&format!("{root}{target}"), &[], u64::MAX) {
        Ok(bytes) => {
            let content_type = if target.starts_with("/v1/blobs/") {
                "application/octet-stream"
            } else {
                "application/json"
            };
            response(200, &bytes, content_type, false)
        }
        Err(TransportError::Http(code)) => {
            let reason = reason_phrase(code);
            let body = format!("{reason}\n");
            response(code, body.as_bytes(), "text/plain; charset=utf-8", false)
        }
        Err(_) => response(
            500,
            b"Internal Server Error\n",
            "text/plain; charset=utf-8",
            false,
        ),
    }
}

fn reason_phrase(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

fn response(code: u16, body: &[u8], content_type: &str, allow_get: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = write!(out, "HTTP/1.1 {code} {}\r\n", reason_phrase(code));
    let _ = write!(out, "Content-Length: {}\r\n", body.len());
    let _ = write!(out, "Connection: close\r\n");
    let _ = write!(out, "Content-Type: {content_type}\r\n");
    if allow_get {
        let _ = write!(out, "Allow: GET\r\n");
    }
    let _ = write!(out, "\r\n");
    out.extend_from_slice(body);
    out
}
