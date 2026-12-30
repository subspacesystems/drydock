# m19-profile-stock: stock items keep an optional cross-section profile

A library's trim (baseboard, casing, quarter round) has a cross-section that is not a
rectangle. A board stock item can now carry it. This task only **keeps** the profile: the
checks, the native file and the Stock form. Drawing it (`m19-profile-board`) and reading it from
a library (`m19-profile-library`) are later tasks; don't start them.

## The field
`StockItem::profile: Option<Vec<DVec2>>` (already in the skeleton, with the constants). Points
are `[x, y]` in meters: `x` across the width (0 to `width`), `y` through the thickness (0 to
`thickness`), `y = 0` the back face. Counter-clockwise, the last point joined to the first.
Points are stored exactly as given (no rounding, clamping or reordering).

Undo (`StockRecord`) and copy/paste matching (`copy.rs`, derived `PartialEq`) already carry the
whole item, so they need no change. Items that differ only in the profile are different items.

## Checks: `stock_items::profile_is_good(points, width, thickness)`
`tol` is `PROFILE_TOLERANCE` (1e-6 m). All of:
1. `MIN_PROFILE_POINTS` (3) to `MAX_PROFILE_POINTS` (128) points, all numbers finite.
2. Every point has `x` in `-tol..=width + tol` and `y` in `-tol..=thickness + tol`.
3. It reaches all four sides: the smallest `x` is `<= tol`, the largest `>= width - tol`; the
   same for `y` and `thickness`.
4. No two neighbouring points (the last and first included) are within `tol` of each other,
   so the first point is not repeated at the end.
5. Simple: two edges that don't share a vertex are never within `tol` of each other (no
   crossing, no touching, no pinch). Two neighbouring edges don't fold back: neither of their
   far ends is within `tol` of the other edge. A point in the middle of a straight run is fine.
6. Counter-clockwise: the signed (shoelace) area is `> 0`.

With at most 128 points, comparing every pair of edges is fine.

`stock_item_is_good` also requires: a `Some` profile only on `StockKind::Board`, and then
`profile_is_good(points, width, item.thickness)`. Update its doc comment. So every path that
adds or changes an item refuses a bad one with `ModelError::BadStockItem`.

## Native file (`format.rs`, `docs/format.md`)
- New record, version 12: `stockprofile <stock id> <x0> <y0> <x1> <y1> ...`.
- `FORMAT_VERSION` becomes 12. The writer says `12` only when some stock item has a profile;
  otherwise the version is chosen as before, so files without profiles don't change.
- The writer puts it after the item's `stockitem` line and its `source stock` line (if any).
  Reals use `f64`'s `Display`, like the other records.
- Reader, in its own function `read_stockprofile`:
  - before version 12: `UnknownRecord`;
  - fewer than 3 pairs, an odd number of coordinates, or a bad or non-finite number: `BadField`;
  - no such stock item: `Rejected(MissingStock)`;
  - the item already has a profile: `BadField`;
  - an item the model refuses (bad profile, more than 128 points, a sheet):
    `Rejected(BadStockItem)`.
  Set it the way `read_source` sets a stock item's source (`StockRecord::SetStock`).
- `docs/format.md`: the title, the record table, the version gating, the validation text,
  "What writers produce" (header rule and order) and the "Versions" list.

## Stock form (`stock_ui.rs`)
`StockForm::profile` is in the skeleton. There is no profile editor.
- `StockForm::edit` copies the item's profile; `item()` puts it into the item (for a board).
- While `form.profile` is `Some`, the Thickness and Width drag values are disabled
  (`ui.add_enabled`; keep their AccessKit labels) and the form shows the line
  `The profile sets the thickness and width.`
- `problem()`: if every other check passes but the profile doesn't fit the form's width and
  thickness, `The profile doesn't fit the width and thickness.` (not reachable by clicking;
  it keeps "`problem` is `None` exactly when `item` is `Some`" true).

## Tests
`drydock-kernel/tests/stock_profile.rs`, `drydock/tests/stock_profile_ui.rs`; updated:
`library_texture.rs` (format version 12), `format_split.rs` (the new reader).
`run-tests -p drydock-kernel --test it t_stock_profile::` and
`run-tests -p drydock --test it t_stock_profile_ui::`.

## Where to look
- `StockItem`, `stock_item_is_good`, `item_checks`, `profile_is_good` (skeleton)
- `to_text` (the version choice and the `stockitem` writer), `apply_line`, `Reader::read_stockitem`,
  `Reader::read_source`, `Reader::check_version`, `FORMAT_VERSION`
- `StockForm`, `StockForm::edit`, `StockForm::problem`, `StockForm::item`, `stock_ui` (the
  `length_row` closure), `length_drag`
- tests: `moulding`, `with_line` in `stock_profile.rs`; `editing`, `field_is_disabled` in
  `stock_profile_ui.rs`
