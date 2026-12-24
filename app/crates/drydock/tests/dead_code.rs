// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m17-dead-code: no stale dead-code allows, no forwarding wrappers nothing needs.
//! See docs/specs/m17-dead-code.md.

use std::path::{Path, PathBuf};

/// Sources that may still allow dead code, as (path under `app/crates`, why). A new entry
/// needs a reason the compiler cannot see the use.
const ALLOWED: &[(&str, &str)] = &[];

fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// Every crate's `src/` and build script (tests and examples are not scanned), as
/// (path under `app/crates`, contents).
fn sources() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap() {
        let dir = entry.unwrap().path();
        if dir.join("src").is_dir() {
            rust_files(&dir.join("src"), &mut files);
        }
        if dir.join("build.rs").is_file() {
            files.push(dir.join("build.rs"));
        }
    }
    assert!(files.len() > 40, "found only {} sources", files.len());
    files
        .iter()
        .map(|file| {
            let name = file.strip_prefix(&crates).unwrap();
            let name = name.to_string_lossy().replace('\\', "/");
            (name, std::fs::read_to_string(file).unwrap())
        })
        .collect()
}

/// Whether a line of code (comments cut off) silences the dead-code lint.
fn silences_dead_code(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or_default();
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    code.contains("dead_code") || code.contains("allow(unused)") || code.contains("allow(unused,")
}

#[test]
fn no_source_allows_dead_code() {
    let mut bad = Vec::new();
    for (name, source) in sources() {
        if ALLOWED.iter().any(|(path, _)| *path == name) {
            continue;
        }
        for (index, line) in source.lines().enumerate() {
            if silences_dead_code(line) {
                bad.push(format!("{name}:{}: {}", index + 1, line.trim()));
            }
        }
    }
    assert!(bad.is_empty(), "dead code allowed:\n{}", bad.join("\n"));
}

#[test]
fn forwarding_wrappers_are_gone() {
    let mut bad = Vec::new();
    for (name, source) in sources() {
        for wrapper in ["fn show_current_scene(", "fn model_info_window("] {
            if source.contains(wrapper) {
                bad.push(format!("{name}: {wrapper}..)"));
            }
        }
    }
    assert!(bad.is_empty(), "wrappers still there:\n{}", bad.join("\n"));
}
