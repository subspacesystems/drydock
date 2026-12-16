// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Cut List window's tables and the CSV text (`docs/specs/m14-cutlist-ui.md`; the
//! materials list by stock item, `docs/specs/m14-material-no-stock-type.md`).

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

/// `count` copies of a `length x width x thickness` in box named `name`, made from `stock`.
fn parts_of(
    model: &mut Model,
    name: &str,
    size_in: [f64; 3],
    stock: Option<StockId>,
    count: usize,
) -> Vec<InstanceId> {
    let (def, _) = board(
        model,
        name,
        v(size_in[0] * IN, size_in[1] * IN, size_in[2] * IN),
    );
    model
        .set_made_from(def, stock, &mut ModelEdit::new())
        .unwrap();
    (0..count)
        .map(|_| place_root(model, def, DMat4::IDENTITY))
        .collect()
}

/// The cabinet of the try-it steps: an "Oak 1x4" board item (0.75 x 3.5 in, material Oak) and a
/// "3/4 Birch ply" sheet item (0.75 in, 96 x 48 in, material Birch ply); two 30 in and two
/// 17 in boards, two 30 x 12 in and two 24 x 12 in panels, one "Back" panel too big for the
/// sheet (100 x 50 in), and one unpainted "Block" made from nothing. No face is painted: the
/// parts take their stock item's material. Returns the model and the two 30 in boards.
fn cabinet() -> (Model, Vec<InstanceId>) {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let ply = material(&mut model, "Birch ply");
    let mut one_by_four = StockItem::board("Oak 1x4", 0.75 * IN, 3.5 * IN);
    one_by_four.material = Some(oak);
    let one_by_four = add_stock(&mut model, one_by_four);
    let mut sheet = StockItem::sheet("3/4 Birch ply", 0.75 * IN, 96.0 * IN, 48.0 * IN);
    sheet.material = Some(ply);
    let sheet = add_stock(&mut model, sheet);
    let sides = parts_of(&mut model, "Side", [30.0, 3.5, 0.75], Some(one_by_four), 2);
    parts_of(&mut model, "Rail", [17.0, 3.5, 0.75], Some(one_by_four), 2);
    parts_of(&mut model, "Top", [30.0, 12.0, 0.75], Some(sheet), 2);
    parts_of(&mut model, "Shelf", [24.0, 12.0, 0.75], Some(sheet), 2);
    parts_of(&mut model, "Back", [100.0, 50.0, 0.75], Some(sheet), 1);
    parts_of(&mut model, "Block", [24.0, 2.0, 1.0], None, 1);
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

fn cells(row: &MaterialsRow) -> Vec<&str> {
    row.cells.iter().map(String::as_str).collect()
}

#[test]
fn parts_header_names_the_unit() {
    let table = cut_list_table(&Model::new(), &Scope::Model, inches());
    assert_eq!(
        table.parts_header,
        [
            "Qty",
            "Name",
            "Stock",
            "Length (in)",
            "Width (in)",
            "Thickness (in)",
            "Material",
            "Ends"
        ]
    );
    assert_eq!(
        table.materials_header,
        [
            "Material",
            "Stock",
            "Thickness (in)",
            "Sheet size (in)",
            "Amount",
            "Unit"
        ]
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
    assert_eq!(table.parts_header[3], "Length (mm)");
    assert_eq!(table.materials_header[2], "Thickness (mm)");
    assert_eq!(table.materials_header[3], "Sheet size (mm)");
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
    assert_eq!(table.parts_header[3], "Length");
    assert_eq!(table.parts[0][3], "2' 6 1/2\"");
    assert_eq!(table.parts[0][4], "3\"");
    assert_eq!(table.materials_header[2], "Thickness");
    assert_eq!(table.materials_header[3], "Sheet size");
}

#[test]
fn parts_rows_have_quantity_sizes_and_material() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    assert_eq!(table.parts.len(), 6, "{:?}", table.parts);
    assert_eq!(
        part_row(&table, "Side"),
        &["2", "Side", "Oak 1x4", "30", "3.5", "0.75", "Oak", ""]
    );
    assert_eq!(
        part_row(&table, "Top"),
        &[
            "2",
            "Top",
            "3/4 Birch ply",
            "30",
            "12",
            "0.75",
            "Birch ply",
            ""
        ]
    );
    // No material: the cell is empty.
    assert_eq!(
        part_row(&table, "Block"),
        &["1", "Block", "", "24", "2", "1", "", ""]
    );
}

#[test]
fn the_selection_limits_the_parts() {
    let (model, sides) = cabinet();
    let table = cut_list_table(&model, &Scope::Instances(vec![sides[0]]), inches());
    assert_eq!(table.parts.len(), 1);
    assert_eq!(part_row(&table, "Side")[0], "1");
    // Board feet of one side only: 30 x 3.5 x 0.75 / 144 = 0.547 -> "0.55".
    let oak = materials_row(&table, "Oak");
    assert_eq!(oak.len(), 1);
    assert_eq!(cells(oak[0]), ["Oak", "", "", "", "0.55", "board feet"]);
    assert!(
        materials_row(&table, "Birch ply").is_empty(),
        "{:?}",
        table.materials
    );
}

#[test]
fn boards_are_listed_in_board_feet_by_material_with_two_decimals() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let oak = materials_row(&table, "Oak");
    assert_eq!(oak.len(), 1);
    // (2 x 30 + 2 x 17) x 3.5 x 0.75 / 144 = 1.7135.
    assert_eq!(cells(oak[0]), ["Oak", "", "", "", "1.71", "board feet"]);
    assert!(!oak[0].warning);
}

