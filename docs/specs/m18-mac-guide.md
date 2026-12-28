# m18-mac-guide: Help > User Guide inside `Drydock.app`

In the Mac bundle the program is `Drydock.app/Contents/MacOS/drydock` and the built guide is
`Drydock.app/Contents/Resources/guide/` (laid out by `app/packaging/macos/bundle.sh`,
`m18-mac-bundle`). Help > User Guide (F1) must find it there.

Only `guide_candidates` in `app/crates/drydock/src/guide_help.rs` changes.

## Behaviour

- `exe_dir` is *in a bundle* when its last folder is `MacOS` and the folder above it is
  `Contents`. The `.app` folder's own name does not matter (users rename it).
- In a bundle, the first candidate is `<Contents>/Resources/guide/index.html`, written without
  `..`. The three candidates of today follow it, in today's order (four in all).
- Anywhere else the list is exactly what it is today, so Windows and Linux are unaffected.
- The rule looks only at the path: no file system access, and no `#[cfg(target_os)]` (the tests
  run on every system).
- Update the doc comment of `guide_candidates` to name the bundle layout.

## Tests

The last three tests in `app/crates/drydock/tests/guide_help.rs`:

    run-tests -p drydock --test it t_guide_help::

`t_guide_dev::` and `t_guide_help_ui::` must stay green.

## Where to look

- `guide_candidates`, `find_guide`, `open_guide`, `GUIDE_INDEX` in `guide_help.rs`.
- `bundle_guide_comes_first_in_a_bundle`, `the_guide_is_found_in_a_bundle_tree`,
  `only_a_contents_macos_folder_counts_as_a_bundle` in `tests/guide_help.rs`.
