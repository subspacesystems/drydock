# m20-cutplan-kernel: lay the cut list's parts out on boards and sheets

Implement `cut_plan`, `StockPlan::waste` and `StockPlan::to_buy` in
`app/crates/drydock-kernel/src/cutplan.rs`. The types and their doc comments are in the skeleton
and are part of this spec: keep them as they are. Only `cutplan.rs` changes; the module is already
declared in `lib.rs`. No new dependency.

The function is pure and deterministic: no clock, no random numbers, no iteration over a hash map.
Lengths are meters; `TOL` below is `geom::LINEAR_TOL`.

## Which parts go where
Take the rows in order. A row of quantity 0 is skipped. Each other row either has all its parts
placed on its own stock item (`row.stock`, looked up in `stock`), or gives one `Unplaced`.
`row.oversize`, `row.ends`, names and materials are not looked at: a part takes its whole size, and
mitered ends are not nested.

A `kerf` or `trim` that is negative or not finite counts as 0.

### A part's extents
`row.size` is sorted (`x >= y >= z`), so which extent is the thickness has to be worked out.
"Equals" is within `TOL`.

- **Sheet:** the thickness is the first of `z`, `y`, `x` that equals the item's thickness, or `z`
  when none does. Of the other two, the larger is the part's length and the smaller its width.
- **Board:** the length is the first of `x`, `y`, `z` for which the other two equal the item's width
  and thickness (the larger with the larger), or `x` when none does. This makes a 2 in block cut
  from a 1.5 x 3.5 take 2 in of board, not 3.5. Of the other two, the larger lies across the wider
  side of the board's section: it is the part's width when the item's width >= its thickness,
  otherwise its thickness.

### Does it fit, and why not
A part fits a space when each extent is at most the space's plus `TOL`. Check in this order:

1. No stock item, or its id isn't in `stock`: `NoStock`.
2. An extent isn't finite: `TooBig`.
3. The part's thickness is over the item's: `TooThick`. Thinner is fine (it gets planed).
4. It fits the trimmed stock in a direction the grain allows: it is placed.
5. It fits the trimmed sheet only in the direction the grain forbids: `AgainstGrain` (sheets only).
6. It fits the untrimmed stock in an allowed direction: `NoRoomAfterTrim`.
7. Otherwise `TooBig`.

- **Trimmed sheet:** `length - 2 * trim` by `width - 2 * trim`.
- **Trimmed board:** the longest listed length less `2 * trim`, by the full width (long edges are not
  trimmed). With no lengths listed, any length fits.
- **Grain on a sheet:** a part's grain runs along its length. `Grain::Length`: the part's length lies
  along the sheet's length (`turned: false`). `Grain::Width`: along the sheet's width
  (`turned: true`). `Grain::None`: either way. An item's sheet `length` may be less than its `width`.
- **Grain on a board** is ignored: parts always lie along the board.

## Rules for every layout
- Parts lie inside the trimmed stock, to within `TOL`. A part exactly as big as the stock fits when
  the trim is 0.
- Two parts are at least `kerf` apart. Kerf is only between parts, never between a part and the
  edge: `n` parts on a board need the sum of their lengths plus `(n - 1) * kerf`.
- Don't let the tolerance add up: compare what a whole board (or a whole free rectangle) needs with
  what it has, plus `TOL` once.
- **Boards** are only crosscut: one part across the width, at `at.y = 0`, even if two would fit side
  by side. The first part starts at `at.x = trim`.
- **Sheets** can be cut apart with straight cuts, each running edge to edge across the piece being
  cut (a guillotine layout).
- No board or sheet is empty. Order: see the doc comments of `CutPlan`, `StockPlan` and `Piece`.

## Boards: buy the least total length
Which lengths to buy has changed since: `m20-cutplan-lengths.md` wins where it differs.

`lengths` may be unsorted and hold repeats. When it is empty, the plan is one board exactly as long
as all the parts, the kerfs and the two trims need.

