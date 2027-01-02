# m23-clearance-freeform: Grow and Shrink by Clearance ask about boards and panels

## Bug

Make > Grow by Clearance or Shrink by Clearance on a board or panel changes its shape but
leaves its stored values. Entity Info and the Cut List keep the old size, and a later resize
undoes the clearance. Like the other shape tools, these two must ask to make the part
freeform first (`docs/specs/m14-board-entity-info.md`, "Freeform").

## When it asks

`Editor::offset_instances` asks when at least one selected instance of the open body has a
parametric definition (`Model::is_parametric`) **and** a uniform world scale
(`uniform_scale(outer * transform)`, as today). A stretched part is refused with
`UNEVEN_SCALE` anyway, so it is no reason to ask. Boards nested inside a selected group are
not changed by the offset, so they are no reason either.

The existing errors (no selection, bad clearance, path) come first and are unchanged.

When it asks, it changes nothing, pushes no undo step, clears the editor's message, holds a
question and returns `Ok` with `changed: 0` and no `refused`. With no such part it behaves
exactly as today.

## The question

`FreeformQuestion` (the field `several` and the enum `Several` are already in the skeleton):

- `definition` and `panel` describe the first such instance, in selection order.
- `several` is `None` when there is exactly one such **instance**. With two or more (two
  copies of one definition count as two) it is `Boards`, `Panels` or `Parts` (both kinds).
- The held action is a new `HeldAction` variant carrying the direction and the clearance.

`freeform_message` with `several: None` is unchanged. Otherwise:
"Make these boards freeform? They keep their stock but lose their parameters." ("panels",
"parts"). The dialog, its title and its buttons are unchanged.

## The answer (`Editor::answer_freeform`)

- **Cancel:** nothing changes at all, ordinary parts in the same selection included. No undo
  step, no outcome. Returns `false`.
- **Make Freeform:** offsets the whole selection as `offset_instances` does today, and turns
  freeform (`Model::turn_freeform`) every parametric definition **whose offset succeeded**,
  all in the same `ModelEdit`. So there is exactly one undo step, labelled "Grow by
  Clearance" or "Shrink by Clearance" (no separate "Make Freeform" step). A definition the
  offset refuses (for example a shrink that would close a gap) keeps its parameters. Returns
  whether the model changed (`changed > 0`).

This action must be handled before the generic `turn_freeform` step in `answer_freeform`,
which turns only `question.definition` and pushes its own undo step.

## The status note

Today `app.rs` (`Effect::OffsetByClearance`) puts `outcome.message()` in `repair_note`.

- When a question is pending after the call, set no note.
- `Editor::take_offset_outcome` (stub in the skeleton) returns, once, the outcome of the
  confirmed offset (also when every part was refused), and `None` after a cancel, when
  nothing was asked, or for a call that ran without asking.
- `App::freeform_window` (`app/windows.rs`), after answering, takes it and sets
  `repair_note` the same way `Effect::OffsetByClearance` does (message, selection, undo
  state). It still refreshes the document when the model changed.

The `app.rs` and `windows.rs` wiring has no automated test; the reviewer reads it.

## Guide

- `docs/guide/stock.md`, the freeform paragraph in the board section: say that Make > Grow
  by Clearance and Shrink by Clearance ask too, when a selected part is a board or panel,
  once for the whole selection, and that Cancel changes nothing.
- `docs/guide/printing.md`, "Fit check and clearance": one sentence saying a board or panel
  must be made freeform first and that Drydock asks.

## Tests

`tests/clearance_freeform.rs` (a module of `tests/it.rs`).

## Where to look

- `Editor::offset_instances` (`editor/component_ops.rs`), `uniform_scale`,
  `selected_instances`, `OffsetOutcome` (`clearance_offset.rs`)
- `Editor::answer_freeform`, `Editor::take_offset_outcome`, `Editor::freeform_question`
  (`editor.rs`); the `freeform` field of `Editor`
- `FreeformQuestion`, `Several`, `HeldAction`, `HeldFreeform`, `freeform_message`
  (`freeform.rs`)
- `Model::is_parametric`, `Model::board_params`, `Model::turn_freeform`, `PartParams`
- `App::freeform_window` (`app/windows.rs`), `Effect::OffsetByClearance` (`app.rs`)
- Test helper: `World` in `tests/clearance_freeform.rs`
