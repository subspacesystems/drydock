// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-protocol-doc: `docs/library-protocol.md` says what the library server does
//! (#61). A plain string-presence check on the page with whitespace collapsed, so line wraps
//! don't matter.

use std::path::PathBuf;

fn doc() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs/library-protocol.md");
    let text = std::fs::read_to_string(&path).expect("docs/library-protocol.md");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn must_contain(phrases: &[&str]) {
    let d = doc();
    let missing: Vec<_> = phrases.iter().filter(|p| !d.contains(**p)).collect();
    assert!(
        missing.is_empty(),
        "docs/library-protocol.md lacks: {missing:?}"
    );
}

#[test]
fn stock_attributes_rules() {
    must_contain(&[
        "`width_m` is for lumber only",
        "`sheet_size_m[1]`",
        "a server rejects a sheet that has `width_m`",
        "`grain` is required and has no default",
        "A `region` attribute is an error",
    ]);
    let d = doc();
    assert!(
        !d.contains("`thickness_m` and `width_m` (required"),
        "the old rule that every stock item has `width_m` must go"
    );
}

#[test]
fn stock_profile_rules() {
    must_contain(&[
        "`profile` is optional and for lumber only",
        "3 to 128 `[x, y]` points in meters",
        "`y = 0` is the back face",
        "counter-clockwise",
        "the first point is not repeated at the end",
        "reaches all four sides",
        "more than 1e-5 m apart",
        "`stock/us/trim/1x4-pine-baseboard`",
    ]);
}

#[test]
fn blob_status_codes() {
    must_contain(&[
        "`307`",
        "without looking the blob up",
        "a malformed hash gets `400`",
        "the `404` may come from the host the server redirects to",
    ]);
    let d = doc();
    assert!(
        !d.contains("`404` for an unknown item, version or blob"),
        "the status line must not promise a `404` for an unknown blob"
    );
}

#[test]
fn informative_server_behavior_section() {
    must_contain(&[
        "(informative)",
        "any status other than `200` or `404`",
        "`{\"error\": <code>, \"message\": <text>}`",
        "`bad_request`",
        "`not_found`",
        "`internal`",
        "a malformed item id, version or hash",
        "a duplicate or over-long query parameter",
        "a `limit` of 0 or non-digits",
        "a `cursor` from a different query",
        "defaults `limit` to 50 and clamps it to 200",
        "100 items per page is the client's own cap",
        "an unknown `kind` returns an empty tree",
        "empty and absent mean the same thing",
    ]);
}

#[test]
fn version_signatures() {
    must_contain(&[
        "`GET /v1/items/{id}/versions/{n}/signature`",
        r#"{ "key_id": "<16 lowercase hex>", "signature": "<128 lowercase hex>" }"#,
        "Ed25519",
        "the first 16 hex digits of the SHA-256 of the 32 raw public key bytes",
        "byte for byte, after any HTTP content decoding",
        "before parsing it",
        "The manifest nested in `GET /v1/items/{id}` is not signed",
        "`max-age=300`",
        "must not be cached as immutable",
        "`no such item`, `no such version` or `not signed`",
        "A library may be unsigned",
    ]);
}