#[test]
fn boards_without_a_material_are_listed_as_no_material() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let none = materials_row(&table, "No material");
    assert_eq!(none.len(), 1);
    // 24 x 2 x 1 / 144 = 0.333.
    assert_eq!(
        cells(none[0]),
        ["No material", "", "", "", "0.33", "board feet"]
    );
}

#[test]
fn sheets_are_counted_per_sheet_stock_item_with_a_warning_row() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let ply = materials_row(&table, "Birch ply");
    assert_eq!(ply.len(), 2, "{ply:?}");
    // (2 x 30 x 12 + 2 x 24 x 12) = 1296 in^2 of a 4608 in^2 sheet: 1 sheet; Back is left out.
    assert_eq!(
        cells(ply[0]),
        [
            "Birch ply",
            "3/4 Birch ply",
            "0.75",
            "96 x 48",
            "1",
            "sheets"
        ]
    );
    assert!(!ply[0].warning);
    assert!(ply[1].warning);
    assert_eq!(
        cells(ply[1]),
        [
            "Birch ply",
            "3/4 Birch ply",
            "0.75",
            "96 x 48",
            "",
            "Too large for the sheet: Back"
        ]
    );
}

#[test]
fn the_materials_list_is_boards_then_sheets() {
    let (model, _) = cabinet();
    let table = cut_list_table(&model, &Scope::Model, inches());
    let units: Vec<(&str, &str)> = table
        .materials
        .iter()
        .map(|r| (r.cells[0].as_str(), r.cells[5].as_str()))
        .collect();
    assert_eq!(
        units,
        [
            ("No material", "board feet"),
            ("Oak", "board feet"),
            ("Birch ply", "sheets"),
            ("Birch ply", "Too large for the sheet: Back"),
        ]
    );
}

#[test]
fn a_sheet_item_without_a_material_has_an_empty_material_cell() {
    let mut model = Model::new();
    let mdf = add_stock(
        &mut model,
        StockItem::sheet("1/2 MDF", 0.5 * IN, 96.0 * IN, 48.0 * IN),
    );
    parts_of(&mut model, "Door", [20.0, 15.0, 0.5], Some(mdf), 3);
    let table = cut_list_table(&model, &Scope::Model, inches());
    assert_eq!(table.materials.len(), 1, "{:?}", table.materials);
    assert_eq!(
        cells(&table.materials[0]),
        ["", "1/2 MDF", "0.5", "96 x 48", "1", "sheets"]
    );
}

