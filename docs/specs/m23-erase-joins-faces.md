# Kernel: erasing an edge between coplanar faces joins them (M23)

Replaces "Edges" in `m3-erase.md` and the `erase_edge` section of `m1-sticky-faces.md`. The
signatures of `erase::erase` and `Context::erase_edge` stay.

Today two coplanar faces join only when nothing else uses the edge between them and both front
the same way. With a third face on that edge (a wall's seam with the side of a door frame behind
it), or with one of them turned, erasing the edge removes them all.

## Rules

`Context::erase_edges(edges, log)` erases a set of edges together. `erase` passes it all the
selected edges, after removing the selected faces. What comes out depends on the set only, never
on the order of ids.

1. **Who joins.** Two faces join across an erased edge when they lie in the same plane
   (`faces::same_plane`), on opposite sides of the edge, and no third face in that plane uses the
   edge. Which way they front doesn't matter, nor do faces in other planes on the edge. Two such
   pairs crossing at the edge both join. Faces joined through several edges form one **group**; a
   face that joins none is a group of its own.
2. **The joined face** covers all of its group. Edges between two faces of the group that weren't
   erased stay, lying on the joined face with no face using them.
3. **Which one is kept.** The joined face takes the id of the group's largest face, and fronts the
   way that one does, so its materials and texture maps stay without any record for them. Areas
   within a relative `1e-9` are equal; then the lower id is kept.
4. **The other erased edges**, those on a group's outline or holes after joining:
   - on the outer loop: the whole group goes;
   - on a hole: the hole closes (that inner loop is dropped).
5. **A joined face that would touch itself at a corner** can't be a face: the group goes, as now.
6. The edges go, then those of their end vertices that have no edges left.
7. An id that isn't there gives `StickyError::MissingEdge` (the lowest such id). On any error the
   context and the log are as before. An empty set does nothing.

Rule 4 is about the joined face, not the faces before it. Two halves of a wall around a window,
with both seams and one of the window's edges erased, give a wall without a window.

`Context::erase_edge(e)` is the same for one edge, with one difference: when all the faces that
join front the same way, the **lowest id** is kept instead of the largest face. Push/pull and
Follow Me call it, and there the old wall must keep its paint. They only call it for two faces
that front the same way, so nothing changes for them.

## How

Everything in `edgeerase.rs` (the skeleton has `erase_edges`; move `erase_edge` there from
`sticky.rs` and delete `erase_edge_inner` and `merge_faces`). Work out all the new faces from the
unchanged context, then apply the changes.

1. **Groups.** For each erased edge take its faces with plane and inward direction:
   `normal.cross(faces::face_use_direction(..))` points from the edge into the face, for outer
   loops and holes alike. Opposite sides means the two inward directions have a negative dot
   product.
2. **Joined face.** No `arrangement` is needed, and it would be wrong where loose lines lie on a
   face. Collect the edge uses of every loop of every face of the group, turned round for faces
   that front the other way than the kept one. Drop each edge that is used in both directions.
   What is left is the boundary:
   - a use that occurs twice, or two uses starting at the same vertex: the face would touch itself
     (rule 5);
   - otherwise follow the uses from vertex to vertex into loops. `geom::area_vector` along the
     kept front is positive for the outer loop (exactly one) and negative for holes.

   Start each loop at its lowest edge id and order holes by it, as `faces::region_face` does
   (make `rotate_loop` `pub(crate)`). A group of one face keeps its loops exactly as they are.
3. **Rule 4**, on the loops of step 2.
4. **Apply:** `delete_face` for every face of every group, `delete_edge`, `delete_vertex`, then
   add the results under their kept ids (`Record::AddFace`, as in `replace_face`; `insert_face`
   would give a new id). On an error, `rollback_to`.

Also:

- `solid::face_area` becomes `pub(crate)`. Use it, and `sticky::topo_error`; don't copy them.
- `faces::to_2d`, `faces::region_contains_2d` and the two point lists in `Region` have no use
  after this: delete them if the compiler says so.

## Docs

- `docs/guide/modify.md`, "Erase": replace the sentence that starts with "Erasing an edge also
  removes" by: "Erasing an edge also removes the faces that used it. Two flat faces on either side
  of it join into one instead, even when another face meets them there. The joined face keeps the
  front and the paint of the larger one."
- `docs/adr/004-kernel-design.md`: bring the `erase_edge` bullet under "Face finding" and the one
  under "Operations" in line with the rules above, and the remark there that the merged face keeps
  the lower id. Name this spec.
- README needs no change.

## Tests

New: `tests/erase_join.rs`, `tests/erase_join_props.rs`. Changed:
`erasing_between_opposite_facing_coplanar_faces_removes_both` in `tests/sticky_faces.rs` is now
`.._joins_them`. All other tests pass unchanged. Run `run-tests -p drydock-kernel --test it
t_erase`, then `t_sticky`, `t_pushpull`, `t_sweep` and `t_curves`, then the app's `it`.

## Where to look

- `erase` (`drydock-kernel/src/erase.rs`): the loop over `erase_edge` becomes one call.
- `Context::erase_edge`, `erase_edge_inner`, `merge_faces`, `replace_face`, `rollback_to`,
  `topo_error`, `StickyError` (`sticky.rs`).
- `same_plane`, `face_use_direction`, `region_face`, `rotate_loop` (`faces.rs`).
- `face_area` (`solid.rs`), `geom::area_vector` (`geom.rs`).
- `face_loops`, `Face`, `Loop`, `EdgeUse`, `Record`, `Context::faces_of_edge`, `face_plane`,
  `use_start`, `loop_points`, `edges_of_vertex`, `delete_face`, `delete_edge`, `delete_vertex`
  (`topology.rs`).
- Test helpers: `mesh` (`tests/transform_common/mod.rs`); `panels`, `halves`, `erase_lines`,
  `only_face` (`tests/erase_join.rs`).
