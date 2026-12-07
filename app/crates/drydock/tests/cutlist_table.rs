// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut List window's tables and the CSV text (`docs/specs/m14-cutlist-ui.md`).

mod cutlist_ui_common;
use cutlist_ui_common::*;

use drydock::cutlist_ui::{CutListTable, MaterialsRow, cut_list_table, to_csv};
use drydock_kernel::cutlist::Scope;
use drydock_kernel::model::*;
use drydock_kernel::units::{LengthFormat, Unit};
use glam::DMat4;

const IN: f64 = 0.0254;

fn inches() -> LengthFormat {
    LengthFormat::Decimal {
        unit: Unit::Inch,
        decimals: 2,
    }
}

fn paint_all(
    model: &mut Model,
    faces: &[drydock_kernel::topology::FaceId],
    def: DefinitionId,
    m: MaterialId,
) {
    for &face in faces {
        paint_front(model, BodyId::Definition(def), face, Some(m));
    }
}

fn named_material(model: &mut Model, name: &str, stock: Stock) -> MaterialId {
    let mut m = Material::new(name, [0.5, 0.4, 0.3, 1.0]);
    m.stock = stock;
    model.add_material(m, &mut ModelEdit::new())
}

/// Two oak sides (30 x 5.5 x 0.75 in), one plywood top (48 x 24 x 0.75 in), one plywood
/// panel too big for a 4 x 8 ft sheet (100 x 50 x 0.75 in), one unpainted rail.
/// Returns the model and the ids of the two sides.
fn cabinet() -> (Model, Vec<drydock_kernel::model::InstanceId>) {
    let mut model = Model::new();
    let oak = named_material(&mut model, "Oak", Stock::Board);
    let ply = named_material(
        &mut model,
        "Birch ply",
        Stock::Sheet {
            size: DEFAULT_SHEET_SIZE,
        },
    );
    let mut sides = Vec::new();
    let (side, faces) = board(&mut model, "Side", v(30.0 * IN, 5.5 * IN, 0.75 * IN));
    paint_all(&mut model, &faces, side, oak);
    for _ in 0..2 {
        sides.push(place_root(&mut model, side, DMat4::IDENTITY));
    }
    let (top, faces) = board(&mut model, "Top", v(48.0 * IN, 24.0 * IN, 0.75 * IN));
    paint_all(&mut model, &faces, top, ply);
    place_root(&mut model, top, DMat4::IDENTITY);
    let (back, faces) = board(&mut model, "Back", v(100.0 * IN, 50.0 * IN, 0.75 * IN));
    paint_all(&mut model, &faces, back, ply);
    place_root(&mut model, back, DMat4::IDENTITY);
    let (rail, _) = board(&mut model, "Rail", v(24.0 * IN, 2.0 * IN, 1.0 * IN));
    place_root(&mut model, rail, DMat4::IDENTITY);
    (model, sides)
}

fn part_row<'a>(table: &'a CutListTable, name: &str) -> &'a Vec<String> {
    table
        .parts
        .iter()
        .find(|row| row[1] == name)
        .unwrap_or_else(|| panic!("no row {name}: {:?}", table.parts))
}

fn materials_row<'a>(table: &'a CutListTable, material: &str) -> Vec<&'a MaterialsRow> {
    table
        .materials
        .iter()
        .filter(|row| row.cells[0] == material)
        .collect()
}

#[test]
fn parts_header_names_the_unit() {
    let table = cut_list_table(&Model::new(), &Scope::Model, inches());
    assert_eq!(
        table.parts_header,
        [
            "Qty",
            "Name",
            "Length (in)",
            "Width (in)",
            "Thickness (in)",
            "Material"
        ]
    );
    assert_eq!(
        table.materials_header,
        ["Material", "Thickness (in)", "Amount", "Unit"]
    );
    assert!(table.parts.is_empty());
    assert!(table.materials.is_empty());
}

#[test]
fn header_follows_the_model_unit() {
    let mm = LengthFormat::Decimal {
        unit: Unit::Millimeter,
        decimals: 1,
    };
    let table = cut_list_table(&Model::new(), &Scope::Model, mm);
    assert_eq!(table.parts_header[2], "Length (mm)");
    assert_eq!(table.materials_header[1], "Thickness (mm)");
}

#[test]
fn architectural_format_keeps_its_own_text_and_a_plain_header() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Leg", v(30.5 * IN, 3.0 * IN, 1.5 * IN));
    place_root(&mut model, def, DMat4::IDENTITY);
    let table = cut_list_table(
        &model,
        &Scope::Model,
        LengthFormat::Architectural { denominator: 8 },
    );
    assert_eq!(table.parts_header[2], "Length");
    assert_eq!(table.parts[0][2], "2' 6 1/2\"");
    assert_eq!(table.parts[0][3], "3\"");
}

#[test]
fn parts_rows_have_quantity_sizes_and_material() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    assert_eq!(table.parts.len(), 4, "{:?}", table.parts);
    assert_eq!(
        part_row(&table, "Side"),
        &["2", "Side", "30", "5.5", "0.75", "Oak"]
    );
    assert_eq!(
        part_row(&table, "Top"),
        &["1", "Top", "48", "24", "0.75", "Birch ply"]
    );
    // No material: the cell is empty.
    assert_eq!(part_row(&table, "Rail"), &["1", "Rail", "24", "2", "1", ""]);
}

