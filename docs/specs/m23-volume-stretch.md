# m23-volume-stretch: Entity Info's Volume is the volume as placed

## Bug

Entity Info's Volume row shows the volume of the selected instance's definition. It ignores the
instance's transform: a board stretched 1.2x still shows its unstretched volume.

## Wanted

The row shows the volume of the instance as placed in the world: the definition's volume times
the absolute value of the determinant of `path.transform * instance.transform`, where `path` is
the open edit context. So uniform scale, one-axis stretch and a scale on an open parent group or
component all count; mirroring stays positive; rotating and moving change nothing.

## How (skeletons are in place)

- `solid_ui::placed_volume(volume, placement) -> f64`: `volume * |det(placement)|`.
- `EntityInfoPanel::set_context(model, path)`: store `path.transform(model)` in the
  `context` field, identity when the path doesn't resolve.
- `entity_info_panel` (signature unchanged) shows `placed_volume(volume, context * transform)`,
  `transform` being the selected instance's. Apply this **after** `panel.solid.get`: the cache is
  keyed on model, body and selection, and two copies of a parent share all three while their
  scales differ. `solid_status` itself keeps reporting the definition's own volume.
- The app (`app/panels.rs`, the `PanelId::EntityInfo` arm) calls
  `self.entity_info.set_context(model, editor.path())` before `entity_info_panel`.

No other rows change. No README change.

## Tests

`app/crates/drydock/tests/volume_stretch.rs`.

## Where to look

`entity_info_panel`, `EntityInfoPanel`, `status_rows_numbered`, `SolidCache::get`,
`SolidStatus`, `EditPath::transform`, `Editor::path`. The app's call is in `panel_body`
(`app/crates/drydock/src/app/panels.rs`).
