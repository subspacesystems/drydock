# m23-open-component-axes: the axes inside an open component are the drawn ones

Inside an open component the viewport draws that component's own red, green and blue
(`m4-ui-axes.md`), but hints and locks use the world's axes. In a component turned 30 degrees
about blue, Move with `Right` goes along the world's red while the red axis on screen runs 30
degrees off it. The drawn axes win.

## Behaviour

Inside an open component, red, green and blue mean the component's own X, Y and Z, as drawn.
This holds for:

- On Axis hints and axis-edge crossings;
- arrow locks and a Shift lock on an axis;
- From Point lines and their guide line;
- every tool that infers a point (Line, Move, Board, Panel, Tape and the others).

At the top level nothing changes, and neither does a component that is only moved.

## Where the change is

`Editor::body_axes` returns the world's axes seen from the open body. The probe is in the open
body's coordinates, where the component's own axes are simply `AXES`. So the probe's axes, the
arrow lock (`lock_body`) and the Shift axis lock (`update_shift_lock`) take `AXES`. Removing
`body_axes` and using `AXES` is fine. `dir_to_body` and `dir_to_world` are unchanged, and so is
the kernel: `Probe::axes` is still unit and at right angles, now in every component.

## What follows from it (all intended)

- **Ground:** a point in empty space lands on the component's own red-green plane (through the
  anchor, or through the component's origin), not on a plane level in the world.
- **Perpendicular:** still a right angle as measured in the world (the kernel works it out
  there). With no face to lie in, "level" and "upright" are now relative to the component's
  blue, as drawn.
- **Mirrored component:** an axis is drawn the mirrored way. A lock is a line, so nothing else
  changes.
- **Skewed component** (a turned child of a stretched parent): the drawn axes are not at right
  angles in the world. Hints and locks follow them as drawn.
- **Typed distances** along a lock keep their present meaning: they are in the component's own
  units. Don't convert them.

## Guide

`docs/guide/drawing.md`, "Locking a direction": add one sentence saying that inside an open
component, red, green and blue are the component's own axes, as drawn.

## Tests

- `tests/editor_component_axes.rs` (in `it`): the behaviour above.
- `tests/editor_move_lock.rs`: its two turned-component tests now expect the component's axes.

## Where to look

`Editor::body_axes`, `AXES`, `Editor::lock_body`, `Editor::update_shift_lock`,
`Editor::with_probe`, `Editor::pick_with`, `Editor::material_at` (`editor/paint_tool.rs`),
`overlay::axes`. Test helpers: `World` in `tests/editor_component_axes.rs`, `World::rotated`.
