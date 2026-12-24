# m17-sticky-speed: faster drawing into dense geometry

Speed only. `add_edge` and `draw_segments` give exactly the results they give today: the same
chain, the same records in the same order, the same ids, loops, holes, facing and materials.

Paths are in `app/crates/drydock-kernel/src`.

## Why it is slow

Measured on the `speed` example's stack (30 squares a side, 12 layers), one short line:

| Step of `add_edge` | Time |
| --- | --: |
| `build_faces`: which regions lie in which old face | 600 ms |
| `affected_planes` | 5 ms (180 ms for a line across the layer) |
| `faces::arrangement` | 5 ms |
| collecting the old faces of the plane | 6 ms |
| everything else | 4 ms |

`build_faces` calls `region_inside_face` for every face of the plane with every region of the
plane, and each call builds the face's edge set, plane and 2D loops again. `draw_segments` adds
two calls of `validate`, about 100 ms each.

`arrangement` is not the problem. Keep building all regions of the plane; do **not** trace only
the regions around the new edges. Region order, holes and bridges depend on the whole plane.

## What to change

### 1. `faces.rs`: work out a face once

Replace `region_inside_face` with a `pub(crate)` struct that holds a coplanar face ready for
testing, and a method on it that answers the same question:

- It holds the face's id, the face, its plane, its edge set (`face_edges`), the two axes of
  `plane_basis(plane.normal)`, the 2D outer loop, the 2D holes, and the 2D box around the outer
  loop grown by `2 * LINEAR_TOL` on each side.
- The method keeps the rules and comments of `region_inside_face`: the first outline step whose
  edge is not one of the face's decides by its midpoint, tested with tolerance `0.0`; if every
  step is on the face, the direction of the first step decides.
- The midpoint is projected on the **face's** axes, as today, not on the region's plane.
- A midpoint outside the box is not inside the face. Test the box first.

`point_inside_face_tol` stays for its other callers.

### 2. `sticky.rs`: `build_faces`

For each affected plane, after `arrangement`:

1. List the **touched** regions: those with an edge of the chain among their `edges`. If there
   are none, go on to the next plane; neither pass can do anything.
2. Collect the old faces of the plane as the struct from part 1, in id order.
3. Split pass, for each old face in id order: if no touched region is inside it, skip it. Only
   then look for **all** regions inside it, touched or not, and go on as today. The check for
   regions that aren't `simple` and the replacing both use all of them.
4. New-face pass: only over the touched regions, in the same order as today (a stable sort by
   `lowest_edge` of ascending region indices). Two whole-model searches go away:
   - "is there already a face with exactly these edges": look only at the faces that use the
     region's `lowest_edge`.
   - the neighbour that decides the facing: the lowest id among the faces that use an edge of
     the region's **outline** (not of its holes).

   Ask `faces_of_edge` at that moment, not before the pass: faces made earlier in the same
   call count, as today.

### 3. `sticky.rs`: `affected_planes`

Fit each face's plane once, before the loop over the chain's edges. The order in which planes
are pushed stays: per chain edge, first the faces in id order, then the edges at its two ends.

### 4. `faces.rs`: `arrangement`

- `find_bridges` recurses once per vertex, and a drawing with a very long outline overflows the
  stack: the program aborts. Make it a loop with its own stack. The set of bridges stays the same.
- When looking for the outline around a contour, skip outlines whose box (grown as in part 1)
  doesn't contain the contour's first point, before `point_in_polygon_2d`.

### 5. `tools/mod.rs`: `draw_impl`

`validate` runs before and after the edit, to refuse a line that adds a violation. Run it after
the edit only. If it finds nothing, the line is fine. If it finds something, rebuild the
geometry from before the line: clone the body's `Context` and apply the inverse of the edit's
`ModelRecord::Geometry` records, last one first. Validate that, and refuse the line if there is
a violation that wasn't there before, as today.

Don't change `validate` itself, `split_edge`, `erase_edge` or anything public.

## The record

After the work, run the draw group of the `speed` example in a release build on the same machine
as the "Before" table, once on `main`'s kernel and once on yours, so that both have the same
load:

```sh
cargo run --release -p drydock --example speed -- draw
```

In `docs/performance.md`, add a section "After `m17-sticky-speed`" **below** the "Before"
section: the date and one table with the four draw cases and the columns case, before (ms) and
after (ms), medians of these two runs. Leave the "Before" section as it is. Paste real numbers.
A trial of this spec got `add_edge short` from 620 to 22 ms, `add_edge long` from about 1100 to
55 ms and both `draw_segments` cases under 200 ms. If yours is far from that, find out why.

## Tests

- `tests/sticky_speed_props.rs` draws random lines, squares, covered and turned faces with
  `add_edge` and with a frozen copy of today's code, and compares chain, records and geometry.
  It passes today and must stay green after every step.
- `tests/sticky_reference/mod.rs` is that frozen copy. You don't need to read it.
- `tests/sticky_speed.rs` draws into 10,000 squares, among 3,600 separate squares, and on a
  30,000-corner outline with a small stack. Those four fail today: three stop after a minute,
  the last one aborts the test program. All of them together take under 10 seconds in a debug
  build once the work is done. The fifth, about faults that were there before, passes today.
- All existing kernel tests stay green and unchanged.

Suggested order: parts 1 and 2, then run `sticky_speed_props`, `sticky_faces` and
`sticky_faces_props`; then parts 3, 4 and 5 one at a time.

## Where to look

- `Context::add_edge`, `add_edge_inner`, `affected_planes`, `build_faces` (`sticky.rs`)
- `arrangement`, `find_bridges`, `Region`, `region_inside_face`, `point_inside_face_tol`,
  `face_edges`, `face_plane_of`, `region_face`, `step_midpoint`, `face_use_direction` (`faces.rs`)
- `Context::faces_of_edge`, `Context::validate`, `Context::apply`, `Record::inverse`
  (`topology.rs`)
- `plane_basis`, `to_plane_2d`, `point_in_polygon_2d`, `LINEAR_TOL` (`geom.rs`)
- `draw_impl` (`tools/mod.rs`), `ModelEdit`, `ModelRecord::Geometry` (`model.rs`)
- `docs/specs/m1-sticky-faces.md`: the rules that decide order, facing and holes
