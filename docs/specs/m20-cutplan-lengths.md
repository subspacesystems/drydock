# m20-cutplan-lengths: the cut layout prefers boards of 12 ft or less

The cut layout buys the least total length of board, and on equal totals the fewest boards. So six
92 in studs come out as three 16 ft boards, which are expensive and awkward, instead of six of 8 ft.
Boards of 8, 10 and 12 ft are the ones people want, 14 and 16 ft are acceptable when they save
something, and longer ones are only for parts that need them.

Change the board half of `app/crates/drydock-kernel/src/cutplan.rs` and one paragraph of the guide.
The public API stays as it is: `bought`, `used`, `waste` and `to_buy` are still real lengths.
Sheets, board items with no listed lengths, and which parts are placed (`classify`) don't change.
`TOL` below is `geom::LINEAR_TOL`.

## What a board costs
- Up to 12 ft (3.6576 m, plus `TOL`): its length.
- Longer: its length x 1.1.

Put this in one private function (say `board_cost`) with named constants for 3.6576, 4.8768 and 1.1.
The best layout is the one with the least total cost, then the fewest boards. Compare totals with
`TOL`, as `plan_boards` does now.

## Boards over 16 ft
Split the listed lengths into **short** ones (up to 16 ft, 4.8768 m, plus `TOL`) and **long** ones.
A part **needs** a long board when no short length holds it after the trim (`shortest_length` over
the short ones gives `None`). Then lay out in two steps:

1. **The parts that need long boards, alone,** on the long lengths. Keep the cheapest layout and sort
   its boards longest first. From here on these boards are never made longer, and no other long board
   is bought.
2. **All other parts,** on the short lengths, with the boards of step 1 already open in that order.
   Parts may go in what is left over of them.

Either step may have nothing to do: with no long lengths listed, step 1 has no parts; with only long
ones listed, step 2 has none. Both steps are the same search (below), so write it once: it takes the
open boards, the parts to place and the lengths it may buy.

## The search
Build the same candidate layouts as now, with these changes.

- **First fit** (for each length): the open boards are the first ones tried for each part.
- **Fullest board** (for each length, and any length): first fill each open board in turn with the
  set of parts that leaves the least over, then go on with new boards for the parts still left.
- **Fullest board, any length:** choose the length with the least `board_cost(length) / need`, where
  `need` is the parts' lengths plus the kerfs between them. On a tie, the larger `need`. This
  replaces the smallest share left over, which always favors long boards.

`fullest_search` now takes the length already used on a board instead of its first part. When an
open board is filled, that is the need of all the parts on it.

Finish every candidate before comparing (`finish_boards`):

- **Shorten:** as now, each board takes the shortest length that may be bought and holds its parts.
  An open board from step 1 keeps its length, since no short length holds it.
- **Join** two boards when one board holds the parts of both and costs no more than the two
  together. That one board is the shortest length that may be bought and has the room; if there is
  none, it is one of the two as it is (this is how a part joins a long board's leftover).
- **Split** a board over 12 ft in two when that costs less (by more than 1e-9). Try each length that
  may be bought and holds the board's longest part: fill it with that part plus the set of the
  board's other parts that leaves the least over (`fullest_search`), and put the rest on the shortest
  length that holds them. Take the cheapest pair. Skip a try that leaves no rest.
- Repeat joining and splitting until neither changes anything. Every join or split lowers the cost,
  or keeps it with one board fewer, so this ends.

Everything stays deterministic, and a few thousand parts must still take seconds in a debug build.

## Guide
In `docs/guide/cut-list.md`, section "Cut layout", add to the paragraph that starts "Boards are only
crosscut" how the lengths are chosen, in plain words: boards of 12 ft or less are preferred, 14 and
16 ft ones are used when they save about a tenth or a part needs them, and longer ones only for parts
that fit nothing shorter. The README needs no change.

## Tests
- `tests/cutplan.rs`, section "which board lengths to buy": layouts whose best answer is known by
  hand. The older tests there keep passing.
- `tests/cutplan_props.rs`, `board_plans_keep_the_rules`: on random lists, long boards are only for
  the parts that need them (`check_long_boards`); the cost is no more than first fit's for any short
  length (`first_fit_costs`); and no two boards can be joined (`joinable`) and no board split
  (`splittable`) for less.

`run-tests -p drydock-kernel --test it t_cutplan` runs both files. If a random test fails, proptest
writes a `.proptest-regressions` file: don't commit it.

## Not in scope
Settings for the preferred lengths or the 1.1, prices, sheets, and the Cut layout window.

## Where to look
- `cutplan.rs`: `plan_boards` (the candidates and how they are compared), `finish_boards`,
  `shortest_length`, `board_need`, `first_fit_layout`, `fullest_fixed_layout`, `fullest_any_layout`,
  `fullest_search`, `Search`, `BoardLayout`, `BPart`
- `LINEAR_TOL` in `geom.rs`
- Test helpers in `tests/cutplan_common/mod.rs`: `cost`, `plan_cost`, `check_long_boards`,
  `first_fit_costs`, `joinable`, `splittable`, `lumber`, `stick`, `allow`, `plan_one`
