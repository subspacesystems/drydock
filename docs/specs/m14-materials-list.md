# m14-materials-list: board feet and sheet counts (kernel)

Implement `materials_list` in `app/crates/drydock-kernel/src/cutlist.rs` (skeleton on main:
`MaterialLine`, `materials_list`). Change only that file. Acceptance tests:
`app/crates/drydock-kernel/tests/materials_list.rs`.

The materials list turns cut list rows (`CutRow`, sizes in meters, `x >= y >= z` = length,
width, thickness) into what to buy. Use the modeled sizes as they are: no nominal sizing, no
waste allowance. Return raw numbers; unit formatting belongs to the UI task.

## Which kind of line a row goes to

- The row's material is `Some(id)` and `model.material(id)` has `stock: Stock::Sheet { size }`:
  a **sheet** row.
- Everything else (`Stock::Board`, `None`, or an id the model doesn't have): a **board** row.

## Board lines

One `MaterialLine::Boards` per distinct `material` value (`None` is one value), over its rows:

- `board_feet` = sum of `quantity x length x width x thickness`, each converted to inches
  (1 in = 0.0254 m), divided by 144. (3/4 x 5.5 x 30 in, 16 of them = 13.75.)
- `length_by_thickness`: sort the rows by thickness; start a group at the first row and add
  the next while its thickness is within `geom::LINEAR_TOL` of the group's first (smallest)
  thickness. Each group gives `(smallest thickness, sum of quantity x length)` in meters;
  ascending.

## Sheet lines

Group sheet rows by material, then by thickness the same way as above. One
`MaterialLine::Sheets` per group, `thickness` being the group's smallest.

- Let the sheet's long side be `max(size.x, size.y)` and its short side the other. A row's part
  **fits** when `length <= long + LINEAR_TOL` and `width <= short + LINEAR_TOL` (the part is
  turned freely). A row that doesn't fit is **oversize**: its `name` goes to `oversize_parts`
  (ascending, no repeats) and it adds nothing to `area` or `sheets`.
- `area` = sum of `length x width x quantity` over the rows that fit (m^2).
- `sheets` = `ceil(area / (size.x * size.y))`, after subtracting `1e-9` from the ratio so an
  exact multiple doesn't round up from float noise; never below 0 (area 0 gives 0).
- This is a minimum: no layout or nesting.

## Order

Board lines first: `None` first, then ascending `MaterialId`. Then sheet lines: ascending
`MaterialId`, then ascending thickness. The result doesn't depend on the order of `rows`.
Empty input gives an empty list.

## Where to look

- `cutlist.rs`: `CutRow`, `cut_list`, `MaterialLine`, `materials_list`.
- `model.rs`: `Material` (field `stock`), `Stock`, `DEFAULT_SHEET_SIZE`, `Model::material`,
  `MaterialId`.
- `geom.rs`: `LINEAR_TOL`.
- Tests: helpers `row`, `add`, `sheet_4x8` in `tests/materials_list.rs`.
