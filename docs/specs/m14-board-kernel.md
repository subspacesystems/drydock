# m14-board-kernel: boards and panels in the kernel

A woodworker draws a board by picking a stock item and a length; a panel by picking a sheet
stock item and a rectangle. This task gives the kernel those parts: a **board or panel
definition** is a component definition whose box is made from a fixed set of values, and
whose "made from" stock item is the values' item. Boards with identical values share one
definition, so the cut list counts them. Giving an instance new values points it at the
matching definition (made when there is none), as one undo step. Tools that reshape a board
(Push/Pull and the like, in later app tasks) first **turn it freeform**: it keeps its stock
and drops its values. The values are saved in the native file (version 10, no new version
number).

Later tasks add a miter and a bevel angle per board end (`m14-end-cuts`), the Board and Panel
tools and Entity Info. Keep the code ready for more board fields: they go into `BoardParams`,
`params_match`, the box and the `board` record.

**Design limit (binding):** every value is a number or a stock item reference given by the
caller. No value is an expression, refers to another definition's or the parent's values, or
comes from a user-defined list. Don't add variables, formulas or options of any kind. Never
call these parts "dynamic components" anywhere (code, docs, messages).

## Already on the branch (skeleton)
- `board.rs` (new module `drydock_kernel::board`): `BoardParams` (`#[non_exhaustive]`, with
  `new`), `PanelParams` (with `new`), `PartParams::{Board, Panel}` with `stock()` and the two
  `From`s (done). Stubs (`unimplemented!`): `params_match`, and on `Model`: `board_params`,
  `board_definitions`, `board_size`, `find_board_definition`, `board_definition`,
  `add_board`, `set_board_params`, `turn_freeform`, `apply_board_record`. `is_parametric`
  is done. Their doc comments and the module comment (axes) are part of this spec. Remove the
  `#[allow(unreachable_code)]` in `board_definitions` when you fill it in.
- `stock_items.rs`: `StockRecord::SetBoard { definition, from, to }` with its `inverse`
  (done); the `boards` map in `StockItems`, compared by its `PartialEq`; crate-private
  `boards()` / `boards_mut()` (drop their `#[allow(dead_code)]` once used);
  `apply_stock_record` sends `SetBoard` to `apply_board_record`.
- `model.rs`: new `ModelError`s `BadBoard`, `NotBoard(id)`, `DefinitionIsBoard(id)`; the doc
  comments of `StockInUse` and `DefinitionHasMeta` already say what this task adds.
- `docs/format.md` already describes the `board` and `panel` records, their rules and where
  the writer puts them. Follow it.

## To do

