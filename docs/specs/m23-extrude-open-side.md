# Kernel: an extrude pushed in beside a face's edge opens that side (M23)

Builds on `m23-extrude-meet-face.md` (merged first): what the cap does there, every new face does
here. It also ends the "Not here" refusal in `m3-pushpull-merge.md`. The rest of those specs and
of `m3-pushpull.md` holds. The signatures of `push_pull` and `push_pull_into`, and the public
types, stay.

Today a rectangle that touches the top edge of a wall can't be pushed in: the pocket's new top
side lies in the wall's top and fronts the other way, which is refused as `Overlap`. So there is
no notch, and no full-height doorway.

## What it does

A new side **opens** a face of the body when the face lies in the side's plane
(`faces::same_plane`), fronts the opposite way and overlaps it, and the face has no free edge
(each of its edges also borders another face). A loose sheet with free edges is never opened by
a side; for the cap, the rule of meet-face stays (any face).

Then, for the cap and the sides alike:

- Where a new face and such faces overlap, both go. The rest of each face stays, one face per
  region, an old one's parts with its materials, one of them with its id. A side that met
  nothing stays as it is.
- This holds for a push inward (notch, recess, doorway) and for a pull outward (a block beside a
  wall, a window jamb pulled across its opening).
- Edges that border nothing afterwards go, with their bare vertices. This includes the edge of
  the wall the outline touched, and the new edges up from it.
- No seam is left where a new face continues an old one (same plane, same front): at the old
  edges and the cap's edges as before, and now also along the edges between them (the risers),
  and for the cap too, when it ends level with a face beside it. Two *new* faces next to each
  other are never merged, as in `m3-pushpull-merge.md`.

`PushPulled`: for the cap and for each side, the id is the first part of it that stays; if none,
the lowest id among what is left of the faces it met; if none, the cap's (for the cap: the first
of the sides' that has one). An id that merged is the face now holding it. `sides` keeps one
entry per loop use, and every id exists.

## When it doesn't apply

The push then does what it does without this (the same result, or the same refusal):

- neither the cap nor a side overlaps such a face;
- a part that would stay touches itself at a corner (`Region::simple` is false);
- the face would slide and the cap lands on nothing: it slides, also when `distance > 0`; and a
  slide with `distance < 0` always slides (pushing all of a face in);
- it goes inward and part of a cap that landed is left over (as in meet-face);
- **a side opened, and a new face runs through an old one**: pushed past the wall's far side, or
  across a room. No edges cross there, so `validate` doesn't see it; check it as below. Without
  an opened side, don't check: a window pushed in too far behaves as today.
- nothing is left that could be reported.

## How

A way that passes all the tests, all in `pushpull.rs`:

1. **Try it first** now also when a side may open a face: some face in the plane of a side
   (the old edge's direction crossed with the push, out of the block or into the pocket) that
   fronts the other way, with boxes that touch. This is only a quick look so that most extrudes
   (text, for example) don't pay for a second build. An error while making the sticky edges also
   means "roll back and do today's extrude".
2. **Join all new faces at once.** Make the `Face` values of the cap and all sides first, then
   insert none of them until this is decided. Group them by plane. For each plane with old faces
   to meet, take `faces::arrangement` once and ask `region_inside` for each region, as the cap's
   code does. Two sides may share a plane (a U-shaped outline), also fronting opposite ways, so
   compare fronts for each pair, not for the plane. Work out every plane before changing any
   face: one pinched region means nothing joins.
3. **Order of ids:** first change the old faces and insert their parts, then the new ones. A
   merge keeps the lower id, so it is then the old face that survives.
4. **Faces that run through each other:** a new face and an old one, not parallel. Collect the
   points where the outline of each passes through or touches the other's plane, sort them along
   the line the planes share, and test the middle of each gap longer than `LINEAR_TOL`:
   `point_inside_face` of both means they cross. Touching along an edge doesn't count, because
   that test is strict. Do it before merging seams.
5. **Seams:** go over all edges of the new faces. Erase one when it has exactly two faces that
   continue each other, not both *new*, and at least one of them *ours*. *New* is the faces
   inserted for the cap, sides and base; *ours* is those and every old face that has taken one
   in. Without *ours*, a header that merged with the near wall keeps its seam with the far one.
   Replace the id that went everywhere it is kept, not only in `sides`.
6. Today's extrude (nothing joins) still merges sides only across their old edges.

## Guide

In `docs/guide/extrude.md`, add two or three sentences to the section "Meeting another surface":
push a shape that touches the edge of its face inward, and that side is left open, so a
rectangle at the top of a wall becomes a notch; one from the bottom of a wall to the top, pushed
in by exactly the wall's thickness, becomes a doorway with a separate wall on each side. README
needs no change.

## Tests

New: `tests/pushpull_open.rs` and `tests/pushpull_open_props.rs`, with the fixtures of
`tests/pushpull_meet_common/`. Run them with `run-tests -p drydock-kernel --test it t_pushpull`.

One existing test is replaced because this changes what it checked: in `pushpull_merge.rs`,
`pushing_the_rectangle_in_stays_refused` is now `pushing_the_rectangle_in_opens_the_front`. All
others pass unchanged. In particular these stay refused: `a_side_over_a_coplanar_face_is_refused_as_overlap`
(the panel fronts the same way as the side) and `a_neighbour_in_front_is_not_stretched` (the wall
there is a loose sheet).

## Where to look

- All of `drydock-kernel/src/pushpull.rs` (`outline` first): `push_pull_into`, the extrude that
  meet-face made sticky, its function that joins the cap, the one that merges seams, `PushPulled`.
- `arrangement`, `Region`, `region_face`, `PreparedFace::new`, `PreparedFace::region_inside`,
  `point_inside_face`, `canonical_plane`, `same_plane`, `face_plane_of`, `face_edges` (`faces.rs`).
- `Context::add_chain`, `erase_edge`, `merge_faces`, `replace_face`, `rollback_to` (`sticky.rs`).
- `Context::faces_of_edge`, `face_plane`, `loop_points`, `face_loops` (`topology.rs`);
  `Plane::signed_distance`, `LINEAR_TOL` (`geom.rs`).
- Test helpers: `block`, `outline`, `face_at`, `faces_at`, `seams`, `edge_through`, `check_solid`,
  `push` (`tests/pushpull_meet_common/mod.rs`); `wall`, `cut`, `room`, `steps`
  (`tests/pushpull_open.rs`).
