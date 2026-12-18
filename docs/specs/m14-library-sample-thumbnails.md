# m14-library-sample-thumbnails: the test library's thumbnails are pictures of the items

## Problem
Every item of the test library has a `thumb.png` that is a 64x64 checker of one color
(`thumbnail(color)` in `app/crates/drydock-library/examples/test_server/sample.rs`). Tyrel found the
checker odd (#59), and the legs and hinge look like colored squares. Only the example server's data
changes. This task builds on `m14-library-sample-assets` (the items' materials and textures exist).

## What each thumbnail is
All thumbnails are `THUMB_PX` = 128 square RGBA PNGs (add `pub const THUMB_PX: u32 = 128` to
`sample.rs`; the panel shows them at 40 px today and larger after `m14-library-panel-layout`, and
decodes them down to at most 64 px), written under the name `thumb.png` as now. Keep every id, title
and file name. No checker pattern anywhere.
- **Components** (`ROUND_LEG`, `SQUARE_LEG`, `BUTT_HINGE`): a small CPU rasterizer in the example,
  so the server starts anywhere (no GPU, no windowing crate). Its input is the triangles of the very
  shape `model_bytes` builds (build the component's `Model` once and read both the model file and
  the picture from it, so they cannot disagree), each face colored by its material: the material's
  color, or for a textured one the average color of its texture (sample the texture if you like).
  View: isometric-like (looking down at about 35 degrees, turned 45 degrees about the vertical
  axis, +z up), fitted so the object's bounding box fills 100 to 124 pixels along its longer side
  and is centered. Flat shading from one fixed light direction (an ambient part plus a diffuse
  part, so the visible faces differ in brightness), a z-buffer, and no antialiasing needed (a little
  is welcome). Background: fully transparent (alpha 0), or one plain light color (every channel at
  least 225); never a pattern. Edge lines are optional.
- **Materials:** a swatch filling the picture. Textured materials (`WALNUT`, `PINE`, `BIRCH_PLY`):
  the item's texture downscaled to 128x128 with a filter that averages (box or triangle; not
  nearest-neighbor), so its mean color matches the texture's. Plain materials (`BLUE_PAINT`,
  `BRASS`): the item's `color` attribute as a flat fill. (A border of up to 8 px with a darker or
  lighter edge line is fine.)
- **Stock** (`PINE_1X4`, `PLY_3_4`): the board or the sheet drawn as a box with the same rasterizer
  and view, in its default material (the colors above), with its real proportions: a 1x4 is a
  long board (draw a length of about 8 times its width, or a fixed 0.4 m; pick one), the 3/4 in
  sheet a thin slab (draw a 0.6 x 0.6 m piece, so the picture is a flat slab).
- **Deterministic:** the same bytes on every run and every server (no clock, no randomness
  from the system, no threads that change result order).
- Keep it fast: all ten thumbnails in well under a second in a debug build (downscale the 1024
  textures with an integer box filter, not a per-pixel float resampler with big kernels). Each PNG
  stays under 200 KiB.
- Write your own rasterizer; no new crates (`image` and the kernel are already dev-dependencies).
- `docs/library-protocol.md` (the table of the example's items): one sentence that thumbnails are
  128 px pictures of the items.

## Tests (given)
`tests/sample_thumbnails.rs` reads each item's `thumb.png` over the client from a started test
server: size and format for all ten; distinct from each other; same bytes from two servers; a
background and an object for components and stock (corners are background, the object covers 2 to
85% of the picture and is centered and fitted, more than one shade, tall legs are drawn tall);
materials: the swatch's mean color is close to the texture's average (textured) or the item's color
(plain), the textured swatch shows variation, the plain one is flat; components and stock take their
hue from their materials (legs and wood stock brown or yellow-brown, the hinge golden). Do not edit
the tests; if a threshold seems wrong for a reasonable picture, say so in your report.

## Where to look
`sample.rs`: `thumbnail`, `png`, `add_component`, `add_material`, `add_item`, `build`, `model_bytes`,
`Shape`, the stock items' `add_item` calls, `walnut_texture`, `pine_texture`, `birch_texture`,
`TEXTURE_PX`. Kernel: `Model::root`, `Model::body`, `BodyId::Definition`, `Body::geometry` (`faces()`
yields `(FaceId, &Face)`; `Face.outer` is a `Loop` of `EdgeUse`), `Body::face_materials`,
`Model::material`, `Material` (`color`, `texture`). Tests: `server::TestServer`, helpers `thumb`,
`texture_mean`, `object_stats` in `sample_thumbnails.rs`. Protocol: `docs/library-protocol.md`
("What each kind carries"). Use `api-map drydock-kernel` to find the vertex position accessor for a
face's loop.
