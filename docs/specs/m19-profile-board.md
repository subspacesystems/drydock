# m19-profile-board: boards of profiled stock extrude the outline

A board stock item can carry a cross-section, `StockItem::profile` (`m19-profile-stock`). Boards
cut from it are now that outline extruded along the length, end cuts included, instead of a box.
Reading profiles from a library, the guide and the README are `m19-profile-library`.

Boards of stock without a profile, and panels, must not change at all: same corners, same ids,
same records.

## The shape (`board.rs`)
The definition's axes stay as they are: length +x, width +y, thickness +z. Profile point
`(x, y)` goes to `y = x`, `z = y`, so the profile's back face (`y = 0`) is at `z = 0`.

With `n` profile points (every point is kept, also one in the middle of a straight run):
- **Corners**, `2n`, `profile_corners(length, profile, ends)` (skeleton): point 0 to n-1 at end
  0, then point 0 to n-1 at end 1. Vertices are inserted in this order.
- **Faces**, `n + 2`, outward: for each `k`, with `j = (k + 1) % n`, the side
  `[k, j, n + j, n + k]`; then end 1, `[n, n + 1, ..., 2n - 1]`; then end 0,
  `[n - 1, ..., 1, 0]`. Edges: `3n`, each shared by two faces.
- **End cuts**: at each profile point `raw = tan(miter)·y + tan(bevel)·z`, and the inset is
  `raw` less the **smallest `raw` over the profile's points** (not over the bounding box's
  corners, which the profile may not reach). End 0's x is the inset, end 1's is
  `length - inset`. So the board always spans exactly x = 0 to `length`, and each end is flat.

`insert_box` already builds shared edges from index loops: make it take any corners and faces,
and use it for both shapes. Leave `board_corners` and its results alone.

## Values
- `board_size` is still (length, stock width, stock thickness).
- For a board of profiled stock, `board_size_for_item` gives `BadBoard` when `rip` or `planed`
  is `Some`, even the stock's own size. The "cuts that meet" check runs over the profile's
  points instead of the four corners: `length` less both insets must be more than `LINEAR_TOL`
  at each.
- `restock_params` sets `rip` and `planed` to `None` when the item has a profile.

## Changing a stock item (`Model::set_stock_item`)
Today it takes any body that isn't 8/12/6 for a reshaped one and turns it freeform, and it only
moves vertices. Change both:
- **Untouched shape**: the counts must be those of the *old* item's shape: `2n`/`3n`/`n + 2`
  with a profile, 8/12/6 without.
- **Same kind of shape** (no profile before and after, or profiles with the same number of
  points): move the vertices as now, so ids and painted faces stay. No geometry records when
  nothing moves (a rename).
- **Another kind** (profile added, removed, or with another number of points; a four-point
  profile and a plain box are different kinds): delete the definition's geometry and its face
  materials, then insert the new shape in the same definition. Instances and guides in the body
  stay. `remove_board_definition` already has this deletion: move it into a helper both use.

All of it stays one edit that undoes exactly, and an error still changes nothing.

## Profiles finer than the model's tolerance (`profile_is_good`)
The model merges points within `geom::LINEAR_TOL` (1e-5 m), but `profile_is_good` allows gaps
down to `PROFILE_TOLERANCE` (1e-6 m). Also require
`geom::polygon_is_simple_2d(points, geom::LINEAR_TOL)`; this replaces the 1e-6 distance in rules
4 and 5 of `docs/specs/m19-profile-stock.md`, whose own code for them may go. The size checks
keep `PROFILE_TOLERANCE`. Update the function's doc comment.

## Entity Info (`board_info.rs`)
When the form's Stock (`form.stock`) has a profile:
- "Rip width" and "Planed thickness" are disabled (`ui.add_enabled_ui`; labels stay), and below
  Planed thickness the panel shows `The profile sets the thickness and width.`
- `board_form_params` ignores the text of both fields and gives `None` for both, so picking
  profiled stock for a ripped board just drops the values. Update its doc comment.

## No change needed
The Board tool, its preview (the 12 edges of the bounding box) and its placement, the cut list
(it measures the geometry, so it shows the bounding size), copy and paste, and the file format
work as they are. The tests check them.

## Docs
`docs/format.md`: in the `board` validation text, a board of a stock item with a profile must
have `-` for rip and planed (else `BadBoard`), and its end cuts are checked along the profile's
points; if the `stockprofile` text gives a smallest distance, it is now 1e-5 m.

## Tests
`drydock-kernel/tests/profile_board.rs`, `drydock/tests/profile_board_ui.rs`:
`run-tests -p drydock-kernel --test it t_profile_board::` and
`run-tests -p drydock --test it t_profile_board_ui::`. The existing `t_board`, `t_board_restock`,
`t_end_cuts`, `t_stock_profile` and `t_board_entity_info` tests must stay green.

## Where to look
- `board.rs`: `profile_corners` (skeleton), `board_corners`, `end_inset`, `BOX_FACES`,
  `insert_box`, `board_size_for_item`, `restock_params`, `Model::board_definition`,
  `Model::remove_board_definition`
- `stock_items.rs`: `Model::set_stock_item` (`is_box`, and the last loop that moves vertices),
  `profile_is_good`
- `geom.rs`: `polygon_is_simple_2d`, `LINEAR_TOL`
- `board_info.rs`: `board_form_params`, `board_rows`, `name_field` (in `helpers.rs`)
- tests: `assert_shape`, `corners`, `item`, `model` in `profile_board.rs`; `info`, `is_disabled`
  in `profile_board_ui.rs`
