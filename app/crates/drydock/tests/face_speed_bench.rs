// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The speed example's face hover cases and their record (`docs/specs/m17-hover-face.md`).
//! No test here asserts the speed of this machine.

use std::path::Path;

#[path = "../examples/speed/cases.rs"]
#[allow(dead_code)]
mod cases;
#[path = "../examples/speed/models.rs"]
#[allow(dead_code)]
mod models;

use cases::face_timings;
use models::Size;

const CASES: [&str; 4] = [
    "face stacked",
    "face stacked first",
    "face placed",
    "face placed first",
];

fn doc() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/performance.md");
    std::fs::read_to_string(path).expect("docs/performance.md")
}

#[test]
fn the_face_cases() {
    let timings = face_timings(&Size::QUICK, 2);
    let names: Vec<_> = timings.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, CASES);
    assert!(timings.iter().all(|t| t.samples.len() == 2));
}

#[test]
fn the_doc_names_the_group() {
    assert!(doc().contains("[infer|face|draw|scene]"));
}

/// One table in the section, with before and after for each case.
#[test]
fn the_record_has_every_case_before_and_after() {
    let doc = doc();
    let (_, section) = doc
        .split_once("\n## After `m17-hover-face`\n")
        .expect("the section");
    let section = section.split("\n## ").next().unwrap();
    assert!(section.contains("| Case | Before (ms) | After (ms) |"));
    for name in CASES {
        let row = section
            .lines()
            .find(|l| l.starts_with(&format!("| {name} |")))
            .unwrap_or_else(|| panic!("no row for {name}"));
        let ms: Vec<f64> = row
            .split('|')
            .skip(2)
            .take(2)
            .map(|cell| cell.trim().parse().unwrap_or_else(|_| panic!("{row}")))
            .collect();
        assert_eq!(ms.len(), 2, "{row}");
        if !name.ends_with("first") {
            assert!(ms[1] < ms[0], "a move got faster: {row}");
        }
    }
}
