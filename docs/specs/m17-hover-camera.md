# m17-hover-camera: work the camera out once per pointer move

A speed task. Behaviour does not change: every projected point is **bit for bit** what it is today.

## Problem

`Camera::project` (`drydock-view`) rebuilds the basis and both matrices for every point: about
65 ns in perspective and 135 ns in parallel. Inference and picking call it, through
`Viewport::project`, once per vertex, midpoint and edge, so on a large model one pointer move
spends many milliseconds rebuilding the same matrices.

## What to build

1. `drydock_view::Projector` and `Camera::projector(aspect)` (skeletons are there). The projector
   holds what does not depend on the point: the eye, the forward direction, whether the projection
   is perspective, and `projection_matrix(aspect, None) * view_matrix()` (that product first, then
   times the point, as today, so the bits match). Replace the placeholder field.
2. `Camera::project` is implemented through it, so there is one copy of the formula.
3. `drydock::editor::ScreenProjector` and `Viewport::projector()` (skeletons in `editor.rs`): the
   camera's projector plus the viewport size (with the same 1 by 1 fallback as `Viewport::size`),
   giving pixels, `None` behind a perspective camera or when not finite. `Viewport::project` is
   implemented through it.
4. Loops and closures that project many points build the projector **once per call**, before the
   closure, and capture it: `Editor::infer_with`, `Editor::pick_with`, `Editor::box_select`, the
   paint hover closure (`editor/paint_tool.rs`), the texture grips' point snap
   (`editor/texture_tool.rs`), the scale handles' hover loop (`editor/scale_tool.rs`) and the
   overlay painting closure in `app.rs` (`paint_overlays`). The `&dyn Fn` signatures stay. A
   caller that projects one or two points can keep using `Viewport::project`.
5. The speed example times hover through a real camera (below), and `docs/performance.md` records
   before and after.

No other change: no kernel change, no new caching across pointer moves.

## The speed cases

The example's existing hover cases use a trivial projection that hides the camera's cost. Add four
cases to `infer_timings`, after all the existing ones, in this order:
`infer stacked perspective`, `infer stacked parallel`, `infer placed perspective`,
`infer placed parallel`.

Each is one warm `infer_in` (set up like the existing hover cases: a clone of the model, warmed by
one untimed `infer_in` with the same probe), with a probe whose projection is a real camera:

- camera: target the middle of the middle square of the first stack's top layer (the `Hover::Face`
  point), distance `size.squares` meters, yaw `-PI/2`, pitch `PI/2` (straight down), vertical
  field of view 45 degrees, perspective or parallel; viewport 1920 by 1080 pixels;
- cursor: where the viewport projects the target; origin and direction: `Viewport::ray(cursor)`;
  `parallel` matching the camera; the app's snap radius, world axes, no anchor, lock or centers.

Build the probe in the example (`models.rs` or `cases.rs`); the existing `probe` function and
`Hover` cases stay as they are.

**Before and after:** first write the cases projecting with `view.project(p)` while
`Viewport::project` is still today's code (or run them at the merge base), and note the medians.
Then switch the cases' closure to `view.projector()` (built once, outside the closure), finish the
change and run again: `cargo run --release -p drydock --example speed -- infer` from `app/`. Add a
section `## After `m17-hover-camera`` at the end of `docs/performance.md`, with the date and a
table `| Case | Before (ms) | After (ms) |` with those four rows, and one line saying that these
cases include the camera's projection while the other `infer` cases do not. Record the numbers
you measured, not estimates. The example must keep no `unimplemented!` or `allow(`.

## Acceptance

- `drydock-view/tests/projector.rs`: projector and `Camera::project` match the old formula bit for
  bit, perspective and parallel, including points behind the camera.
- `drydock/tests/viewport_projector.rs`: the same for `Viewport`, including degenerate sizes.
- `drydock/tests/speed_bench.rs`: the four new case names and their rows in `docs/performance.md`.
- All existing tests stay green.

## Where to look

- `Camera::project`, `Camera::projector`, `Projector`, `Camera::projection_matrix`,
  `Camera::view_matrix`, `Camera::basis`, `Camera::eye` (`crates/drydock-view/src/lib.rs`)
- `Viewport`, `Viewport::project`, `Viewport::size`, `Viewport::ray`, `ScreenProjector`,
  `Editor::infer_with`, `Editor::pick_with`, `Editor::box_select` (`crates/drydock/src/editor.rs`)
- `snap_point` (`editor/texture_tool.rs`), `paint_overlays` (`app.rs`)
- `infer_timings`, `measure` (`examples/speed/cases.rs`), `probe` (`examples/speed/models.rs`)
