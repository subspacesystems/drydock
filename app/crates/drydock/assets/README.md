# Assets

- `land_110m.bin`: land outlines for the Geolocation globe, from Natural Earth 1:110m land (public domain, naturalearthdata.com). Built by `tools/land_data.py`; format in that script. See `docs/adr/006-map-data.md`.
- `drydock.ico`: the Windows app icon, our own artwork from `design/brand/logo` (the app icon and favicon SVGs), embedded in `drydock.exe` by `build.rs`. Holds PNG frames at 16, 32, 48 and 256 px.
- `drydock-256.png`: the 256 px app icon as a PNG, the Linux window icon (`window_icon.rs`) and the source of the Linux hicolor icons.
- `drydock.icns`: the Mac app icon, our own artwork from `design/brand/logo`, placed in `Drydock.app` by `packaging/macos/bundle.sh`.
- The icon files are written by the ignored test `write_icon_files` in `tests/app_icon.rs`: `cargo test -p drydock --test it -- --ignored t_app_icon::write_icon_files`.
- `cursors/`: the tool cursor images, our own art from `design/brand/icons/cursors`, written by the ignored test `write_cursor_pngs` in `tests/cursor_art.rs`: `cargo test -p drydock --test it -- --ignored t_cursor_art::write_cursor_pngs`.
