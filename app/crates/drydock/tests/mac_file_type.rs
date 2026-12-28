// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m18-mac-file-type: the bundle's `Info.plist` declares the `.drydock` model type and its icon.
//! Runs on Linux and macOS, with a stand-in for the program.
//! See docs/specs/m18-mac-file-type.md.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use usvg::roxmltree;

#[derive(Debug, PartialEq)]
enum Value {
    String(String),
    Bool(bool),
    Array(Vec<Value>),
    Dict(BTreeMap<String, Value>),
}

fn text(s: &str) -> Value {
    Value::String(s.to_string())
}

fn strings(items: &[&str]) -> Value {
    Value::Array(items.iter().map(|s| text(s)).collect())
}

fn dict(entries: Vec<(&str, Value)>) -> Value {
    Value::Dict(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

/// Bundles a stand-in program with the real script; returns `Drydock.app`.
fn bundle(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("drydock file type-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("program"), b"#!/bin/sh\n").unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/macos/bundle.sh");
    let out = Command::new("bash")
        .arg(script)
        .args(["out", "--binary", "program"])
        .current_dir(&dir)
        .env_remove("DRYDOCK_VERSION")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "bundle.sh: {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    dir.join("out/Drydock.app")
}

fn convert(node: roxmltree::Node) -> Value {
    let children: Vec<_> = node.children().filter(|n| n.is_element()).collect();
    match node.tag_name().name() {
        "string" => text(node.text().unwrap_or("")),
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "array" => Value::Array(children.into_iter().map(convert).collect()),
        "dict" => {
            assert_eq!(children.len() % 2, 0, "keys and values alternate");
            let mut entries = BTreeMap::new();
            for pair in children.chunks(2) {
                assert_eq!(pair[0].tag_name().name(), "key");
                let key = pair[0].text().unwrap_or("").to_string();
                let old = entries.insert(key.clone(), convert(pair[1]));
                assert!(old.is_none(), "{key} appears twice in one dict");
            }
            Value::Dict(entries)
        }
        tag => panic!("unexpected <{tag}> in Info.plist"),
    }
}

/// The top `dict` of the bundle's `Info.plist`.
fn plist(app: &Path) -> BTreeMap<String, Value> {
    let source = std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(&source, options).expect("well-formed XML");
    let top = doc
        .root_element()
        .children()
        .find(|n| n.is_element())
        .expect("a dict in <plist>");
    match convert(top) {
        Value::Dict(entries) => entries,
        other => panic!("not a dict: {other:?}"),
    }
}

fn model_type() -> String {
    format!("{}.model", drydock::window_icon::APP_ID)
}

#[test]
fn the_model_type_is_exported_and_is_only_dot_drydock() {
    let app = bundle("exported");
    let expected = Value::Array(vec![dict(vec![
        ("UTTypeIdentifier", text(&model_type())),
        ("UTTypeDescription", text("Drydock model")),
        ("UTTypeConformsTo", strings(&["public.data"])),
        ("UTTypeIconFile", text("drydock.icns")),
        (
            "UTTypeTagSpecification",
            dict(vec![("public.filename-extension", strings(&["drydock"]))]),
        ),
    ])]);
    let found = plist(&app);
    assert_eq!(found.get("UTExportedTypeDeclarations"), Some(&expected));
    assert_eq!(found.get("UTImportedTypeDeclarations"), None);
}

#[test]
fn the_program_is_the_default_app_for_the_model_type() {
    let app = bundle("document");
    let id = model_type();
    let expected = Value::Array(vec![dict(vec![
        ("CFBundleTypeName", text("Drydock model")),
        ("CFBundleTypeRole", text("Editor")),
        ("LSHandlerRank", text("Owner")),
        ("LSItemContentTypes", strings(&[&id])),
        ("CFBundleTypeIconFile", text("drydock.icns")),
    ])]);
    assert_eq!(plist(&app).get("CFBundleDocumentTypes"), Some(&expected));
}

#[test]
fn the_document_icon_is_in_the_bundle() {
    let app = bundle("icon");
    let found = plist(&app);
    for (list, key) in [
        ("CFBundleDocumentTypes", "CFBundleTypeIconFile"),
        ("UTExportedTypeDeclarations", "UTTypeIconFile"),
    ] {
        let Some(Value::Array(items)) = found.get(list) else {
            panic!("no {list} array");
        };
        let Some(Value::Dict(first)) = items.first() else {
            panic!("no dict in {list}");
        };
        let Some(Value::String(name)) = first.get(key) else {
            panic!("no {key}");
        };
        let path = app.join("Contents/Resources").join(name);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(bytes.starts_with(b"icns"), "{name} is an icns file");
    }
}