#[test]
fn a_painted_part_of_a_sheet_item_still_counts_in_that_items_sheets() {
    let mut model = Model::new();
    let red = material(&mut model, "Red");
    let ply = add_stock(
        &mut model,
        StockItem::sheet("Ply", 0.75 * IN, 96.0 * IN, 48.0 * IN),
    );
    // Two panels of 48 x 48 in: one painted red, one not; together exactly one sheet.
    let (painted, faces) = board(&mut model, "Painted", v(48.0 * IN, 48.0 * IN, 0.75 * IN));
    for face in faces {
        paint_front(&mut model, BodyId::Definition(painted), face, Some(red));
    }
    model
        .set_made_from(painted, Some(ply), &mut ModelEdit::new())
        .unwrap();
    place_root(&mut model, painted, DMat4::IDENTITY);
    parts_of(&mut model, "Plain", [48.0, 48.0, 0.75], Some(ply), 1);
    let table = cut_list_table(&model, &Scope::Model, inches());
    assert_eq!(table.materials.len(), 1, "{:?}", table.materials);
    assert_eq!(
        cells(&table.materials[0]),
        ["", "Ply", "0.75", "96 x 48", "1", "sheets"]
    );
}

#[test]
fn a_material_alone_never_makes_sheets() {
    // A part painted with a material, made from nothing, counts in board feet whatever the
    // material is called.
    let mut model = Model::new();
    let ply = material(&mut model, "Plywood");
    let (top, faces) = board(&mut model, "Top", v(48.0 * IN, 24.0 * IN, 0.75 * IN));
    for face in faces {
        paint_front(&mut model, BodyId::Definition(top), face, Some(ply));
    }
    place_root(&mut model, top, DMat4::IDENTITY);
    let table = cut_list_table(&model, &Scope::Model, inches());
    // 48 x 24 x 0.75 / 144 = 6.
    assert_eq!(
        table.materials.iter().map(|r| cells(r)).collect::<Vec<_>>(),
        [["Plywood", "", "", "", "6.00", "board feet"]]
    );
}

// -- CSV ---------------------------------------------------------------------------------

fn small_table() -> CutListTable {
    CutListTable {
        parts_header: [
            "Qty",
            "Name",
            "Stock",
            "Length (in)",
            "Width (in)",
            "Thickness (in)",
            "Material",
            "Ends",
        ]
        .map(String::from)
        .to_vec(),
        parts: vec![
            [
                "2",
                "Side",
                "2x4 SPF",
                "30",
                "5.5",
                "0.75",
                "Oak",
                "45° miter one end",
            ]
            .map(String::from)
            .to_vec(),
        ],
        parts_oversize: vec![false],
        parts_warning: None,
        materials_header: [
            "Material",
            "Stock",
            "Thickness (in)",
            "Sheet size (in)",
            "Amount",
            "Unit",
        ]
        .map(String::from)
        .to_vec(),
        materials: vec![MaterialsRow {
            cells: ["Oak", "", "", "", "1.72", "board feet"].map(String::from),
            warning: false,
        }],
    }
}

#[test]
fn csv_has_header_parts_blank_line_then_materials() {
    let csv = to_csv(&small_table());
    assert_eq!(
        csv,
        "Qty,Name,Stock,Length (in),Width (in),Thickness (in),Material,Ends,Warning\r\n\
         2,Side,2x4 SPF,30,5.5,0.75,Oak,45° miter one end,\r\n\
         \r\n\
         Material,Stock,Thickness (in),Sheet size (in),Amount,Unit\r\n\
         Oak,,,,1.72,board feet\r\n"
    );
}

#[test]
fn csv_quotes_commas_quotes_and_line_breaks() {
    let mut table = small_table();
    table.parts[0][1] = "Side, left".to_string();
    table.parts[0][6] = "Oak \"select\"".to_string();
    table.materials[0].cells[0] = "two\nlines".to_string();
    let csv = to_csv(&table);
    assert!(
        csv.contains(
            "2,\"Side, left\",2x4 SPF,30,5.5,0.75,\"Oak \"\"select\"\"\",45° miter one end,\r\n"
        ),
        "{csv}"
    );
    assert!(
        csv.contains("\"two\nlines\",,,,1.72,board feet\r\n"),
        "{csv}"
    );
}

