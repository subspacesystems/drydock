# m14-end-cuts: a miter and a bevel angle per board end

A woodworker cuts the ends of a board at an angle: a **miter** across the width (a picture
frame corner) or a **bevel** across the thickness, or both (a compound cut). This task gives
each end of a board (`BoardParams`, from `m14-board-kernel`) a miter and a bevel angle, puts
the cuts into the board's geometry, the native file and the cut list. Panels have no end
cuts. Entity Info and the Board tool come in later tasks.

**Design limit (binding, as for boards):** the angles are plain numbers given by the caller,
never expressions or values taken from anywhere else.

## Already on the branch (skeleton)
- `board.rs`: `EndCut { miter, bevel }` (degrees) with `SQUARE`, `new`, `is_square` and
  `Default` (done); `MAX_END_ANGLE` (80) and `END_ANGLE_TOL` (1e-6 degrees) (done);
  `BoardParams::ends: [EndCut; 2]`, square from `BoardParams::new` (done). Stubs
  (`unimplemented!`): `ends_match`, `end_cut_text`, `board_corners`. The doc comments of
  `EndCut` (the sign rule), `BoardParams::length` and `ends`, `board_size` and
  `params_match` are part of this spec.
- `cutlist.rs`: `Part::ends` and `CutRow::ends`. `part` fills in square ends for now; a new
  row already copies its first part's `ends`.
- `format.rs`: the writer's `BoardParams` pattern ignores `ends` for now.
- `docs/format.md` already describes the four angles on the `board` record. Follow it.

## To do

### The cut (`board.rs`)
Axes as before: length along +x, width W along +y, thickness T along +z (W and T are the
board's rip and planed values, or the stock's). End 0 is at x = 0, end 1 at x = length.

For one end with angles `miter` and `bevel` (degrees), with `m = tan(miter)` and
`b = tan(bevel)` (`to_radians().tan()`), the **inset** at a point (y, z) of the
cross-section is

    inset(y, z) = m·y + b·z − min(0, m·W) − min(0, b·T)

It is how far in from the end's long point (along x) the end face is at (y, z); its least
value over the cross-section is 0. So a positive miter makes the end shorter along the back
(y = W), a negative one along the front; a positive bevel shorter along the top (z = T), a
negative one along the bottom. The same rule holds at both ends: equal positive miters at
both ends make a board shorter along its back (a frame side), opposite miters make a
parallelogram.

- `board_corners(size, ends)`: the 8 corners in the box's vertex order: for z = 0 then
  z = T, the corners (end 0, y = 0), (end 1, y = 0), (end 1, y = W), (end 0, y = W). An end 0
  corner at (y, z) has x = inset₀(y, z); an end 1 corner has x = length − inset₁(y, z). With
  square ends the inset is exactly 0, so these are exactly the box's corners (the
  `m14-board-kernel` tests compare them with `==`).
- **Long-point length:** `length` is the board's extent along x: from the farthest point of
  end 0 (x = 0) to the farthest point of end 1 (x = length), whatever the cuts. So
  `board_size` is unchanged by end cuts, the board's vertices span x = 0 to x = length, and
  the cut list size (the bounding box) shows the long-point length.
- `board_size` (board only), after the rip and planed checks, in this order, `BadBoard` when:
  1. any of the four angles is not finite or `|angle| > MAX_END_ANGLE`;
  2. the cuts meet: at any of the four cross-section corners (0, 0), (W, 0), (0, T), (W, T),
     `length − inset₀ − inset₁ <= LINEAR_TOL` (a NaN counts as meeting). These are the
     lengths of the four long edges.
  The stock checks stay first (`MissingStock`, the wrong kind).
- `ends_match(a, b)`: each of the four angles, end by end, `|a − b| <= END_ANGLE_TOL`. Ends
  aren't swapped and signs aren't flipped (a mirrored board is a different board).
  `params_match` for boards adds `ends_match`; panels unchanged.

### The geometry (`insert_box`, `board_definition`)
A board definition's box is built from `board_corners(size, &params.ends)` (a panel's from
square ends): the same 8 vertices, 12 edges and 6 faces in the same order (bottom, top,
front, back, end 1, end 0), each outer loop counter-clockwise from outside, built the same
way. Every face is planar (the bottom and top keep z = 0 and z = T, the front and back
y = 0 and y = W, each end face lies on its cut plane), the solid is convex, and
`solid::check_body` reports it clean with volume

    W·T·(length − (|m₀|·W + |b₀|·T)/2 − (|m₁|·W + |b₁|·T)/2)

End 1's outward normal is along (1, m₁, b₁), end 0's along (−1, m₀, b₀). Make `insert_box`
take the 8 corners instead of `size`.

