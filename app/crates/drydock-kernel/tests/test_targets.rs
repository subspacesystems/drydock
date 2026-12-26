// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Some crates link most of their integration tests as one program: `autotests = false`, and
//! `tests/it.rs` lists each file as a module. Cargo then builds nothing it is not told about, so
//! a forgotten file would silently never run. These tests catch that, in every crate of the
//! workspace.

use std::fs;
use std::path::{Path, PathBuf};

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// What a manifest says about its test targets.
struct Manifest {
    autotests: bool,
    /// The `path` of each `[[test]]`, or `tests/NAME.rs` when it only has a name.
    tests: Vec<String>,
}

fn manifest(text: &str) -> Manifest {
    let mut out = Manifest {
        autotests: true,
        tests: Vec::new(),
    };
    let mut section = String::new();
    let (mut name, mut path) = (None::<String>, None::<String>);
    for line in text.lines().chain(["[end]"]) {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            if section == "[[test]]" {
                let fallback = name.take().map(|n| format!("tests/{n}.rs"));
                out.tests.extend(path.take().or(fallback));
            }
            (name, path) = (None, None);
            section = line.to_string();
        } else if let Some((key, value)) = line.split_once('=') {
            let value = value.trim().trim_matches('"').to_string();
            match (section.as_str(), key.trim()) {
                ("[package]", "autotests") => out.autotests = value != "false",
                ("[[test]]", "name") => name = Some(value),
                ("[[test]]", "path") => path = Some(value),
                _ => {}
            }
        }
    }
    out
}

/// The `(file, module)` pairs of `tests/it.rs`: a `#[path = "FILE"]` line, then `mod MODULE;`.
fn modules(it: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut file = None;
    for line in it.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#[path = \"") {
            file = rest.strip_suffix("\"]").map(str::to_string);
        } else if let Some(rest) = line.strip_prefix("mod ")
            && let Some(f) = file.take()
        {
            out.push((f, rest.trim_end_matches(';').to_string()));
        }
    }
    out
}

/// Everything wrong with how the crate at `dir` declares its tests. A crate with neither
/// `autotests = false` nor `tests/it.rs` has nothing to check.
fn problems(dir: &Path) -> Vec<String> {
    let m = manifest(&read(&dir.join("Cargo.toml")));
    let tests = dir.join("tests");
    let it = tests.join("it.rs");
    if m.autotests && !it.is_file() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if m.autotests {
        out.push("tests/it.rs exists, so [package] needs `autotests = false`".to_string());
    }
    let listed = if it.is_file() {
        modules(&read(&it))
    } else {
        Vec::new()
    };
    if it.is_file() && !m.tests.iter().any(|t| t == "tests/it.rs") {
        out.push("tests/it.rs is not declared as a [[test]]".to_string());
    }
    for (file, module) in &listed {
        let stem = file.trim_end_matches(".rs");
        if *module != format!("t_{stem}") {
            out.push(format!("{file} must be `mod t_{stem};`, not `{module}`"));
        }
    }
    let Ok(entries) = fs::read_dir(&tests) else {
        return out;
    };
    let mut found: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    found.sort();
    for path in found {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // A test program is a `.rs` file, or a directory with a `main.rs`.
        let target = if path.is_dir() && path.join("main.rs").is_file() {
            format!("tests/{name}/main.rs")
        } else if path.is_file() && name.ends_with(".rs") && name != "it.rs" {
            format!("tests/{name}")
        } else {
            continue;
        };
        let in_it = listed.iter().any(|(f, _)| *f == name);
        let own = m.tests.contains(&target);
        match (in_it, own) {
            (false, false) => out.push(format!(
                "{target} never runs: list it in tests/it.rs or declare it as a [[test]]"
            )),
            (true, true) => out.push(format!("{target} runs twice: in tests/it.rs and alone")),
            _ => {}
        }
    }
    out
}

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn the_kernel_tests_are_one_program() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let m = manifest(&read(&dir.join("Cargo.toml")));
    assert!(!m.autotests, "set `autotests = false` in [package]");
    assert_eq!(m.tests, ["tests/it.rs"]);
}

#[test]
fn every_test_file_in_the_workspace_is_built() {
    let mut all = Vec::new();
    let mut merged = 0;
    for entry in fs::read_dir(crates()).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.join("Cargo.toml").is_file() {
            continue;
        }
        merged += usize::from(dir.join("tests/it.rs").is_file());
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        all.extend(problems(&dir).into_iter().map(|p| format!("{name}: {p}")));
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
    assert!(merged >= 1, "no crate with tests/it.rs was found");
}

/// A crate made up in the temporary directory, removed on drop.
struct Fake(PathBuf);

impl Fake {
    fn new(name: &str, manifest: &str, files: &[(&str, &str)]) -> Fake {
        let root = std::env::temp_dir().join(format!(
            "drydock-test-targets-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Cargo.toml"), manifest).unwrap();
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Fake(root)
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const MERGED: &str = "[package]\nname = \"x\"\nautotests = false # one program\n\n\
                      [[test]]\nname = \"it\"\npath = \"tests/it.rs\"\n\n\
                      [[test]]\nname = \"alone\"\n\n[dependencies]\n";

const IT: &str = "#[path = \"a.rs\"]\nmod t_a;\n";

#[test]
fn a_crate_that_builds_every_file_has_no_problems() {
    let fake = Fake::new(
        "good",
        MERGED,
        &[
            ("tests/it.rs", IT),
            ("tests/a.rs", ""),
            ("tests/alone.rs", ""),
            ("tests/helper/mod.rs", ""),
            ("tests/a.proptest-regressions", ""),
        ],
    );
    assert_eq!(problems(&fake.0), Vec::<String>::new());
}

#[test]
fn a_forgotten_file_is_reported() {
    let fake = Fake::new(
        "forgotten",
        MERGED,
        &[
            ("tests/it.rs", IT),
            ("tests/a.rs", ""),
            ("tests/b.rs", ""),
            ("tests/dir/main.rs", ""),
        ],
    );
    let found = problems(&fake.0);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("tests/b.rs never runs"), "{found:?}");
    assert!(
        found[1].starts_with("tests/dir/main.rs never runs"),
        "{found:?}"
    );
}

#[test]
fn twice_built_and_misnamed_files_are_reported() {
    let it = "#[path = \"a.rs\"]\nmod wrong;\n#[path = \"alone.rs\"]\nmod t_alone;\n";
    let fake = Fake::new(
        "twice",
        MERGED,
        &[
            ("tests/it.rs", it),
            ("tests/a.rs", ""),
            ("tests/alone.rs", ""),
        ],
    );
    let found = problems(&fake.0);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("mod t_a;"), "{found:?}");
    assert!(found[1].contains("runs twice"), "{found:?}");
}

#[test]
fn a_merged_list_without_autotests_off_is_reported() {
    let fake = Fake::new(
        "auto",
        "[package]\nname = \"x\"\n",
        &[("tests/it.rs", IT), ("tests/a.rs", "")],
    );
    let found = problems(&fake.0);
    assert!(found.iter().any(|p| p.contains("autotests")), "{found:?}");
}