#[test]
fn csv_of_an_empty_model_is_the_two_headers() {
    let table = cut_list_table(&Model::new(), &Scope::Model, inches());
    assert_eq!(
        to_csv(&table),
        "Qty,Name,Stock,Length (in),Width (in),Thickness (in),Material,Ends,Warning\r\n\
         \r\n\
         Material,Stock,Thickness (in),Sheet size (in),Amount,Unit\r\n"
    );
}

#[test]
fn csv_of_the_cabinet_has_a_row_per_line() {
    let (model, _) = cabinet();
    let csv = to_csv(&cut_list_table(&model, &Scope::Model, inches()));
    assert!(
        csv.contains("2,Side,Oak 1x4,30,3.5,0.75,Oak,,\r\n"),
        "{csv}"
    );
    assert!(csv.contains("Oak,,,,1.71,board feet\r\n"), "{csv}");
    assert!(
        csv.contains("Birch ply,3/4 Birch ply,0.75,96 x 48,1,sheets\r\n"),
        "{csv}"
    );
    assert!(csv.ends_with("\r\n"));
}

// -- Stock, end cuts and oversize rows -------------------------------------------------------

use drydock_kernel::board::{BoardParams, EndCut, PartParams};
use drydock_kernel::model::InstanceId;
use drydock_kernel::stock_items::{StockId, StockItem};

const STOCK_COL: usize = 2;
const ENDS_COL: usize = 7;

fn two_by_four() -> StockItem {
    // A 1.5 x 3.5 in board item.
    StockItem::board("2x4 SPF", 1.5 * IN, 3.5 * IN)
}

fn add_stock(model: &mut Model, item: StockItem) -> StockId {
    model.add_stock_item(item, &mut ModelEdit::new()).unwrap()
}

