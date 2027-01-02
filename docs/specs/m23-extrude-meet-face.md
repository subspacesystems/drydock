# Kernel: an extrude that ends on a facing surface joins it (M23)

Replaces rule 2 of `m3-pushpull-merge.md` and extends its rule 1. The rest of that spec and of
`m3-pushpull.md` holds. The signatures of `push_pull` and `push_pull_into`, and the public types,
stay.

Today the cap joins the surface it lands on only when it is strictly inside one face there. So a
door header pulled from one jamb to the other is refused at exactly the opening's width: the
extrude inserts new vertices and edges where the other jamb already has some.

## What it does

The cap **lands** when a face of the body lies in the cap's plane (`faces::same_plane`), fronts
the opposite way, and its interior overlaps the cap's. Then:

- Where the cap and such faces overlap, both go.
- The rest of each of those faces stays, as one face per region, all with its materials (front,
  back and maps). One of them keeps its id. A face with nothing left goes.
- The part of the cap beyond them stays, one face per region, with the cap's materials.
- Existing vertices and edges are used where the extrude meets them, and edges are split where
  the two outlines cross or touch.
- The sides then merge with the walls they continue, at both ends, so no seam is left.
- An edge that bordered a face before and borders none now goes, with a vertex left bare. Example:
  the line between two facing faces that both went. Loose edges that had no face stay.
- Vertices where two collinear edges meet stay (as in `m1-sticky-edges.md`).

`PushPulled::cap` is the first part of the cap that stays; if none, the lowest id among what is
left of the faces it met; if nothing is left there either, `sides[0]`. `sides` has one entry per
loop use, as before; an entry whose side merged is the face now holding it, also when that face
merged again later. Every id returned exists.

## When it doesn't apply

The push then does exactly what it does today, with the same result or the same refusal:

- the cap overlaps no facing face (short of it, past it, or only beside it);
- a region that would stay touches itself at a corner (`Region::simple` is false);
- the face is pushed inward (`distance < 0` and it isn't isolated) and part of the cap is left
  over;
- the face would slide and `distance < 0` (a box's top pushed onto its bottom).

A slide with `distance > 0` that lands is done as an extrude instead, so a whole jamb, or one box
pulled up to another, joins too. If it doesn't land, it slides as before.

Once it has joined, the usual checks run on the result (new `validate` violations, then new
`face_overlaps`), and a failure refuses the push. Sides that end up on top of a wall facing the
other way are still refused (`Overlap`); that is the next task, so leave
`pushing_the_rectangle_in_stays_refused` alone.

## How

A way that passes all the tests:

1. **`sticky.rs`:** split `add_edge_inner` in two: a `pub(crate) fn add_chain` with everything up
   to the finished `EdgeChain`, and the `build_faces` call, which stays in `add_edge`. `add_edge`
   behaves as before. The extrude must use `add_chain`: `add_edge` would make faces of its own in
   every plane it touches. Make `replace_face` and `rollback_to` `pub(crate)`.
2. **Try it first:** if some face fronting the other way lies in the landing plane (and the push
   isn't a slide with `distance < 0`), build the extrude *welded* into a `ModelEdit` of its own.
   If the cap turns out not to join, roll that edit back and go on with today's code. Put the
   extrude in a function that takes `weld: bool`, rather than having two copies.
3. **Welded build:** every riser (old vertex to new) and every cap edge is an `add_chain`
   instead of an `insert_edge`. It may return several edges, some running backwards, and its last
   vertex may be an existing one; always take the edges' direction from the chain. Side loops and
   cap loops are made of these chains. Carry the curves as now, with the chain's top vertices.
4. **Join:** don't insert the cap. Make its `Face` value and a `PreparedFace` of it, and one of
   each face in the plane that fronts the other way. For each region of
   `faces::arrangement(ctx, &canonical_plane)`, `region_inside` tells whether it is in the cap, in
   one of those faces, or both. That gives the lists above. Build the faces with
   `faces::region_face`, with `flip` from the front each must have. Only faces that share a region
   with the cap change; leave the others alone, whatever the arrangement says.
5. **Seams:** for each side, first its old bottom edge (rule 1, unchanged), then, when welded,
   each edge of its cap chain: if the edge has exactly two faces, the side and another one, in the
   same plane with the same front, `erase_edge` it. Two traps:
   - `erase_edge` returns `Ok` with **both faces gone** when the merged face would touch itself at
     a corner. Check that one of them still exists; if not, `rollback_to` the log's length from
     before and keep the seam.
   - The face that survives may be the other one: replace the lost id in every entry of `sides`.
6. **Clean up:** of the seam edges and the edges of the faces that were met, delete those that
   border nothing now, then their bare vertices. When the wall's top closes into a ring, the
   second seam ends up like that.

`points_inside_face` and the old rule 2 code then have no use; delete them.

## Guide

In `docs/guide/extrude.md`, add a section "Meeting another surface" between "Pushing a face" and
"Typing a distance", three or four sentences: pull a face exactly up to one that faces it and the
two solids become one, with no line left where their sides are level; for example a door header
pulled from one side of an opening to the other. Don't touch the other sections (another task is
editing "Pushing a face"). README needs no change.

## Tests

`tests/pushpull_meet.rs` and `tests/pushpull_meet_props.rs`, with fixtures in
`tests/pushpull_meet_common/`. All existing tests pass unchanged, in particular
`pushpull.rs`, `pushpull_merge.rs`, `pushpull_props.rs`, `curves_carry.rs`, `sticky_*.rs` and
`text_3d.rs`. Run them with `run-tests -p drydock-kernel --test it t_pushpull`.

## Where to look

- `push_pull_into`, `use_ends`, `roll_back`, `PushPulled` (`drydock-kernel/src/pushpull.rs`).
- `Context::add_edge`, `add_edge_inner`, `build_faces`, `erase_edge`, `merge_faces`,
  `replace_face`, `rollback_to`, `EdgeChain`, `StickyError` (`sticky.rs`).
- `arrangement`, `Region`, `region_face`, `PreparedFace::new`, `PreparedFace::region_inside`,
  `canonical_plane`, `same_plane`, `face_plane_of`, `face_edges` (`faces.rs`).
- `Model::edit_geometry`, `Model::set_face_materials`, `Body::face_materials` (`model.rs`);
  `curve::carry` (`curve.rs`).
- `Context::faces_of_edge`, `face_plane`, `loop_vertices`, `delete_edge`, `delete_vertex`,
  `EdgeUse`, `Loop`, `TopoError` (`topology.rs`).
- Test helpers: `block`, `outline`, `face_at`, `faces_at`, `seams`, `check_solid`, `push`
  (`tests/pushpull_meet_common/mod.rs`); `room`, `header`, `two_boxes`
  (`tests/pushpull_meet.rs`).
