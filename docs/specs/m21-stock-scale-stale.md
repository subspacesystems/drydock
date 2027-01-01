# Already-scaled parts show their real size; Scale and Flip inside a board ask first

Task `m21-stock-scale-stale` (M22, #93). Builds on `m21-stock-scale-box`.

A board or panel scaled by hand earlier keeps its old values while its instance is stretched:
a leg of 2' 4" scaled to twice its length still reads 2' 4". And Scale or Flip used *inside* a
part (its definition open) changes the shape without the values knowing.

## Kernel: `Model::set_real_board_params` (skeleton in `board_resize.rs`)

As `set_board_params`, then the columns of the instance's transform for the axes marked in
`real` (x, y, z) are set to unit length, keeping their directions (also mirrored ones). Other
columns and the translation stay, so the end at 0 stays where it is. It works when `params` are
the part's own values (only the stretch goes). One `log`; on any error nothing changes and
nothing is appended.

## Entity Info (`board_info.rs`)

A definition axis is *stretched* when `Model::part_size` differs from `Model::board_size` of the
stored values by more than `geom::LINEAR_TOL` on it.

- `BoardForm::load` fills a stretched axis's field with the **real** size: a board's Length (x),
  Rip width (y) and Planed thickness (z), a panel's Length and Width. A field of an axis that
  isn't stretched is filled as now (rip and planed blank when unset). A profiled board's Rip
  width and Planed thickness stay blank and disabled, as now.
- On a commit, a stretched field whose text is still what `load` put there counts as the
  **stored** value: it is not parsed as a new one, not checked (a real width past the stock's
  must not refuse an edit of the length) and its stretch stays.
- A stretched field whose text changed is the new real size. It is read and checked as today,
  and its axis is marked real: the action is `InfoAction::SetBoardReal(instance, params, real)`.
  This applies also when the typed value equals the stored one.
- With no axis marked the action is `InfoAction::SetBoard`, or nothing, as now. So miter,
  bevel and Stock edits keep the scaled size.
- The form reloads when the real size changes although the values don't (a Scale, or undo of
  one, on a selected part).

Existing tests build `BoardForm { .., ..BoardForm::default() }`, so any field you add to
`BoardForm` must be `pub`.

`Editor::set_real_board_params` (skeleton in `stock_ops.rs`) is `set_board_params` through the
new kernel call: same undo labels ("Edit Board", "Edit Panel"), messages and return value.

A stretch of a group that holds the part is not looked at (`part_size` doesn't either).

## Scale and Flip inside a part

When the open body is a parametric board or panel definition:

- **Scale**: a click that would grab a box handle is held instead, and asks the freeform
  question (`HeldAction::Click`). Make Freeform turns the part freeform and replays the click,
  so the handle is grabbed. Cancel changes nothing. A click that grabs no handle, or with
  nothing selected, doesn't ask.
- **Flip**: `Editor::flip` with a selection that it would flip holds `HeldAction::Flip(axis)`,
  returns false, and asks. Make Freeform then flips (two undo steps: "Make Freeform", "Flip").
  With nothing selected it says "Select something to flip" and doesn't ask. While a question
  is waiting, `flip` does nothing.

Scaling or flipping a part from outside it never asks.

## Guide

In `docs/guide/stock.md`, where Entity Info's board fields are described: a part that was
stretched shows its real size, and typing a size there gives that size. In the same place or
with the freeform question: Scale and Flip inside a board or panel ask first, like Push/Pull.

## Done when

The tests in `tests/board_real_size.rs` (kernel) and `tests/scale_stale.rs` (app) pass and the
gates are green.

## Where to look

- `Model::set_board_params`, `Model::part_size`, `Model::board_size`, `Model::set_instance`;
  the helpers `column`, `set_column`, `stretch` in `board_resize.rs`.
- `BoardForm`, `BoardForm::load`, `board_form_params`, `board_rows`, `commit_text`,
  `commit_values`, `params_match` in `board_info.rs`.
- `Editor::set_board_params` (`editor/stock_ops.rs`).
- `Editor::click`, `Editor::held_question`, `Editor::answer_freeform` (`editor.rs`);
  `Editor::click_scale`, `Editor::flip`, `Editor::hovered_handle` (`editor/scale_tool.rs`);
  `HeldAction` (`freeform.rs`).
- Test helpers in `tests/scale_stale.rs`: `board`, `type_into`, `apply`, `World::open`.
