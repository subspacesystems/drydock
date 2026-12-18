# m15-winpaths-tidy: fold `winpaths_impl.rs` back into `winpaths.rs`

Housekeeping after `m15-mac-paths` (which this task follows). That task left the real code in
`app/crates/drydock/src/winpaths_impl.rs`, with `#[path = "winpaths_impl.rs"]` on `pub mod winpaths;`
in `lib.rs`, and the old stub in `winpaths.rs` unused. Put the code back where the module name says.

## Do
- Move the whole content of `src/winpaths_impl.rs` into `src/winpaths.rs`, replacing the old stub.
- Delete `src/winpaths_impl.rs`.
- In `src/lib.rs` remove the `#[path = "winpaths_impl.rs"]` line; keep `pub mod winpaths;` in place.
- The module doc comment points at both `docs/specs/m8-win-exe.md` and `docs/specs/m15-mac-paths.md`
  (it already does in the impl file; keep it).
- No behaviour change: no function, signature or test is edited.

## Tests
- `tests/winpaths_layout.rs` (new, frozen) checks the files: no `winpaths_impl.rs`, no `#[path` attribute
  in `lib.rs`, and `winpaths.rs` holds `config_dir_on` and both spec names.
- `tests/mac_paths.rs`, `tests/win_exe.rs` and the rest of the crate's tests keep passing unchanged.

## Where to look
- `lib.rs`: the `pub mod winpaths;` line and its `#[path]` attribute (`outline src/lib.rs`).
- `winpaths_impl.rs` and `winpaths.rs`: `config_dir_on`, and the cache-dir function next to it
  (`show config_dir_on`; `outline src/winpaths_impl.rs`).
- `tests/mac_paths.rs` and `tests/win_exe.rs`: the callers of `drydock::winpaths`.
