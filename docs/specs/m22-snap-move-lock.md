# m22-snap-move-lock: Shift and the arrow keys lock the direction in Move

M23. App only (`app/crates/drydock`). Replaces "no Shift or arrow locks" and "Arrow keys:
nothing for Move" in `m3-app-move.md`.

Move's inference takes a direction lock the same way Line's does. The anchor is the Move
tool's From point (`translate.from()`). The kernel already does the rest: points, edges and
faces are brought onto the locked line, and the hint is `Snap::Along` when nothing else
applies. No kernel change, no new label code: the `Locked: ` label and the guide line follow
`Editor::lock()` and the hint already.

## Behaviour

- **Arrow keys** (`EditKey::Lock(i)`) set and release the arrow lock with Move as they do with
  Line: 0 red, 1 green, 2 blue; the same key again releases it. Allowed before the From point
  too (it has no effect on the point until there is one).
- **Shift**, on hover (`pointer_move` with Move active): as for Line. While held, with a From
  point and a previous hint away from it, hold that hint's axis, or else the direction from the
  From point to the hint. Released with the key.
- An arrow lock wins over Shift.
- Move's inference (`infer_move_at`) passes the lock. A click and a typed distance therefore
  follow it: the typed value goes along the locked direction, toward the locked point under
  the cursor; negative goes the other way.
- **Release.** Both locks are released when Move accepts a step, as Line releases them after
  each accepted click: the first click, the second click, a typed distance, and in copy mode
  both the clicked and the typed copy (those paths return early in `move_tool.rs`). A refused
  input (a distance that doesn't parse, nothing to pick) keeps them. Cancel already releases
  them.
- Paste and placing a component also call `infer_move_at`. Their behaviour must not change.
  They run with the Select tool, where no lock can be set and `set_tool` has cleared any.

## Locked axes inside a component

`hint.axis` names one of `body_axes()` (the world's axes seen from the open body), but an
arrow lock (`lock_body`) and a Shift axis lock (`update_shift_lock`) take `AXES[i]`, the open
body's own axis. In a turned component, Right then locks a direction that is not red. Use
`body_axes()[i]` in both places. This fixes Line and Board too.

## Guide

- `docs/guide/drawing.md`, "Locking a direction": say that Move locks the same way (arrows,
  Shift, from the point you picked the object up by), and that a typed distance then goes along
  the locked direction.
- `docs/guide/shortcuts.md`, "Modifier keys": Move's line also names arrow keys and `Shift`.

## Tests

- `tests/editor_move_lock.rs` (in `it`): the editor behaviour above, and the turned component.
- `tests/move_lock_x11.rs` (its own program, already in `Cargo.toml` and the window group of
  `.config/nextest.toml`): the real window, right arrow during a Move.

## Where to look

`Editor::infer_move_at`, `Editor::infer_with`, `Editor::update_shift_lock`, `Editor::lock_body`,
`Editor::inference_anchor`, `Editor::body_axes`, `Editor::pointer_move` (the `Tool::Move` arm
and how the `Tool::Board` arm calls `update_shift_lock`), `Editor::key` (`EditKey::Lock`),
`Editor::move_move`, `Editor::click_move`, `Editor::enter_move`, `MoveTool::from`.
Tests: `World::new`, `World::rotated`, `World::start` in `tests/editor_move_lock.rs`; Line's
lock tests `shift_locks_an_off_axis_direction` and `arrow_lock_wins_over_shift` in
`tests/editor.rs`.
