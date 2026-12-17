# m14-sweep-mitre-volume: side faces merge across a sweep joint only when truly coplanar

CI run 50082705863 (windows job, `-p drydock-kernel --test sweep_face_props`) failed
`a_centred_profile_sweeps_area_times_length`: a 0.1 x 0.1 square centred on the start of an open
path, square to its first segment, must sweep to a clean solid of volume 0.01 x path length
(within 1e-9). Random seeds rarely hit it; the shrunk input is a turn of about 110 degrees
followed by one of about 5 degrees.

## Cause

`merge_sides` in `crates/drydock-kernel/src/sweepface.rs` merges two side faces across a joint
when `faces::same_plane` says they share a plane. That check allows a normal difference of
1 - 1e-9 in the dot product and an offset of `LINEAR_TOL` (1e-5), so two sides that are only
*nearly* coplanar (a profile edge carried almost, but not exactly, parallel to the turn's plane)
get merged. The merged face is not flat (its points are up to ~4e-6 off its plane), so the
solid's volume is off by ~2e-7. At other near-coplanar angles the merge leaves the solid with
12 open edges instead.

Side faces of a sweep are built from exact geometry, so two of them are either coplanar up to
rounding or not coplanar at all. A loose tolerance only does harm here.

## Change (only `crates/drydock-kernel/src/sweepface.rs`)

1. In `merge_sides`, two side faces merge across a candidate edge only when, in addition to
   the existing conditions (the edge exists, exactly two faces use it, both are this sweep's
   sides, they front the same way), **every point of every loop of both faces lies within
   `1e-9 x max(1, largest absolute coordinate among those points)` of one common plane**
   (for example `geom::fit_plane` of all their points). Put that test in a small private
   helper.
2. Do not change `faces::same_plane`, `LINEAR_TOL` or anything else outside `sweepface.rs`:
   other code relies on them. You may keep `faces::same_plane` as a quick first check before
   the strict one.
3. Everything else stays as `docs/specs/m9-sweep-face.md` says (candidates in ascending id
   order, `Context::erase_edge` merges, unused candidates erased afterwards, `sides`
   ascending, one undo step). Merges that already happen on truly coplanar sides (the top of
   an L, top and bottom of a flat ring, straight joints, collinear profile edges) must still
   happen.

If you find a second cause on the way (for example the open edges come from something other
than the merge), fix it in `sweepface.rs` too and say so in the commit message.

## Tests

New, frozen: `app/crates/drydock-kernel/tests/sweep_face_mitre.rs`. Its `check` helper sweeps
the centred square and asserts valid topology, every face flat within 1e-9, a clean solid
(`SolidReport::is_clean`, no open edges) of volume 0.01 x length within 1e-9, one undo step,
and the same faces along the reversed path.

- `a_sharp_turn_then_a_small_one_closes_with_area_times_length`: the exact CI input; all 12
  sides stay (no two are coplanar). Fails today (a 6-sided non-flat side).
- `the_sharp_turn_closes_wherever_the_path_is_and_however_the_square_is_turned`: the same path
  at other positions and spins.
- `sharp_turns_up_to_120_degrees_close_with_area_times_length`: turns of 90-119 degrees then a
  small out-of-plane turn.
- `sides_merge_across_a_joint_only_when_truly_coplanar`: a flat L; with the square's edges
  along and across the turn plane the top and bottom merge (6 sides); turned by 1e-4 .. 1e-7
  radians about the path they stay apart (8 sides). Fails today (12 open edges at 1e-5).

All existing sweep tests must still pass unchanged (`sweep_face`, `sweep_face_props`,
`sweep_curves`, `sweep_curves_props`, `sweep_path`, `sweep_path_props`). Do not loosen any
property's tolerance or its 120-degree turn bound. Run the property hard before you finish:
`PROPTEST_CASES=30000 PROPTEST_MAX_GLOBAL_REJECTS=1000000 cargo test -p drydock-kernel --test sweep_face_props`
(it failed two runs in three before the fix).

## Where to look

- `merge_sides`, `build_sides`, `build_open`, `build_closed` in `crates/drydock-kernel/src/sweepface.rs`
- `faces::same_plane` and `faces::face_plane_of` in `crates/drydock-kernel/src/faces.rs`;
  `geom::fit_plane`, `geom::Plane`, `geom::LINEAR_TOL` in `crates/drydock-kernel/src/geom.rs`
- `Context::loop_points`, `Context::face`, `Context::faces_of_edge`, `Context::erase_edge`
  (topology)
- Test helpers: `sweep`, `path`, `reversed`, `rect_points`, `basis`, `face_loops`,
  `same_faces`, `solid` in `tests/sweep_face_common/mod.rs`; `mesh`, `ctx`, `v` in
  `tests/pushpull_common/mod.rs`; `SolidReport` (`is_clean`, `volume`) in `solid.rs`
