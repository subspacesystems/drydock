// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Protocol types, limits and the small helpers.

use drydock_library::*;
use drydock_net::TransportError;

const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn from_json<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str(text)
}

#[test]
fn ids_accept_slugs_and_refuse_the_rest() {
    for good in [
        "a",
        "stock/us/lumber/2x4-spf",
        "a_b/c-d/9",
        &"a".repeat(200),
    ] {
        assert_eq!(Id::new(good).unwrap().as_str(), good, "{good}");
    }
    for bad in [
        "",
        "/a",
        "a/",
        "a//b",
        "A",
        "a b",
        "a.b",
        "a\\b",
        "é",
        &"a".repeat(201),
    ] {
        assert!(
            matches!(Id::new(bad), Err(LibraryError::BadResponse(_))),
            "{bad:?}"
        );
    }
    assert_eq!(Id::new("a/b").unwrap().to_string(), "a/b");
    assert!(from_json::<Id>("\"stock/ok\"").is_ok());
    assert!(from_json::<Id>("\"Not OK\"").is_err());
}

#[test]
fn hashes_are_64_lowercase_hex_digits() {
    assert_eq!(BlobHash::new(HASH).unwrap().as_str(), HASH);
    for bad in [
        "",
        "abc",
        &HASH[1..],
        &format!("{HASH}0"),
        &HASH.to_uppercase(),
        &HASH.replace('b', "g"),
    ] {
        assert!(
            matches!(BlobHash::new(bad), Err(LibraryError::BadResponse(_))),
            "{bad:?}"
        );
    }
    assert!(from_json::<BlobHash>(&format!("\"{HASH}\"")).is_ok());
    assert!(from_json::<BlobHash>("\"abc\"").is_err());
}

