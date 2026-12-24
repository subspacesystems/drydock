# m17-split-render: the renderer is split into modules

A pure move. No behaviour, shader, label or public path changes, and no rewriting on the way:
function bodies, comments and doc comments move as they are. `new` and `render_with_lines` stay
whole; do not break them into smaller functions.

## New modules

All under `app/crates/drydock-render/src/`, declared in `lib.rs` with `mod name;`. Each starts
with the usual two SPDX/copyright lines. `Renderer` methods go into a further `impl Renderer`
block in their module. Line ranges are those of `lib.rs` before any edit (doc comments included).

| Module | `Renderer` methods (lines) | Other items (lines) |
| --- | --- | --- |
| `setup` | `new` (306-787), `viewport` (976-1040) | `texture_layout_entry`, `blend_state` (277-303) |
| `upload` | `texture_loads`, `upload` (789-974) | `build_vertices`, `batch_center` (1765-1787), `sphere_from_bounds`, `load_texture` (1992-2084) |
| `drawing` | `render`, `render_with_lines` (1042-1450), `material_bind_group`, `draw` (1511-1571) | `screen_fraction_to_param`, `extra_line_geometry` (1587-1763) |
| `shadows` | `shadow_texture`, `shadow_bind_group` (1452-1509) | `shadow_region`, `ShadowCascade`, `shadow_cascades`, `light_axes` (1789-1990) |
| `headless` | | `HEADLESS_LOCK` (129-131), `render_headless`, `render_headless_with_lines`, `readback` (2086-2193) |

Cut the ranges with the shell (for example `sed -n '306,787p'`) rather than retyping the code.
Take all ranges from an untouched copy of the file.

## Stays in `lib.rs`

`pub mod gpu_report`, the constants (other than `HEADLESS_LOCK`), every struct and enum other
than `ShadowCascade` (public and private, `Renderer` included) with their trait impls, and the
shared helpers `srgb_to_linear`, `linear_color` and `create_buffer_init`.

## Rules

- Public paths stay as they are: `pub use headless::{render_headless, render_headless_with_lines};`
  and `pub use shadows::{shadow_cascades, shadow_region, ShadowCascade};`.
- A method or function called from a sibling module becomes `pub(super)`. Nothing else gets wider
  visibility.
- A child module sees the parent's private items and imports, so `use super::*;` plus what is
  still missing is fine. Remove the imports `lib.rs` no longer uses. Clippy must be clean.
- `include_str!("scene.wgsl")` moves with `new`; `setup.rs` sits beside the shader, so the path
  is unchanged (do not make a `setup/` directory).

## Tests

- `tests/split_layout.rs` fails until the functions are in their modules.
- `tests/render_error.rs` passes before and after.
- Every existing test stays green.

## Where to look

- `app/crates/drydock-render/src/lib.rs`: run `outline` on it once, then work by the line ranges
  above. There is no need to read the whole file.
- `show Renderer::new`, `show Renderer::render_with_lines`: only if the compiler points there.
- `show render_headless_with_lines`: the headless entry point.
