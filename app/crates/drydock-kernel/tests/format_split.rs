// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The reader handles each record type in its own function, and reports the same errors
//! on the same lines as before the split (`docs/specs/m17-split-format.md`).

use drydock_kernel::format::*;
use drydock_kernel::model::*;
use drydock_kernel::stock_items::*;
use drydock_kernel::topology::*;

// -- structure ----------------------------------------------------------------------------

const SOURCE: &str = include_str!("../src/format.rs");

const READERS: [&str; 25] = [
    "read_end",
    "read_material",
    "read_stock",
    "read_source",
    "read_attr",
    "read_stockitem",
    "read_stockprofile",
    "read_madefrom",
    "read_board",
    "read_definition",
    "read_body",
    "read_vertex",
    "read_edge",
    "read_face",
    "read_curve",
    "read_paint",
    "read_texmap",
    "read_instance",
    "read_guide",
    "read_tag",
    "read_tagged",
    "read_geolocation",
    "read_units",
    "read_background",
    "read_sun",
];

/// The text of the top-level `fn apply_line`, from its first line to its closing brace.
fn apply_line_source() -> Vec<&'static str> {
    let mut lines = SOURCE
        .lines()
        .skip_while(|line| !line.starts_with("fn apply_line("));
    let mut found = Vec::new();
    for line in &mut lines {
        found.push(line);
        if line == "}" {
            break;
        }
    }
    assert!(
        !found.is_empty(),
        "format.rs has no top-level fn apply_line"
    );
    found
}

#[test]
fn every_record_type_has_its_own_function() {
    for name in READERS {
        let plain = format!("fn {name}(");
        let generic = format!("fn {name}<");
        assert!(
            SOURCE.contains(&plain) || SOURCE.contains(&generic),
            "format.rs has no function {name}"
        );
    }
}

#[test]
fn apply_line_only_dispatches() {
    let lines = apply_line_source();
    assert!(lines.len() <= 90, "apply_line is {} lines", lines.len());
    let body = lines.join("\n");
    for name in READERS {
        assert!(body.contains(name), "apply_line does not call {name}");
    }
}

// -- errors -------------------------------------------------------------------------------

fn check(version: u32, records: &[&str], kind: ReadErrorKind) {
    // The last record is the one refused; the header is line 1.
    let text = format!("drydock-model {version}\n{}\nend\n", records.join("\n"));
    let line = records.len() + 1;
    match from_text(&text) {
        Ok(_) => panic!("expected an error for {text:?}"),
        Err(e) => assert_eq!(e, ReadError { line, kind }, "text: {text:?}"),
    }
}

fn bad(version: u32, records: &[&str]) {
    check(version, records, ReadErrorKind::BadField);
}

fn refused(version: u32, records: &[&str], error: ModelError) {
    check(version, records, ReadErrorKind::Rejected(error));
}

const DEF: &str = "definition 0 component \"d\"";
const MAT: &str = "material 0 1 1 1 1 \"m\" -";
const IDENTITY: &str = "1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1";

#[test]
fn material_fields() {
    bad(1, &["material x 1 1 1 1 \"m\" -"]);
    bad(3, &["material 0 1 1 1 1 \"B\" tex.png"]);
}

#[test]
fn repeated_edge_and_face_ids() {
    let base = [
        "body root",
        "vertex 0 0 0 0",
        "vertex 1 1 0 0",
        "vertex 2 0 1 0",
        "edge 0 0 1",
        "edge 1 1 2",
        "edge 2 2 0",
    ];
    let taken = || ModelError::Topo(TopoError::IdInUse);

    let mut records = base.to_vec();
    records.push("edge 0 0 1");
    refused(1, &records, taken());

    let mut records = base.to_vec();
    records.extend(["face 0 +0 +1 +2", "face 0 +0 +1 +2"]);
    refused(1, &records, taken());
}

#[test]
fn definition_instance_and_paint_ids() {
    bad(1, &["definition x component \"d\""]);
    let instance = format!("instance x 0 - {IDENTITY} \"n\"");
    bad(1, &[DEF, "body root", &instance]);
    bad(1, &["body root", "paint x - -"]);
}

#[test]
fn curve_outside_a_body_is_refused_before_its_fields_are_read() {
    check(
        6,
        &["curve x 0 0 0 0 0 1 1 0 0 1 0 1 0 1 2"],
        ReadErrorKind::NoBody,
    );
}

#[test]
fn stock_records_check_fields_before_the_material() {
    bad(9, &["stock 0 \"sheet\" 1 2"]);
    bad(9, &["stock 5 sheet x 2"]);
}

#[test]
fn source_records_check_in_order() {
    let source = "source material 0 \"o\" \"a\" \"1\"";
    bad(10, &[MAT, source, source]);
    bad(10, &["source material x \"o\" \"a\" \"1\""]);
    refused(
        10,
        &["source stock 0 official \"a\" \"1\""],
        ModelError::MissingStock(StockId(0)),
    );
    refused(
        10,
        &["source definition 7 official \"a\" \"1\""],
        ModelError::MissingDefinition(DefinitionId(7)),
    );
}

#[test]
fn attr_value_is_read_before_the_definition_is_looked_up() {
    bad(10, &["attr 7 \"w\" length x"]);
}

#[test]
fn stockitem_sheet_fields() {
    for line in [
        "stockitem 1 sheet x 2 1 length - \"a\" \"\"",
        "stockitem 1 sheet 0.02 x 1 length - \"a\" \"\"",
        "stockitem 1 sheet 0.02 2 x length - \"a\" \"\"",
        "stockitem 1 sheet 0.02 2 1 across - \"a\" \"\"",
        "stockitem 1 sheet 0.02 2 1 length x \"a\" \"\"",
        "stockitem 1 sheet 0.02 2 1 length - a \"\"",
        "stockitem 1 sheet 0.02 2 1 length - \"a\" -",
    ] {
        bad(10, &[line]);
    }
}

#[test]
fn units_fields() {
    bad(5, &["units architectural x"]);
    bad(5, &["units \"decimal\" m 2"]);
    bad(5, &["units decimal \"m\" 2"]);
}

#[test]
fn units_precision_past_a_byte_is_refused_by_the_model() {
    refused(5, &["units decimal m 300"], ModelError::BadSettings);
    refused(5, &["units architectural 256"], ModelError::BadSettings);
}

#[test]
fn a_second_settings_record_is_reported_before_its_values() {
    bad(5, &["units decimal m 2", "units decimal m 300"]);
    bad(
        8,
        &[
            "background 0 0 0 off 0 0 0 on 0 0 0",
            "background 2 0 0 off 0 0 0 on 0 0 0",
        ],
    );
    bad(4, &["geolocation 0 0 0 0", "geolocation 91 0 0 0"]);
    bad(
        4,
        &[
            "sun 2026 6 21 12 0 off off 0.5 0.5 off",
            "sun 2026 2 30 12 0 off off 0.5 0.5 off",
        ],
    );
}

#[test]
fn sun_fields() {
    bad(4, &["sun x 1 2 3 4 off on 0.5 0.5 off"]);
}

#[test]
fn version_gate_comes_before_the_fields() {
    check(1, &["guide x"], ReadErrorKind::UnknownRecord);
}

#[test]
fn a_broken_escape_is_a_bad_field() {
    bad(7, &["tag 0 on \"a\\u"]);
}