Otherwise build several layouts and keep the one with the least total length (then the fewest
boards). Sort the parts longest first. In all of them, the first part left always starts the next
board.

- **First fit**, once for each listed length `L`: each part goes on the first open board with room,
  else on a new board of length `L`, or of the shortest listed length that holds it when it doesn't
  fit `L`.
- **Fullest board**, once for each `L` with the same choice of board length: fill one board at a time
  with the first part left plus the set of other parts that leaves the least over. Search depth
  first, longest first, skipping a length just tried at the same level, and stop after a fixed number
  of steps (about 2000) per board.
- **Fullest board, any length:** the same, but try every listed length that holds the first part
  and keep the board with the smallest share left over.

Finish every layout the same way before comparing: give each board the shortest listed length that
holds its parts, then, while two boards' parts fit on one listed length no longer than the two
together, join them.

The tests require a total no greater than first fit gives for any single `L` (with the shortest
lengths chosen afterwards), no joinable pair left, and some layouts where only the fullest-board
search finds the best answer.

## Sheets: use the fewest sheets
Build several layouts and keep the first with the fewest sheets.

- **Shelves**, always. Each part lies as the grain says; with `Grain::None`, straight if that fits
  the trimmed sheet, else turned. Sort by extent along `y`, then along `x`, largest first. Each part
  goes on the first shelf (over all sheets, in the order they were made) with room along `x` that is
  at least as high as the part; else it starts a new shelf, as high as the part, above the last shelf
  of the first sheet with room; else on a new sheet. The tests require that no plan needs more sheets
  than this.
- **Free rectangles**, in many variants. Each sheet starts as one free rectangle. Put each part in
  the lower corner of the best free rectangle over all open sheets, or on a new sheet if none has
  room. Then split what is left of that rectangle, less the kerf, into two with one edge-to-edge
  cut. Never merge free rectangles: that is what keeps the layout guillotine. Vary:
  - the order of the parts: by area, longer side, shorter side, and sum of sides;
  - which rectangle is best: least area left, least shorter leftover, least longer leftover;
  - the split: always along `x`, always along `y`, by the shorter leftover, by the longer;
  - for `Grain::None`, the direction: whichever scores best, only straight, only turned (when a part
    fits both ways). The tests need all three.

**Keep it fast.** Stop early when the count reaches the least possible (parts' area over the trimmed
sheet's area, rounded up). Limit the total work by counting steps, not time: for example 20 million
part-against-rectangle checks for one stock item, after which the best layout so far is the answer.
A few hundred different parts should take well under a second in a debug build, a few thousand a few
seconds.

## Tests
- `tests/cutplan.rs`: layouts whose best answer is known by hand, the reasons, two loose time limits.
- `tests/cutplan_props.rs`: random lists keep every rule above.
- `tests/cutplan_common/mod.rs`: `check` tests the rules; `first_fit_total` and `shelf_count` are the
  two simple layouts.

`run-tests -p drydock-kernel --test it t_cutplan` runs both files.

## Not in scope
Any window or file output, offcuts already on hand, prices, ripping several parts from one board's
width, and unfolding or nesting shapes that aren't rectangles.

## Where to look
- `cutplan.rs`: `Settings`, `CutPlan`, `StockPlan`, `Piece`, `Placed`, `Unplaced`, `Reason`,
  `cut_plan`
- `CutRow` and `oversize` in `cutlist.rs` (its size convention; don't call `oversize`, it ignores the
  grain and the trim)
- `StockItem`, `StockKind`, `Grain`, `StockId` in `stock_items.rs`; `LINEAR_TOL` in `geom.rs`
- Test helpers in `tests/cutplan_common/mod.rs`: `extents`, `expected_reason`, `check`,
  `check_stock_plan`, `separable`, `first_fit_total`, `joinable`, `shelf_count`