#[test]
fn hash_of_bytes_is_sha256() {
    assert_eq!(BlobHash::of(b"abc").as_str(), HASH);
    assert_eq!(
        BlobHash::of(b"").as_str(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(BlobHash::of(b"abc").to_string(), HASH);
}

#[test]
fn kinds_keep_unknown_text() {
    assert_eq!(from_json::<Kind>("\"stock\"").unwrap(), Kind::Stock);
    assert_eq!(from_json::<Kind>("\"component\"").unwrap(), Kind::Component);
    assert_eq!(from_json::<Kind>("\"material\"").unwrap(), Kind::Material);
    let other = from_json::<Kind>("\"parametric\"").unwrap();
    assert_eq!(other, Kind::Other("parametric".into()));
    assert!(!other.is_known() && Kind::Stock.is_known());
    assert_eq!(other.as_str(), "parametric");
    assert_eq!(serde_json::to_string(&other).unwrap(), "\"parametric\"");
    assert_eq!(
        serde_json::to_string(&Kind::Material).unwrap(),
        "\"material\""
    );
}

#[test]
fn handshake_defaults_and_unknown_fields() {
    let h: Handshake = from_json(
        r#"{"api":1,"library":"official","title":"T","min_client":"0.15.0","later":[1]}"#,
    )
    .unwrap();
    assert_eq!(
        (h.api, h.library.as_str(), h.base.clone(), h.notice.clone()),
        (1, "official", None, None)
    );
    let h: Handshake = from_json(r#"{"api":1,"library":"x","title":"T","base":"https://b.test","min_client":"1","notice":"hi"}"#).unwrap();
    assert_eq!(
        (h.base.as_deref(), h.notice.as_deref()),
        (Some("https://b.test"), Some("hi"))
    );
    assert!(from_json::<Handshake>(r#"{"api":1,"library":"x","min_client":"1"}"#).is_err());
}

#[test]
fn catalog_page_and_summary_shapes() {
    let page: CatalogPage = from_json(&format!(
        r#"{{"items":[{{"id":"a/b","kind":"stock","title":"T","latest":2,"thumb":"{HASH}","more":1}},
                      {{"id":"c","kind":"zzz","title":"U","tags":["x"],"latest":1}}],"next":null}}"#
    ))
    .unwrap();
    assert_eq!(page.next, None);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].thumb.as_ref().unwrap().as_str(), HASH);
    assert_eq!(page.items[0].tags, Vec::<String>::new());
    assert_eq!(page.items[1].thumb, None);
    assert_eq!(page.items[1].kind, Kind::Other("zzz".into()));
    let last: CatalogPage = from_json(r#"{"items":[]}"#).unwrap();
    assert_eq!(last.next, None);
    let more: CatalogPage = from_json(r#"{"items":[],"next":"c4"}"#).unwrap();
    assert_eq!(more.next.as_deref(), Some("c4"));
    assert!(
        from_json::<CatalogPage>(
            r#"{"items":[{"id":"BAD","kind":"stock","title":"T","latest":1}]}"#
        )
        .is_err()
    );
}

#[test]
fn category_trees_read_with_and_without_children() {
    let t: CategoryTree = from_json(r#"{"categories":[{"name":"A","count":3,"children":[{"name":"B","count":2}]},{"name":"C","count":1}]}"#).unwrap();
    assert_eq!(t.categories[0].children[0].name, "B");
    assert!(t.categories[1].children.is_empty());
    assert!(from_json::<CategoryTree>(r#"{"categories":[{"name":"A"}]}"#).is_err());
}

#[test]
fn items_need_license_and_author() {
    let ok = r#"{"id":"a","kind":"stock","title":"T","license":"CC0-1.0","provenance":{"author":"Me"},"latest":1}"#;
    let item: Item = from_json(ok).unwrap();
    assert_eq!(
        (
            item.description.as_str(),
            item.category.as_str(),
            item.region.clone()
        ),
        ("", "", None)
    );
    assert!(from_json::<Item>(&ok.replace(r#""license":"CC0-1.0","#, "")).is_err());
    assert!(from_json::<Item>(&ok.replace(r#"{"author":"Me"}"#, "{}")).is_err());
    let again: Item = serde_json::from_str(&serde_json::to_string(&item).unwrap()).unwrap();
    assert_eq!(again, item);
}

fn manifest(files: &str) -> String {
    format!(
        r#"{{"id":"a/b","version":3,"kind":"component","schema":1,"files":{{{files}}},"attributes":{{"k":1.5}},"min_client":"0.15.0","extra":true}}"#
    )
}

#[test]
fn manifests_parse_and_ignore_unknown_fields() {
    let text = manifest(&format!(
        r#""model.drydock":{{"sha256":"{HASH}","size":10,"x":1}},"textures/a.png":{{"sha256":"{HASH}","size":20}}"#
    ));
    let v = Version::from_json(text.as_bytes()).unwrap();
    assert_eq!((v.id.as_str(), v.version, v.schema), ("a/b", 3, 1));
    assert_eq!(v.kind, Kind::Component);
    assert_eq!(v.files["model.drydock"].size, 10);
    assert_eq!(v.files.len(), 2);
    assert_eq!(v.attributes["k"], serde_json::json!(1.5));
    assert_eq!(v.min_client.as_deref(), Some("0.15.0"));
    let bare =
        Version::from_json(br#"{"id":"a","version":1,"kind":"material","schema":1}"#).unwrap();
    assert!(bare.files.is_empty() && bare.attributes.is_empty() && bare.min_client.is_none());
}

#[test]
fn manifests_refuse_bad_content() {
    let ok_file = format!(r#""a.bin":{{"sha256":"{HASH}","size":1}}"#);
    assert!(Version::from_json(manifest(&ok_file).as_bytes()).is_ok());
    let bad = |text: String| Version::from_json(text.as_bytes());
    assert!(matches!(
        bad("not json".into()),
        Err(LibraryError::BadResponse(_))
    ));
    assert!(matches!(
        bad(manifest(&ok_file).replace("\"schema\":1,", "")),
        Err(LibraryError::BadResponse(_))
    ));
    assert!(matches!(
        bad(manifest(&ok_file).replace("\"version\":3", "\"version\":0")),
        Err(LibraryError::BadResponse(_))
    ));
    assert!(matches!(
        bad(manifest(&ok_file).replace(HASH, "abc")),
        Err(LibraryError::BadResponse(_))
    ));
    for path in [
        "../x",
        "a/../b",
        "/abs",
        "a//b",
        "a\\b",
        "c:x",
        "",
        "a/./b",
        "tab\there",
    ] {
        let files = format!(
            r#"{}:{{"sha256":"{HASH}","size":1}}"#,
            serde_json::to_string(path).unwrap()
        );
        assert!(
            matches!(bad(manifest(&files)), Err(LibraryError::BadResponse(_))),
            "{path:?}"
        );
    }
    let at_limit = format!(r#""a.bin":{{"sha256":"{HASH}","size":{MAX_BLOB_BYTES}}}"#);
    assert!(bad(manifest(&at_limit)).is_ok());
    let over = format!(
        r#""a.bin":{{"sha256":"{HASH}","size":{}}}"#,
        MAX_BLOB_BYTES + 1
    );
    assert_eq!(bad(manifest(&over)).unwrap_err(), LibraryError::TooLarge);
}

#[test]
fn oversize_manifests_are_refused_before_parsing() {
    let garbage = vec![b'x'; MAX_MANIFEST_BYTES + 1];
    assert_eq!(
        Version::from_json(&garbage).unwrap_err(),
        LibraryError::TooLarge
    );
    let garbage = vec![b'x'; MAX_MANIFEST_BYTES];
    assert!(matches!(
        Version::from_json(&garbage),
        Err(LibraryError::BadResponse(_))
    ));
}

#[test]
fn paths_follow_the_protocol() {
    for good in [
        "a",
        "model.drydock",
        "textures/steel.png",
        "a b/c",
        &"a".repeat(255),
    ] {
        assert!(validate_path(good).is_ok(), "{good}");
    }
    for bad in [
        "",
        "/a",
        "a/",
        "a//b",
        ".",
        "..",
        "a/./b",
        "a/../b",
        "a\\b",
        "a:b",
        "a\u{1}b",
        "a\u{7f}b",
        &"a".repeat(256),
    ] {
        assert!(
            matches!(validate_path(bad), Err(LibraryError::BadResponse(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn limits_are_the_documented_ones() {
    assert_eq!(MAX_MANIFEST_BYTES, 64 * 1024);
    assert_eq!(MAX_BLOB_BYTES, 32 * 1024 * 1024);
    assert_eq!(MAX_TEXTURE_PX, 4096);
    assert_eq!(MAX_JSON_BYTES, 1024 * 1024);
    assert_eq!(MAX_CATALOG_LIMIT, 100);
    assert_eq!(MAX_MOVES, 3);
    assert_eq!(API_VERSION, 1);
    assert!(check_manifest_len(MAX_MANIFEST_BYTES).is_ok());
    assert_eq!(
        check_manifest_len(MAX_MANIFEST_BYTES + 1),
        Err(LibraryError::TooLarge)
    );
    assert!(check_blob_size(MAX_BLOB_BYTES).is_ok());
    assert_eq!(
        check_blob_size(MAX_BLOB_BYTES + 1),
        Err(LibraryError::TooLarge)
    );
    assert!(check_texture_size(1, 1).is_ok() && check_texture_size(4096, 4096).is_ok());
    for (w, h) in [(0, 10), (10, 0), (4097, 10), (10, 4097)] {
        assert_eq!(
            check_texture_size(w, h),
            Err(LibraryError::TooLarge),
            "{w}x{h}"
        );
    }
}

#[test]
fn percent_encoding_keeps_only_unreserved_bytes() {
    for (input, want) in [
        ("", ""),
        ("abcXYZ019-._~", "abcXYZ019-._~"),
        ("a b", "a%20b"),
        ("Hardware/Hinges", "Hardware%2FHinges"),
        ("a+b&c=d", "a%2Bb%26c%3Dd"),
        ("é", "%C3%A9"),
        ("100%", "100%25"),
    ] {
        assert_eq!(percent_encode(input), want, "{input:?}");
    }
}

#[test]
fn versions_compare_number_by_number() {
    for (app, min, want) in [
        ("0.13.4", "0.13.4", Some(true)),
        ("0.13.4", "0.13.5", Some(false)),
        ("0.14.0", "0.13.9", Some(true)),
        ("0.9.0", "0.15.0", Some(false)),
        ("1.0", "0.99.9", Some(true)),
        ("0.15", "0.15.0", Some(true)),
        ("0.15.0", "0.15", Some(true)),
        ("0.15", "0.15.1", Some(false)),
        ("1.2.3.4", "1.2.3.5", Some(false)),
        ("0.13.4", "soon", None),
        ("", "0.1", None),
        ("0.13.4", "1.2.3.4.5", None),
        ("0.13.4", "1..2", None),
        ("0.13.4-beta", "0.1", None),
    ] {
        assert_eq!(version_at_least(app, min), want, "{app} vs {min}");
    }
}

#[test]
fn transport_errors_map_to_library_errors() {
    assert_eq!(
        LibraryError::from(TransportError::Offline),
        LibraryError::Offline
    );
    assert_eq!(
        LibraryError::from(TransportError::Http(404)),
        LibraryError::NotFound
    );
    assert_eq!(
        LibraryError::from(TransportError::Http(500)),
        LibraryError::Http(500)
    );
    assert_eq!(
        LibraryError::from(TransportError::Http(403)),
        LibraryError::Http(403)
    );
    assert_eq!(
        LibraryError::from(TransportError::TooLarge),
        LibraryError::TooLarge
    );
    for other in [
        TransportError::Cancelled,
        TransportError::Io(std::io::ErrorKind::NotFound),
        TransportError::Other("tls".into()),
    ] {
        assert!(matches!(
            LibraryError::from(other),
            LibraryError::Transport(_)
        ));
    }
    assert!(
        matches!(LibraryError::from(TransportError::Other("tls broke".into())), LibraryError::Transport(t) if t.contains("tls broke"))
    );
}
