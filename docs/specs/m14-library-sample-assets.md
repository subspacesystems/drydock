# m14-library-sample-assets: the test library's items get real looks

## Problem
Tyrel tried the test library (#59): Walnut looked pixelated with blocks about an inch wide
(`walnut_texture()` is 64x64 with integer-division stripes and covers 0.3 m), the inserted legs
and hinge are plain white (their models carry no material), and stock items name no default
material. Only the example server's data changes: `app/crates/drydock-library/examples/test_server/sample.rs`
(`tests/test_server.rs` and `tests/sample_assets.rs` include it). Thumbnails stay as they are
(next task, `m14-library-sample-thumbnails`).

## Textures (our own math, nothing copied)
Three wood textures, generated when the server starts, in `walnut_texture()`, `pine_texture()` and
`birch_texture()` (each returns the PNG bytes; all three are `pub`; the pine and birch ones are
`unimplemented!()` skeletons).
- **Size and scale:** `TEXTURE_PX` = 1024 square, RGBA PNG (alpha 255), covering `TEXTURE_SIZE_M`
  = 0.6 x 0.6 m (about 0.6 mm per pixel). Each PNG stays under 6 MiB (the blob limit is 32 MiB,
  `MAX_TEXTURE_PX` 4096).
- **Deterministic:** fixed seeds, no clock, no randomness from the system, no threads that
  change the order of results. Two servers serve the same bytes.
- **Seamless:** every noise term is periodic in both x and y over the image (a value or gradient
  noise on an integer lattice that wraps, with the lattice sizes dividing the image side). The
  step across the wrap-around edge is no bigger than any other step.
- **Grain runs along x:** the pattern varies slowly with x and quickly with y. Build it from a
  stretched noise (few lattice cells along x, many along y), so the lines are long streaks.
- **Smooth, not blocky:** many distinct colors, neighbors close in value. Bilinear or smooth
  (smoothstep-faded) interpolation, 8-bit result after adding a little fine per-pixel noise.
- **Walnut:** dark brown (mean luma under 110, red clearly above blue), long grain lines with a
  slight waviness (offset y by a low-frequency periodic noise of x before reading the grain),
  and fine darker pores (short streaks).
- **Pine:** light yellow (mean luma above 150, red well above blue), darker growth rings: stripes
  in y with a periodic warp, slightly irregular spacing, softer between rings.
- **Birch ply face:** pale (mean luma above 170, not darker than pine), a soft low-contrast grain.
- Write your own noise functions (a small integer hash, lattice, smoothstep). No crates for noise,
  no images or code from elsewhere. Keep the work fast (a second or less for all three, in a debug
  build too is nice but not required; generate each once per server start, not per request).

## Items
Keep every existing id, title, category and description (sign-off steps use them); change or add:
- **Materials:** `WALNUT` (texture `textures/walnut.png`, `texture_size_m` [0.6, 0.6]); new `PINE`
  (`material/wood/pine`, title "Pine", category `Wood`, texture `textures/pine.png`, color a light
  yellow-brown); new `BIRCH_PLY` (`material/wood/birch-ply`, title "Birch ply", category `Wood`,
  texture `textures/birch-ply.png`); `BLUE_PAINT` unchanged; new `BRASS` (`material/metal/brass`,
  title "Brass", category `Metal`, color a golden yellow such as [0.78, 0.6, 0.2, 1.0], no
  texture, no `texture_size_m`). Each has `thumb.png` as now. The `texture` attribute names a file
  of the version; the add_material helper must take the texture's file name instead of the
  hard-coded `walnut.png`. `wood.species` for the three woods ("walnut", "pine", "birch").
  Material colors for the textured woods are the texture's average hue (the app draws the texture
  alone once loaded).
- **Stock:** `PINE_1X4` gets `default_material` = `PINE`; `PLY_3_4` gets `BIRCH_PLY` (the item ids,
  as strings). The material items exist in the catalog.
- **Components:** `model_bytes` gives every face of the definition a material, on both sides
  (`Model::add_material`, `set_face_materials` with `FaceMaterials { front, back, .. }`; the
  materials are the model's own, one per component). `ROUND_LEG` and `SQUARE_LEG`: material named
  "Walnut", same color as the Walnut item, with `Texture::new("textures/walnut.png", [0.6, 0.6])`;
  the component's version then holds `textures/walnut.png`, the same bytes as the Walnut item's
  (so the same blob). The path is relative to the model file, as the protocol says. `BUTT_HINGE`:
  material "Brass", the Brass item's color, no texture, no extra files. Give `add_component` the
  material and the optional texture file as parameters (a small struct is fine).
- **Order and counts:** ids are listed in id order (`ALL_IDS` is already updated: ten items, 3
  components, 5 materials, 2 stock).
- **Docs:** `docs/library-protocol.md`, the table of the example's items, gets the new rows
  (`material/metal/brass`, `material/wood/pine`, `material/wood/birch-ply`) and a sentence that the
  stock items name a default material and the legs and hinge carry materials.

## Tests (given)
- `tests/sample_assets.rs`: texture size, file size, scale; smooth (distinct colors, neighbor
  steps, spread); seamless (wrap-around step against inner step, both axes); grain along x;
  colors per wood; deterministic; three different images; materials; stock defaults resolve to
  material items; legs Walnut with the texture in the version (same blob as the item's) and
  hinge Brass; components keep one definition and one instance.
- `tests/test_server.rs`: updated counts (5 materials) and the material loop over all five.
Do not edit the tests. If a threshold seems wrong for a reasonable texture, say so in your report.

## Where to look
`sample.rs`: `build`, `add_component`, `add_material`, `add_item`, `model_bytes`, `png`,
`walnut_texture`, `Shape`, `ALL_IDS`, `TEXTURE_PX`, `TEXTURE_SIZE_M`.
Kernel: `Model::add_material`, `Material`, `Texture::new`, `Model::set_face_materials`,
`FaceMaterials`, `Body::face_materials`, `Body::geometry` (`faces()` yields `(FaceId, &Face)`),
`edit_geometry` (the closure builds faces; face ids come from `insert_face`). In
`edit_geometry`'s closure `insert_face` returns the new face's id; materials are added with
`model.add_material` before or after, outside the closure.
Tests: `server::TestServer`, helpers `texture_of`, `component`, `the_one_material` in
`sample_assets.rs`. Protocol: `docs/library-protocol.md` ("What each kind carries").
