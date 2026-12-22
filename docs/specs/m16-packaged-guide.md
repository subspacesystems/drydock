# m16-packaged-guide: Help > User Guide finds the guide in a system install

A Linux package puts the program at `/usr/bin/drydock` and the guide at
`/usr/share/doc/drydock/guide/index.html`. Today `guide_candidates` only looks in a
`guide/` folder next to the executable (the tarball and Windows layout) and in the
build's dev folder, so a packaged install says "guide not found".

## Change

In `guide_candidates(exe_dir)` (`app/crates/drydock/src/guide_help.rs`), when `exe_dir`
is known, add a second candidate right after the existing one:

`<exe_dir>/../share/doc/drydock/guide/<GUIDE_INDEX>`

built literally with `join("..")` (no canonicalising; the path is only tested with
`exists`). Resulting order: `<exe_dir>/guide/index.html` (tarball layout, unchanged,
still first), the system layout, then the dev folder (`DRYDOCK_DEV_GUIDE`, unchanged,
still last, and still the only candidate when `exe_dir` is `None`).

Update the function's doc comment to name all three. Nothing else changes: the caller
in `app.rs`, `find_guide` and `open_guide` stay as they are. The signature stays
`guide_candidates(exe_dir: Option<&Path>)`; it is already pure, so no GUI test.

## Tests (already written, frozen)

- `tests/guide_help.rs`: `system_layout_is_second`, `finds_the_guide_in_a_system_prefix_tree`
  and `tarball_layout_beats_the_system_layout` (temp trees); the older tests now expect
  three candidates with the dev folder last.
- `tests/guide_dev.rs` needs no change and must stay green.

## Where to look

- `guide_help::guide_candidates`, `find_guide`, `GUIDE_INDEX` in
  `app/crates/drydock/src/guide_help.rs`
- caller: `app.rs` near `guide_help::guide_candidates` (`show open_guide` for the flow)
- tests: `app/crates/drydock/tests/guide_help.rs`, `tests/guide_dev.rs`
