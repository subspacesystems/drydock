# m22-readme-model: a richer example model

The README's screenshots are of `docs/examples/house.drydock`. Replace its contents with a
garden workshop that shows off more of the app. The path stays the same (CI and the README use
it). The screenshots and the README's alt text are not part of this task.

## What to do

1. Write `build()` in `app/crates/drydock/examples/garden_workshop/scene.rs`. It returns the
   whole model, made with the kernel's public API, and gives the same model on every call.
   More files in that directory are fine if `scene.rs` declares them; the test includes
   `scene.rs` by path, so declare them with `#[path = "..."] mod ...;` there.
2. From `app/`, run `cargo run -p drydock --example garden_workshop`, which writes
   `docs/examples/house.drydock`, and commit the result. Never edit that file by hand.

## The scene

An original design (yours; copy no existing model, library content or product). Metres in the
API, Z up. Lay it out so one view from the front and above, to one side, shows all of it.

- **Workshop:** a small shed about 4 x 3 m, open or partly open at the front so the bench inside
  or just outside it is clearly seen. Walls, a pitched roof, a door, a window with a
  translucent glass material. Cut openings so faces don't overlap or flicker.
- **Workbench:** one root-level group called `Workbench`, holding only boards and panels
  placed with `Model::add_board`: four or more equal legs, rails, a panel top and a shelf, and
  at least one board with a mitred end (for example mitred braces). Each part gets an instance
  name (`Leg`, `Top`, ...). The parts should meet, not float or pass through each other.
- **Stock:** own items (for example a 2x4, a 1x6 and a 3/4 plywood sheet, with their real
  inch sizes and plain names), each with a material, no `source`. Sizes stay within the stock.
- **Sign:** a root-level group called `Sign` on the front of the workshop: a plain box with
  raised 3D text (`DRYDOCK` or `WORKSHOP`), big enough to read in a screenshot. Not a stock
  board (a later resize would drop the letters).
- **Outdoors:** three or more instances of one `Tree` component, varied in size or turn, and at
  least one more repeated component (fence posts, planters, paving stones).
- **Materials:** six or more, in use, plain colors. No textures.
- **Tags:** at least three (for example `Structure`, `Furniture`, `Garden`), all shown, each on
  some instance.
- **Sun and units:** `ShadowSettings` with `shadows` and `on_ground` on, a summer date, a time
  between 9:00 and 17:59 that gives long, visible shadows on the sides facing the view; a
  geolocation; length format `Architectural { denominator: 16 }`.
- Nothing below `z = 0`. File under 1 MB (flatten the text with a tolerance of about
  `size / 200`).

The app has no dimension entities, so there are none in the model.

## Tests

`app/crates/drydock/tests/example_model.rs` (`cargo test -p drydock --test it t_example_model::`)
checks the committed file and, on Linux, that it is byte for byte what `build()` writes.

## Where to look

- Shapes and solids: `shapes::rectangle`, `tools::draw_segments` with `tools::Target`,
  `pushpull::push_pull`.
- Components and groups: `component::make_component`, `Model::add_definition`,
  `Model::add_instance`, `Instance`, `DefinitionInfo`.
- Materials: `Material::new`, `paint::create_material`, `Model::add_material`, `paint::paint`.
- Tags: `Model::add_tag`, `Model::assign_tag`.
- Stock parts: `StockItem::board`, `StockItem::sheet`, `Model::add_stock_item`,
  `BoardParams::new`, `PanelParams::new`, `EndCut::new`, `PartParams`, `Model::add_board`.
- Text: `text_outline` (`drydock_dae`), `drydock::look::ROBOTO`,
  `drydock::text_tool::text_frame`, `drydock::text_tool::place_loops`, `text3d::text_3d`;
  `tests/text_tool.rs` shows them used together.
- Settings: `Model::set_shadow_settings`, `ShadowSettings`, `LocalTime::new`,
  `Model::set_geolocation`, `Geolocation`, `Model::set_length_format`.
- Saving: `format::save` (already called by the example's `main.rs`).