#[test]
fn the_selection_limits_the_parts() {
    let (model, sides) = cabinet();
    let table = cut_list_table(&model, &Scope::Instances(vec![sides[0]]), inches());
    assert_eq!(table.parts.len(), 1);
    assert_eq!(part_row(&table, "Side")[0], "1");
    // Board feet of one side only: 30 x 5.5 x 0.75 / 144 = 0.859 -> "0.86".
    let oak = materials_row(&table, "Oak");
    assert_eq!(oak.len(), 1);
    assert_eq!(oak[0].cells[2], "0.86");
}

#[test]
fn boards_are_listed_in_board_feet_with_two_decimals() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let oak = materials_row(&table, "Oak");
    assert_eq!(oak.len(), 1);
    // 2 x (30 x 5.5 x 0.75 / 144) = 1.71875.
    assert_eq!(oak[0].cells, ["Oak", "", "1.72", "board feet"]);
    assert!(!oak[0].warning);
}

#[test]
fn boards_without_a_material_are_listed_as_no_material() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let none = materials_row(&table, "No material");
    assert_eq!(none.len(), 1);
    // 24 x 2 x 1 / 144 = 0.333.
    assert_eq!(none[0].cells, ["No material", "", "0.33", "board feet"]);
}

#[test]
fn sheets_are_counted_by_material_and_thickness_with_a_warning_row() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let ply = materials_row(&table, "Birch ply");
    assert_eq!(ply.len(), 2, "{ply:?}");
    assert_eq!(ply[0].cells, ["Birch ply", "0.75", "1", "sheets"]);
    assert!(!ply[0].warning);
    assert!(ply[1].warning);
    assert_eq!(ply[1].cells[0], "Birch ply");
    assert!(
        ply[1].cells[3].contains("Back"),
        "the warning names the oversize part: {:?}",
        ply[1].cells
    );
}

#[test]
fn board_lines_come_before_sheet_lines() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let first_sheet = table
        .materials
        .iter()
        .position(|r| r.cells[3] == "sheets")
        .unwrap();
    let last_board = table
        .materials
        .iter()
        .rposition(|r| r.cells[3] == "board feet")
        .unwrap();
    assert!(last_board < first_sheet);
}

// -- CSV ---------------------------------------------------------------------------------

fn small_table() -> CutListTable {
    CutListTable {
        parts_header: [
            "Qty",
            "Name",
            "Length (in)",
            "Width (in)",
            "Thickness (in)",
            "Material",
        ]
        .map(String::from)
        .to_vec(),
        parts: vec![
            ["2", "Side", "30", "5.5", "0.75", "Oak"]
                .map(String::from)
                .to_vec(),
        ],
        materials_header: ["Material", "Thickness (in)", "Amount", "Unit"]
            .map(String::from)
            .to_vec(),
        materials: vec![MaterialsRow {
            cells: ["Oak", "", "1.72", "board feet"].map(String::from),
            warning: false,
        }],
    }
}

#[test]
fn csv_has_header_parts_blank_line_then_materials() {
    let csv = to_csv(&small_table());
    assert_eq!(
        csv,
        "Qty,Name,Length (in),Width (in),Thickness (in),Material\r\n\
         2,Side,30,5.5,0.75,Oak\r\n\
         \r\n\
         Material,Thickness (in),Amount,Unit\r\n\
         Oak,,1.72,board feet\r\n"
    );
}

#[test]
fn csv_quotes_commas_quotes_and_line_breaks() {
    let mut table = small_table();
    table.parts[0][1] = "Side, left".to_string();
    table.parts[0][5] = "Oak \"select\"".to_string();
    table.materials[0].cells[0] = "two\nlines".to_string();
    let csv = to_csv(&table);
    assert!(
        csv.contains("2,\"Side, left\",30,5.5,0.75,\"Oak \"\"select\"\"\"\r\n"),
        "{csv}"
    );
    assert!(csv.contains("\"two\nlines\",,1.72,board feet\r\n"), "{csv}");
}

#[test]
fn csv_of_an_empty_model_is_the_two_headers() {
    let table = cut_list_table(&Model::new(), &Scope::Model, inches());
    assert_eq!(
        to_csv(&table),
        "Qty,Name,Length (in),Width (in),Thickness (in),Material\r\n\
         \r\n\
         Material,Thickness (in),Amount,Unit\r\n"
    );
}

#[test]
fn csv_of_the_cabinet_has_a_row_per_line() {
    let (model, _) = cabinet();
    let csv = to_csv(&cut_list_table(&model, &Scope::Model, inches()));
    assert!(csv.contains("2,Side,30,5.5,0.75,Oak\r\n"), "{csv}");
    assert!(csv.contains("Oak,,1.72,board feet\r\n"), "{csv}");
    assert!(csv.contains("Birch ply,0.75,1,sheets\r\n"), "{csv}");
    assert!(csv.ends_with("\r\n"));
}
