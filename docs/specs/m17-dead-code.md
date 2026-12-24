# m17-dead-code: remove stale dead-code allows and two forwarding wrappers

Tech debt. No behaviour change, no new UI.

## What to do

1. Delete every `#[allow(dead_code)]` (and its trailing comment) in `app/crates/drydock/src`:
   `editor.rs` (2), `follow_tool.rs` (1), `board_tool.rs` (4), `panel_tool.rs` (4),
   `library_panel.rs` (2), `library_thumbs.rs` (3). The code they cover is in use: with all of
   them removed, `cargo clippy -p drydock --all-targets -- -D warnings` is clean on Linux.
2. Delete `show_current_scene` in `app.rs`, which only calls `show_scene`; call `show_scene`
   at its call sites instead.
3. Delete `model_info_window` in `chrome.rs`, which only calls `model_info_window_with` with an
   empty `extra`. Nothing in `src` calls it. Give `model_info_window_with` a doc comment that
   stands on its own (it currently links to the deleted function).

## Rules

- Do not replace an allow with another way of silencing the lint (`expect`, `allow(unused)`, a
  leading underscore, a fake read). If the Windows or macOS lint gates report something as dead,
  remove the dead item, or gate it with the `cfg` of the code that uses it.
- Keep `menu_bar`, `fetch_stock` and `import_library_component`: tests use them.
- Leave `app/vendor` and the test-support modules under `tests/` alone.

## Acceptance

- `app/crates/drydock/tests/dead_code.rs`: no source under any `app/crates/*/src` (or a build
  script) allows dead code, and the two wrappers are gone.
- `app/crates/drydock/tests/status.rs` (now calls `model_info_window_with`) and the rest of the
  suite still pass.

## Where to look

- `show_scene`, `show_current_scene` (`app.rs`)
- `model_info_window`, `model_info_window_with` (`chrome.rs`)
- `BoardTool`, `PanelTool`, `FollowTool`, `TextState`, `Editor` (the `text` field)
- `Reply`, `LibraryPanel` (`library_panel.rs`); `Done`, `Slot`, `ThumbCache` (`library_thumbs.rs`)
