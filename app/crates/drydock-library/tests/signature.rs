// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m21-library-signature: key ids, the signature answer, the check and the verified version
//! call, against the fake server.

mod common;

use common::*;
use drydock_library::*;
use ed25519_dalek::{Signer, SigningKey};

const SEED_A: [u8; 32] = [7; 32];
const SEED_B: [u8; 32] = [9; 32];

const MANIFEST_PATH: &str = "/v1/items/component/hardware/hinges/euro-35mm/versions/2";
const SIGNATURE_PATH: &str = "/v1/items/component/hardware/hinges/euro-35mm/versions/2/signature";

fn connect(w: &World) -> Client {
    Client::connect(w.server.clone(), ROOT, APP).expect("connect")
}

fn public(seed: [u8; 32]) -> PublicKey {
    PublicKey::new(SigningKey::from_bytes(&seed).verifying_key().to_bytes())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn answer(key_id: &str, signature: &str) -> Vec<u8> {
    format!(r#"{{"key_id":"{key_id}","signature":"{signature}"}}"#).into_bytes()
}

/// The signature answer for `bytes`, as made by the key of `seed`.
fn signed_answer(seed: [u8; 32], bytes: &[u8]) -> Vec<u8> {
    let signature = SigningKey::from_bytes(&seed).sign(bytes).to_bytes();
    answer(&public(seed).key_id(), &hex(&signature))
}

/// The manifest bytes the fake serves for hinge version 2.
fn served_manifest(w: &World) -> Vec<u8> {
    use drydock_net::Transport;
    w.server
        .get(&format!("{ROOT}{MANIFEST_PATH}"), &[], 64 * 1024)
        .expect("manifest")
}

#[test]
fn key_id_is_the_start_of_the_keys_sha256() {
    // The official library's public key and its id.
    let official = PublicKey::new([
        0x0a, 0xdc, 0x6b, 0x58, 0xb9, 0x75, 0xfc, 0x1e, 0x9b, 0xdd, 0xf8, 0x12, 0x2e, 0xc9, 0x4c,
        0xe6, 0x37, 0x38, 0x65, 0xd3, 0xed, 0x4c, 0x97, 0x9d, 0xb9, 0x2c, 0x61, 0x5c, 0xf0, 0xdb,
        0xef, 0x4f,
    ]);
    assert_eq!(official.key_id(), "3dfe4d1a80cbfb61");
}

#[test]
fn signature_answer_parses() {
    let body = format!(
        r#"{{"signature":"{}","later":1,"key_id":"0123456789abcdef"}}"#,
        "a5".repeat(64)
    );
    let got = VersionSignature::from_json(body.as_bytes()).expect("parses");
    assert_eq!(got.key_id, "0123456789abcdef");
    assert_eq!(got.signature, [0xa5; 64]);
}

#[test]
fn malformed_signature_answers_are_bad_responses() {
    let id = "0123456789abcdef";
    let sig = "a5".repeat(64);
    let bad = [
        b"not json".to_vec(),
        b"{}".to_vec(),
        format!(r#"{{"key_id":"{id}"}}"#).into_bytes(),
        answer("0123456789abcde", &sig),
        answer("0123456789abcdef0", &sig),
        answer("0123456789ABCDEF", &sig),
        answer("0123456789abcdeg", &sig),
        answer(id, &"a5".repeat(63)),
        answer(id, &"a5".repeat(65)),
        answer(id, &"A5".repeat(64)),
        answer(id, &"+5".repeat(64)),
        // 128 bytes, not all ASCII.
        answer(id, &"é".repeat(64)),
    ];
    for body in bad {
        let got = VersionSignature::from_json(&body);
        assert!(
            matches!(got, Err(LibraryError::BadResponse(_))),
            "{}: {got:?}",
            String::from_utf8_lossy(&body)
        );
    }
}

#[test]
fn signed_version_returns_the_exact_bytes_and_signature() {
    let w = world();
    let key = w.server.sign_with(SEED_A);
    assert_eq!(key, public(SEED_A));
    let manifest = served_manifest(&w);
    let client = connect(&w);
    w.server.clear_requests();

    let got = client
        .signed_version(&id(HINGE), 2, &[key])
        .expect("signed");

    assert_eq!(
        w.server.urls(),
        [
            format!("{ROOT}{MANIFEST_PATH}"),
            format!("{ROOT}{SIGNATURE_PATH}")
        ]
    );
    assert_eq!(got.manifest, manifest);
    assert_eq!(got.version.version, 2);
    assert_eq!(got.signature.key_id, key.key_id());
    let checked = check_signed_version(&id(HINGE), 2, &got.manifest, &got.signature, &[key]);
    assert_eq!(checked, Ok(got.version));
}

#[test]
fn the_bytes_are_verified_as_sent_not_reserialized() {
    let w = world();
    let mut manifest = served_manifest(&w);
    // Same manifest, other bytes: spacing and a field this Drydock does not know.
    manifest.pop();
    manifest.extend_from_slice(b" , \"future\": true }\n");
    w.server.set_raw(MANIFEST_PATH, &manifest);
    w.server
        .set_raw(SIGNATURE_PATH, &signed_answer(SEED_A, &manifest));

    let got = connect(&w)
        .signed_version(&id(HINGE), 2, &[public(SEED_A)])
        .expect("signed");
    assert_eq!(got.manifest, manifest);
}

#[test]
fn a_version_without_a_signature_is_not_signed() {
    let w = world();
    let client = connect(&w);
    let got = client.signed_version(&id(HINGE), 2, &[public(SEED_A)]);
    assert_eq!(got, Err(LibraryError::NotSigned));
    // The plain call still works against an unsigned library.
    assert!(client.version(&id(HINGE), 2).is_ok());
}

#[test]
fn a_missing_version_is_not_found_and_other_failures_pass_through() {
    let w = world();
    let key = w.server.sign_with(SEED_A);
    let client = connect(&w);
    assert_eq!(
        client.signed_version(&id(HINGE), 99, &[key]),
        Err(LibraryError::NotFound)
    );
    w.server.set_status(SIGNATURE_PATH, 500);
    assert_eq!(
        client.signed_version(&id(HINGE), 2, &[key]),
        Err(LibraryError::Http(500))
    );
}

#[test]
fn an_oversized_signature_answer_is_refused() {
    let w = world();
    let key = w.server.sign_with(SEED_A);
    w.server.set_raw(SIGNATURE_PATH, &[b' '; 2000]);
    assert_eq!(
        connect(&w).signed_version(&id(HINGE), 2, &[key]),
        Err(LibraryError::TooLarge)
    );
}

#[test]
fn an_altered_manifest_is_a_bad_signature_before_it_is_parsed() {
    let w = world();
    let key = w.server.sign_with(SEED_A);
    let client = connect(&w);
    let manifest = served_manifest(&w);
    let mut one_more_space = manifest.clone();
    one_more_space.push(b' ');
    for altered in [one_more_space, b"not even json".to_vec()] {
        w.server.set_raw(MANIFEST_PATH, &altered);
        assert_eq!(
            client.signed_version(&id(HINGE), 2, &[key]),
            Err(LibraryError::BadSignature)
        );
    }
}

#[test]
fn a_signature_by_another_key_under_a_known_id_is_bad() {
    let w = world();
    let manifest = served_manifest(&w);
    let other = SigningKey::from_bytes(&SEED_B).sign(&manifest).to_bytes();
    let key = public(SEED_A);
    w.server
        .set_raw(SIGNATURE_PATH, &answer(&key.key_id(), &hex(&other)));
    assert_eq!(
        connect(&w).signed_version(&id(HINGE), 2, &[key, public(SEED_B)]),
        Err(LibraryError::BadSignature)
    );
}

#[test]
fn keys_are_found_by_id_so_they_can_rotate() {
    let w = world();
    let old = w.server.sign_with(SEED_A);
    let client = connect(&w);
    let both = [old, public(SEED_B)];
    assert!(client.signed_version(&id(HINGE), 2, &both).is_ok());

    let new = w.server.sign_with(SEED_B);
    assert!(client.signed_version(&id(HINGE), 2, &both).is_ok());
    assert_eq!(
        client.signed_version(&id(HINGE), 2, &[old]),
        Err(LibraryError::UnknownKey(new.key_id()))
    );
    assert_eq!(
        client.signed_version(&id(HINGE), 2, &[]),
        Err(LibraryError::UnknownKey(new.key_id()))
    );
}

#[test]
fn a_good_signature_over_the_wrong_version_is_refused() {
    let w = world();
    let key = w.server.sign_with(SEED_A);
    let client = connect(&w);
    // Version 1's manifest and its real signature, served as version 2.
    let one = client.signed_version(&id(HINGE), 1, &[key]).expect("v1");
    w.server.set_raw(MANIFEST_PATH, &one.manifest);
    w.server
        .set_raw(SIGNATURE_PATH, &signed_answer(SEED_A, &one.manifest));
    let got = client.signed_version(&id(HINGE), 2, &[key]);
    assert!(matches!(got, Err(LibraryError::BadResponse(_))), "{got:?}");
}

#[test]
fn a_signed_manifest_is_still_validated() {
    let key = public(SEED_A);
    let check = |manifest: &[u8]| {
        let signature =
            VersionSignature::from_json(&signed_answer(SEED_A, manifest)).expect("answer");
        check_signed_version(&id(HINGE), 2, manifest, &signature, &[key])
    };
    let manifest = |kind: &str, path: &str| {
        format!(
            r#"{{"id":"{HINGE}","version":2,"kind":"{kind}","schema":1,"files":{{"{path}":{{"sha256":"{}","size":1}}}},"attributes":{{}}}}"#,
            "0".repeat(64)
        )
        .into_bytes()
    };
    assert!(check(&manifest("component", "model.drydock")).is_ok());
    assert!(check(&manifest("component", "../escape")).is_err());
    assert_eq!(
        check(&manifest("parametric", "model.drydock")),
        Err(LibraryError::UnknownKind("parametric".into()))
    );
    assert!(matches!(
        check(b"not json"),
        Err(LibraryError::BadResponse(_))
    ));
    assert_eq!(
        check(&vec![b' '; 64 * 1024 + 1]),
        Err(LibraryError::TooLarge)
    );
}
