// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-http-test: the URL rules every transport shares (the WinHTTP one included), so
//! Linux tests cover them. No network.

use drydock_net::{ParsedUrl, TransportError, parse_https_url, parse_url, redirect_allowed};

fn url(secure: bool, host: &str, port: u16, path: &str) -> ParsedUrl {
    ParsedUrl {
        secure,
        host: host.into(),
        port,
        path: path.into(),
    }
}

fn is_refusal(r: Result<ParsedUrl, TransportError>) -> bool {
    matches!(r, Err(TransportError::Other(_)))
}

#[test]
fn http_is_refused_unless_allowed() {
    for u in [
        "http://127.0.0.1:4000/x",
        "http://192.168.1.20/",
        "http://example.test/",
        "HTTP://example.test/",
    ] {
        assert!(is_refusal(parse_url(u, false)), "{u}");
    }
}

#[test]
fn http_is_accepted_for_any_host_when_allowed() {
    assert_eq!(
        parse_url("http://127.0.0.1:4000", true),
        Ok(url(false, "127.0.0.1", 4000, "/"))
    );
    assert_eq!(
        parse_url("http://192.168.1.20/lib?x=1#frag", true),
        Ok(url(false, "192.168.1.20", 80, "/lib?x=1"))
    );
    assert_eq!(
        parse_url("HTTP://Build-Box.local:8080/a/b", true),
        Ok(url(false, "Build-Box.local", 8080, "/a/b"))
    );
    assert_eq!(
        parse_url("http://[fe80::1]:81/x", true),
        Ok(url(false, "fe80::1", 81, "/x"))
    );
    assert_eq!(
        parse_url("http://[::1]", true),
        Ok(url(false, "::1", 80, "/"))
    );
    assert_eq!(
        parse_url("http://host?q=1", true),
        Ok(url(false, "host", 80, "/?q=1"))
    );
}

#[test]
fn https_is_accepted_either_way_with_port_443_by_default() {
    for allow in [false, true] {
        assert_eq!(
            parse_url("https://lib.example.test/a", allow),
            Ok(url(true, "lib.example.test", 443, "/a"))
        );
        assert_eq!(
            parse_url("HTTPS://lib.example.test:8443", allow),
            Ok(url(true, "lib.example.test", 8443, "/"))
        );
    }
}

#[test]
fn https_matches_parse_https_url() {
    for u in [
        "https://example.invalid/a/b.txt",
        "https://example.invalid?x=1",
        "https://[2001:db8::2]:9000/x",
        "https://example.invalid/a?b=1#frag",
    ] {
        let old = parse_https_url(u).unwrap();
        let new = parse_url(u, false).unwrap();
        assert_eq!(
            (new.secure, new.host, new.port, new.path),
            (true, old.host, old.port, old.path),
            "{u}"
        );
    }
}

#[test]
fn bad_urls_are_refused_for_both_schemes() {
    for allow in [false, true] {
        for u in [
            "",
            "example.test/x",
            "ftp://example.test/",
            "file:///etc/passwd",
            "ws://example.test/",
            "http:/example.test/",
            "https://",
            "http://",
            "http:///x",
            "https:///x",
            "http://:80/x",
            "http://user@example.test/",
            "https://user:pw@example.test/",
            "http://example.test:0/",
            "http://example.test:65536/",
            "http://example.test:80x/",
            "http://example.test:/",
            "https://example.test:99999/",
            "http://exa mple.test/",
            "http://example.test/a b",
            "http://example.test/\n",
            "http://[::1/x",
            "http://[]/x",
            "http://::1/x",
        ] {
            assert!(is_refusal(parse_url(u, allow)), "{u:?} allow={allow}");
        }
    }
}

#[test]
fn the_old_https_only_function_still_refuses_http() {
    assert!(parse_https_url("http://127.0.0.1:4000/").is_err());
    assert!(parse_https_url("http://example.test/").is_err());
}

#[test]
fn a_redirect_never_goes_from_https_down_to_http() {
    assert!(!redirect_allowed(true, false));
    assert!(redirect_allowed(true, true));
    assert!(redirect_allowed(false, false));
    assert!(redirect_allowed(false, true));
}