fn board_at(model: &mut Model, stock: StockId, length_in: f64, ends: [EndCut; 2]) -> InstanceId {
    let mut params = BoardParams::new(stock, length_in * IN);
    params.ends = ends;
    model
        .add_board(
            BodyId::Root,
            &PartParams::from(params),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap()
}

/// A 2x4 item, one square 48 in board, one 30 in board mitered 45 degrees at one end, and a
/// freeform "Block" (30 x 3 x 2 in) made from the 2x4 item, thicker than the 1.5 in item.
fn stocked() -> Model {
    let mut model = Model::new();
    let item = add_stock(&mut model, two_by_four());
    board_at(&mut model, item, 48.0, [EndCut::SQUARE; 2]);
    board_at(
        &mut model,
        item,
        30.0,
        [EndCut::new(45.0, 0.0), EndCut::SQUARE],
    );
    let (block, _) = board(&mut model, "Block", v(30.0 * IN, 3.0 * IN, 2.0 * IN));
    model
        .set_made_from(block, Some(item), &mut ModelEdit::new())
        .unwrap();
    place_root(&mut model, block, DMat4::IDENTITY);
    // A part with no stock at all.
    let (rail, _) = board(&mut model, "Rail", v(24.0 * IN, 2.0 * IN, 1.0 * IN));
    place_root(&mut model, rail, DMat4::IDENTITY);
    model
}

#[test]
fn rows_name_their_stock_item_and_leave_it_blank_without_one() {
    let table = cut_list_table(&stocked(), &Scope::Model, inches());
    assert_eq!(table.parts.len(), 4, "{:?}", table.parts);
    assert_eq!(table.parts_oversize.len(), table.parts.len());
    assert_eq!(part_row(&table, "Rail")[STOCK_COL], "");
    assert_eq!(part_row(&table, "Block")[STOCK_COL], "2x4 SPF");
    let boards = table
        .parts
        .iter()
        .filter(|row| row[STOCK_COL] == "2x4 SPF" && row[1] != "Block")
        .count();
    assert_eq!(
        boards, 2,
        "both boards show under their stock: {:?}",
        table.parts
    );
}

#[test]
fn a_mitered_board_shows_its_end_cut_and_square_ones_are_blank() {
    let table = cut_list_table(&stocked(), &Scope::Model, inches());
    let ends: Vec<&str> = table.parts.iter().map(|r| r[ENDS_COL].as_str()).collect();
    assert_eq!(
        ends.iter().filter(|e| **e == "45° miter one end").count(),
        1,
        "{ends:?}"
    );
    assert_eq!(part_row(&table, "Rail")[ENDS_COL], "");
    assert_eq!(part_row(&table, "Block")[ENDS_COL], "");
    // The text is the kernel's, not a copy of it.
    let row = table
        .parts
        .iter()
        .find(|r| r[ENDS_COL] == "45° miter one end")
        .unwrap();
    assert_eq!(row[3], "30", "the long-point length");
}

#[test]
fn a_part_bigger_than_its_stock_is_flagged_and_named_under_the_table() {
    let table = cut_list_table(&stocked(), &Scope::Model, inches());
    for (row, flag) in table.parts.iter().zip(&table.parts_oversize) {
        assert_eq!(*flag, row[1] == "Block", "row {row:?}");
    }
    assert_eq!(
        table.parts_warning.as_deref(),
        Some("Bigger than its stock: Block")
    );
}

#[test]
fn no_oversize_row_means_no_warning() {
    // The cabinet's boards only (its Back panel is bigger than its sheet).
    let (model, sides) = cabinet();
    let table = cut_list_table(&model, &Scope::Instances(sides), inches());
    assert!(table.parts_oversize.iter().all(|f| !f));
    assert_eq!(table.parts_oversize.len(), table.parts.len());
    assert_eq!(table.parts_warning, None);
}

#[test]
fn several_oversize_rows_are_listed_by_name_in_row_order() {
    let mut model = stocked();
    let item = model.stock_items().next().map(|(id, _)| id).unwrap();
    let (slab, _) = board(&mut model, "Slab", v(30.0 * IN, 5.0 * IN, 1.0 * IN));
    model
        .set_made_from(slab, Some(item), &mut ModelEdit::new())
        .unwrap();
    place_root(&mut model, slab, DMat4::IDENTITY);
    let table = cut_list_table(&model, &Scope::Model, inches());
    let names: Vec<&str> = table
        .parts
        .iter()
        .zip(&table.parts_oversize)
        .filter(|(_, f)| **f)
        .map(|(r, _)| r[1].as_str())
        .collect();
    assert_eq!(names.len(), 2, "{:?}", table.parts);
    assert_eq!(
        table.parts_warning,
        Some(format!("Bigger than its stock: {}", names.join(", ")))
    );
}

#[test]
fn the_csv_has_stock_ends_and_a_warning_column() {
    let csv = to_csv(&cut_list_table(&stocked(), &Scope::Model, inches()));
    let first = csv.split("\r\n").next().unwrap();
    assert_eq!(
        first,
        "Qty,Name,Stock,Length (in),Width (in),Thickness (in),Material,Ends,Warning"
    );
    assert!(
        csv.contains(",2x4 SPF,30,3.5,1.5,,45° miter one end,\r\n"),
        "{csv}"
    );
    assert!(
        csv.contains("1,Block,2x4 SPF,30,3,2,,,Bigger than its stock\r\n"),
        "{csv}"
    );
    assert!(csv.contains("1,Rail,,24,2,1,,,\r\n"), "{csv}");
}

#[test]
fn csv_marks_only_the_flagged_rows() {
    let mut table = small_table();
    table.parts.push(
        ["1", "Slab", "2x4 SPF", "30", "5", "1", "", ""]
            .map(String::from)
            .to_vec(),
    );
    table.parts_oversize = vec![false, true];
    let csv = to_csv(&table);
    assert!(csv.contains("45° miter one end,\r\n"), "{csv}");
    assert!(
        csv.contains("1,Slab,2x4 SPF,30,5,1,,,Bigger than its stock\r\n"),
        "{csv}"
    );
}
