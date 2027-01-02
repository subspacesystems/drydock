# Extrude stops level with what the hint names (M23)

Supersedes the "Cursor to distance" section of `m3-app-pushpull.md`.

Today only an endpoint, midpoint or intersection sets the distance. On an edge, a face or the
ground the hint shows that snap's name while the distance follows the cursor freely. So pushing a
window into a wall with "On Edge" showing on the wall's far edge gives the wrong depth.

## Cursor to distance

While pushing, `start` is the clicked point on the face and `n` the face's normal, both in open
body coordinates. Each `pointer_move` runs the usual inference at the cursor, giving point `p`:

| Snap | Distance |
|---|---|
| `Endpoint`, `Midpoint`, `Intersection` | `(p - start) · n` (as now, also when it is 0) |
| `OnEdge` | `(p - start) · n`, unless that is 0 within `TOL` |
| `OnFace`, face parallel to the pushed face | `(p - start) · n`, unless that is 0 within `TOL` |
| everything else | free |

- "Parallel": the cross product of the two unit normals is shorter than 1e-6; either direction.
- The hit face may belong to a component or to the rest of the model, where its `FaceId` means
  nothing in the open body. Get its normal from the new `infer::face_normal_in` (kernel skeleton),
  with the same body ray and `rest` (`!self.hide_rest`) that inference gets. It must answer for
  the same face as `infer_in`'s `OnFace` with no anchor (`flat_ray_face`, all faces, not only the
  open body's), and fall back to the open body's own faces when there is no cached flat copy.
- The pushed face, its edges and the wall around it all give 0, so they drag freely. This is why
  a 0 distance is not a snap.
- The ground is never a snap during a push. It lies behind almost everything seen from above, so
  snapping to it would stop a box top from being pulled upward.
- Free: as now, the point on `start + t·n` closest to the cursor ray; if the ray is parallel to
  that line, keep the previous distance.

Typed distances, clicking and double-clicking are unchanged. A click commits the distance the
last `pointer_move` set.

## Hint, label and guide

The marker stays on the moved face, at `start + distance·n`.

- Snapped: `hint()` has the inference's `snap` and `axis` (the label names what was hit).
- Free: `hint()` is still `Some`, with `snap: Snap::Along` and `axis: None`, `relation: None`,
  `from_point: None`, also when inference found nothing.
- `hints::shows_label(hint, pushing)` is false only when `pushing` and the hint is that free
  one (`Along`, no axis, relation or from-point); otherwise true. The overlay draws the marker in
  both cases and the label box only when it is true. `pushing` is "the tool is Extrude and
  `pushpull_distance()` is `Some`". Other tools' labels do not change.
- `Editor::pushpull_guide()` is `Some([marker, snapped point])` in world coordinates while a
  snap sets the distance and the two points are more than `TOL` apart; `None` when free, when not
  pushing and for other tools. Store what it needs in `PushState`.
- The overlay draws the guide as a dashed line, `egui::Shape::dashed_line` with dash 6 and gap 4
  (as `paint_primitives` does for negative axes), 1.5 wide, in the hint label's color, before the
  marker.

## Guide text

In `docs/guide/extrude.md`, "Pushing a face", replace the sentence about snapping to a corner
with one or two that say: the height matches a corner, midpoint, crossing, edge or parallel face
under the cursor, anywhere in the model, and a dashed line shows what it matched; for example,
point at the far edge of a wall to push a window exactly through its thickness.

## Tests

`tests/editor_push_snap.rs`. Existing tests, including `editor_pushpull.rs`, must pass unchanged.

## Where to look

- `Editor::move_push`, `Editor::click_push`, `PushState`, `closest_on_line`,
  `Editor::pushpull_distance`, `Editor::pushpull_guide` (`editor/pushpull_tool.rs`, `editor.rs`).
- `Editor::infer_at`, `Editor::body_ray`, `Editor::to_world`, `TOL` (`editor.rs`).
- `face_normal_in`, `ray_face_in`, `flat_ray_face`, `cached_flat_in`, `FlatFace`, `Snap`,
  `Inference` (`drydock-kernel/src/infer.rs`).
- `shows_label`, `shows_guide`, `hint_label` (`hints.rs`); `paint_overlays`, `paint_primitives`
  (`app/overlays.rs`).
- Test helpers: `World`, `wall`, `outline` in `tests/editor_push_snap.rs`.