Nothing else about boards changes: sharing, new values (`set_board_params` repoints the
instance and removes the definition it left), `turn_freeform` (the cut geometry stays, the
values and so the end cuts go), the `SetBoard` record (it checks `board_size`, so bad angles
are `BadBoard`) and undo all work as in `m14-board-kernel`. Boards that differ only in end
cuts get different definitions.

### The cut list (`cutlist.rs`, `board.rs`)
- `Part::ends`: the end cuts of the part's definition's board values
  (`Model::board_params` is `Some(PartParams::Board(_))`); `[EndCut::SQUARE; 2]` for a
  panel, a freeform part or any other part.
- `cut_list`: parts share a row only when their `ends` also match (`ends_match`), so boards
  that differ only in end cuts are different rows even under the same name. The row's
  `ends` are its first part's. Sizes, sorting, oversize and the materials list don't change
  (they use the bounding box, so the long-point length).
- `end_cut_text(ends)`: the text the Cut List window will show.
  - An end's description: `"<a>° miter"` when `|miter| > END_ANGLE_TOL`, `"<b>° bevel"` when
    `|bevel| > END_ANGLE_TOL`, both joined by `", "` (miter first); none when both are
    within the tolerance of 0. An angle is shown as its absolute value formatted with
    `{:.1}`, a trailing `.0` dropped (45 → `45`, 22.5 → `22.5`, 33.333 → `33.3`, 44.96 →
    `45`), then `°` (U+00B0).
  - No end described: `""`. One end: `"<d> one end"`. Both ends with equal descriptions
    (as strings): `"<d> both ends"`. Otherwise `"<d₀> one end; <d₁> other end"`, end 0
    first.
  - The text doesn't say which way a cut leans (a frame side and a parallelogram both read
    `45° miter both ends`); the geometry and the row grouping do.

### Native file (`format.rs`)
Still version 10.
- Writer: a board's record gets ` <miter 0> <bevel 0> <miter 1> <bevel 1>` after the
  planed value only when some angle isn't exactly 0 (`!EndCut::is_square` on either end);
  reals with `f64`'s `Display` and `check_finite`. Square boards are written exactly as
  before.
- Reader: a `board` record has exactly 6 or 10 tokens (else `BadField`); with 10, tokens 6–9
  are the four angles, each `parse_f64` (so `-`, a quoted string, NaN or inf is
  `BadField`); with 6, both ends are square. Bad angles or cuts that meet come back from
  the `SetBoard` as `Rejected(BadBoard)`. Four zero angles read as square ends (and are
  written back without them).

## Tests (on the branch)
- `tests/end_cuts.rs`: defaults, angle limits, cuts that meet (same and opposite miters,
  bevels, compound, rip and planed), the size, matching and equality, `board_corners`, the
  sign rule, clean solids with the analytic volume, the long-point span, end face normals,
  flat faces, separate definitions, new values and undo, refused values changing nothing,
  the `SetBoard` record, freeform, parts and rows, and `end_cut_text`.
- `tests/end_cuts_format.rs`: the angles written and read exactly, square records as
  before, zero angles, malformed and refused records with their lines, a round trip with
  geometry, and a property test for exact round trips.
- `tests/end_cuts_props.rs`: any good cuts (with rip and planed) make a clean solid with
  flat faces, the analytic volume and the long-point span; cuts mirrored across each axis
  (ends swapped, miters negated, bevels negated) make the mirrored board with the same
  volume; cuts that meet are refused and change nothing.
- `tests/board_format.rs`: a 10-token `board` record is no longer malformed (now 9 and 11
  are). `tests/materials_list.rs`, `tests/stock_cutlist.rs`: their `CutRow` literals set
  `ends`.

Run `run-tests -p drydock-kernel --test end_cuts --test end_cuts_format --test end_cuts_props`,
then all of `run-tests -p drydock-kernel`: no other test may change.

## Where to look
- `board.rs`: `EndCut`, `MAX_END_ANGLE`, `END_ANGLE_TOL`, `BoardParams`, the three stubs,
  `params_match`, `Model::board_size`, `insert_box`, `Model::board_definition`, `BOX_FACES`,
  `close`.
- `cutlist.rs`: `Part`, `CutRow`, `part` (the fn building a `Part`), `cut_list`.
- `format.rs`: `to_text` (the `board_params` match after the `madefrom` line), `apply_line`
  (the `"board" | "panel"` arm), `parse_f64`, `parse_optional_real`, `expect_count`,
  `check_finite`.
- `solid.rs`: `check_body`, `SolidReport::is_clean`, `SolidReport::volume`.
- `docs/format.md`: the `board` row, the `board` record rules, writer order item 5.
- Earlier spec: `docs/specs/m14-board-kernel.md` (the box, sharing, records).
