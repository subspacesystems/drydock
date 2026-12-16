# m14-texture-untinted: textures show their own colors

## Problem
`drydock-render/src/scene.wgsl` `fs_face` computes `material.color.rgb * texel.rgb`. A
library material keeps its `color` next to its texture (a dark brown for walnut), so the
product is almost black. Only DAE import stores white for textured materials.

## Behavior
- A face whose material's texture image **loaded** shows the texture's own colors, still
  lit and shaded as now. The material's color rgb is not multiplied in.
- A material with no texture, a texture file that failed to load, or no texture yet shows
  its color rgb as now.
- Opacity (the material's alpha/opacity, times the texel's alpha) applies in both cases.
- Do not change the stored color, the file format, the library protocol or the material
  editor.

## Change
The renderer already knows: `MaterialUniform.has_texture` is set only when a loaded texture
index exists (`Renderer::material_bind_group`; failed loads leave `texture` as `None` and
bind the 1x1 white view). In `fs_face` use `vec3(1.0)` instead of `material.color.rgb` when
`material.has_texture != 0u`. Leave `fs_line` alone (it never samples a texture).

Checked, no change expected: faded copies (`drydock-dae/src/scene.rs` `faded_material`)
keep the texture, so they show it faded; the overhang tint batch has no texture, so its
color shows; the selection highlight is drawn without textures.

## Docs
- `docs/guide/materials.md`: one sentence: with a texture image, faces show the image; the
  color is the swatch and what shows without an image.
- `docs/library-protocol.md` (optional): `color` is the plain look used until or without the
  texture.

## Tests
`drydock-render/tests/texture_untinted.rs` (written; the dark-color-with-texture test fails
before the change): dark color with a bright texture shows the texel; a white color is
unchanged; a missing file shows the color; untextured is unchanged; opacity still applies.
Existing render tests must still pass.

## Where to look
- `drydock-render/src/scene.wgsl`: `fs_face`, `struct Material` (`has_texture`).
- `drydock-render/src/lib.rs`: `MaterialUniform`, `Renderer::material_bind_group`,
  `Renderer::upload` (where `GpuMaterial.texture` is set only on a successful load).
- `drydock-dae/src/scene.rs`: `faded_material`.
- Test helpers: `render_headless`, `Style::default()` in `tests/overhang_render.rs` and
  `tests/texture_cache.rs`.