### Values (`board.rs`)
- `board_size(params)`: in this order: the stock item exists (`MissingStock(id)`); the item is
  the right kind, `StockKind::Board` for `PartParams::Board` and `StockKind::Sheet` for
  `PartParams::Panel` (`BadBoard`); then every rule below (`BadBoard`). Returns (length,
  width, thickness).
  - Board: `length` finite and > 0 (no upper limit; the cut list flags a board longer than
    its stock). `rip`, when set: finite, > 0, at most the item's width + `geom::LINEAR_TOL`.
    `planed`, when set: finite, > 0, at most the item's thickness + `LINEAR_TOL`. Size:
    (`length`, `rip` or the item's width, `planed` or the item's thickness), the set values
    as given.
  - Panel: `length` finite, > 0 and at most the sheet's `length` + `LINEAR_TOL`; `width`
    finite, > 0 and at most the sheet's `width` + `LINEAR_TOL` (never swapped to make it fit).
    Size: (`length`, `width`, the item's thickness).
- `params_match(a, b)`: the same variant and the same stock id; `length` (and a panel's
  `width`) within `LINEAR_TOL` (`|a - b| <= LINEAR_TOL`); `rip` and `planed` each `None` on
  both sides, or set on both and within `LINEAR_TOL`. (`rip: Some(stock width)` and `None`
  don't match.)
- Reads: `board_params`, `board_definitions` (ascending definition id) and
  `find_board_definition` (the lowest id among `board_definitions` that matches; values are
  not checked against the stock).

### The box
A board or panel definition's body holds exactly one box from the origin to `size =
board_size(params)`: length along +x, width along +y, thickness along +z.
- 8 vertices, in this order: (0,0,0), (L,0,0), (L,W,0), (0,W,0), then the same four at z = T.
- 6 faces, in this order: bottom (z = 0), top (z = T), front (y = 0), back (y = W), end 1
  (x = L), end 0 (x = 0). Each face's outer loop runs counter-clockwise seen from outside, so
  every front side faces out: `solid::check_body` reports it clean with volume L·W·T.
- 12 edges, each shared by two faces (insert each once, as a face first needs it).
Build it with the plain `Context` primitives (`insert_vertex`, `insert_edge`, `insert_face`)
inside `Model::edit_geometry`, in a fresh body; no sticky geometry.

### Model operations (`board.rs`)
Each appends its records to `log` and applies them. On any error nothing changes and nothing
is appended (undo what was applied, as `component.rs` does with `rollback`).
- `board_definition(params, log)`: `board_size` first (its errors). When
  `find_board_definition` finds one, return it and append nothing. Otherwise, in this order:
  `add_definition` with `DefinitionInfo { name: unique_definition_name(model, <stock item's
  name>, false), group: false }`; the box's geometry records; `set_made_from(new, Some(stock))`
  (one `SetMadeFrom`); one `SetBoard { from: None, to: Some(params) }` with the values exactly
  as given.
- `add_board(body, params, transform, log)`: `MissingBody(body)` first, then `board_size`'s
  errors; then `board_definition`, then one `add_instance` of it in `body` with this
  `transform`, an empty name and no material. If the instance is refused (`Cycle`: a board
  placed inside its own definition), a definition made for it goes too.
- `set_board_params(instance, params, log)`: in this order: the instance exists in some body
  (`UnknownInstance(id)`); its definition has values (`NotBoard(definition)`); `board_size`'s
  errors. Then `board_definition(params)`. When that is the instance's definition, nothing is
  appended. Otherwise one `set_instance` that changes only `definition` (transform, name and
  material stay; the instance id, and so its tag, stays). A values change may switch a board
  to a panel or back.
  Then the definition it left: when no instance of it is left anywhere
  (`Model::instances_of` is empty) and its body has no instances and no guides, remove it:
  delete its curves, faces, edges and vertices (each ascending id) in one `edit_geometry`;
  reset each face material entry it still has to `FaceMaterials::default()`
  (`set_face_materials`, ascending face id); then `Model::remove_definition` (which clears
  its source, attributes, values and "made from", below). Otherwise it stays as it is.
- `turn_freeform(definition, log)`: `MissingDefinition` first. `Ok(false)` and nothing
  appended when it has no values; else one `SetBoard { from: Some(values), to: None }` and
  `Ok(true)`. Geometry, name and "made from" stay.

### The `SetBoard` record (`apply_board_record`)
On any error nothing changes. Checks in this order:
1. the definition exists (`MissingDefinition`);
2. `to`, when `Some`: `board_size(to)`'s errors; then the definition is made from
   `to.stock()` (`made_from(definition) == Some(to.stock())`), else `BadBoard`;
3. the stored values equal `from` (`None` when there are none), else `Mismatch`.
Then store `to`, or remove the entry for `None`. The record doesn't look at the body's
geometry. `Model::apply` already bumps the revision for stock records.

### What values change elsewhere (`stock_items.rs`, `model.rs`)
- `SetMadeFrom` record: after its existing checks (missing definition, missing stock,
  mismatch), refused with `DefinitionIsBoard(definition)` when the definition has values and
  `to` isn't `Some(values' stock)`. So `set_made_from` on a board fails the same way (nothing
  appended), and setting the same item again stays a no-op.
- `SetStock` record: after its existing checks, refused with `StockInUse(id)` when some
  definition with values is made from `id` and the item's kind or a size changes: the
  thickness, a board's width, a sheet's length or width. The name, nominal, grain, material,
  source and a board's listed lengths may change. (Following size changes into the boards is
  a later task.)
- `Model::remove_stock_item`: for each definition made from the item (ascending id): first
  `turn_freeform` (when it has values), then the `SetMadeFrom { to: None }`; then the
  `RemoveStock`.
- `ModelRecord::RemoveDefinition`: also refused with `DefinitionHasMeta(id)` while the
  definition has values. `Model::remove_definition`: after the source and the attributes,
  `turn_freeform`, then clear "made from", then remove; a failed removal undoes the clearing
  as today.
- Copies: a copy of a board instance inside the same model already reuses its definition (it
  stays a board). Copies that make a new definition don't carry the values in this task.
- The cut list needs no change: a board's part is its definition's box, made from its stock.

### Native file (`format.rs`)
No new version number: the records are part of version 10 (a model with a board already
writes 10, since it has a stock item).
- Writer (`to_text`): right after a definition's `madefrom` line,
  `board <id> <stock> <length> <rip> <planed>` or `panel <id> <stock> <length> <width>` when
  it has values. Reals with `f64`'s `Display` and `check_finite`; an unset rip or planed
  value is `-`.
- Reader (`apply_line`): new `"board"` and `"panel"` arms, `UnknownRecord` in versions 1 to 9,
  anywhere before `end`. Exactly 6 tokens (`board`) or 5 (`panel`); ids `parse_u64`; reals
  `parse_f64`; a board's rip and planed tokens the bare word `-` or `parse_f64`; anything
  else `BadField`. A missing definition is `Rejected(MissingDefinition(id))`; a definition
  that already has values is `BadField`; then apply a `SetBoard` from `None`, so the other
  refusals come back as `Rejected(MissingStock(id))` or `Rejected(BadBoard)`.

## Tests (on the branch)
- `tests/board.rs`: values and sizes, matching, the box (corners, face order and normals,
  clean solid), names, sharing, `board_definition`, `add_board` (errors, cycle, undo),
  `set_board_params` (repointing, what stays, sharing, removing the definition it left, what
  keeps it, inside other definitions, board to panel, errors, undo), `turn_freeform`, the
  `SetBoard` record, "made from" of a board, stock item size changes and removal, definition
  removal, copies and the cut list.
- `tests/board_format.rs`: the records written and read exactly, a full round trip with
  geometry, older versions, malformed and refused records with their lines, and a property
  test for exact round trips.
- `tests/board_props.rs`: any sequence of adds, value changes, freeform and instance removals
  keeps every board's box equal to its values, never leaves two board definitions whose
  values match, and undoes and redoes exactly.

Run `run-tests -p drydock-kernel --test board --test board_format --test board_props`, then
all of `run-tests -p drydock-kernel`: no other test may change.

## Where to look
- `board.rs`: everything in it (types, stubs, doc comments, the axes in the module comment).
- `stock_items.rs`: `StockRecord`, `StockItems`, `StockItems::boards` / `boards_mut`,
  `apply_stock_record` (the `SetStock` and `SetMadeFrom` arms), `Model::remove_stock_item`,
  `Model::set_made_from`, `Model::stock_item`, `StockKind`.
- `model.rs`: `ModelError`, `ModelRecord`, `Model::apply`, `Model::apply_edit`,
  `Model::add_definition`, `Model::edit_geometry`, `Model::add_instance`,
  `Model::set_instance`, `Model::set_face_materials`, `Model::remove_definition`,
  `Model::instances_of`, `Model::instance_location`, `Body::face_material_entries`,
  `Body::guides`, and the `RemoveDefinition` arm of `apply_record`.
- `component.rs`: `unique_definition_name`, and `rollback` for undoing a failed operation.
- `topology.rs`: `Context::insert_vertex`, `insert_edge`, `insert_face`, `delete_face`,
  `delete_edge`, `delete_vertex`, `delete_curve`; `Face`, `Loop`, `EdgeUse::forward` /
  `backward`.
- `solid.rs`: `check_body` (what "clean" means).
- `format.rs`: `to_text` (the `definition` loop with its `madefrom` line), `check_finite`,
  `apply_line` (the `"madefrom"` arm), `expect_count`, `bare`, `parse_u64`, `parse_f64`,
  `rejected`.
- `docs/format.md`: the `board` and `panel` rows, their rules, writer order item 5.
- Test helpers: `tests/cutlist_common/mod.rs` (`box_in` builds the same box the same way),
  `tests/stock_items.rs` (`refused`).
