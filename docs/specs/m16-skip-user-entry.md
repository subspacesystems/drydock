# m16-skip-user-entry: no per-user desktop entry when a package owns it

A `.deb` or `.rpm` install (M16) ships `drydock.desktop` and the hicolor icons under `/usr/share`.
The program must then not also write copies into `~/.local/share` at every start.

## Behaviour

- New `desktop_entry::is_package_owned(exe: &Path) -> bool`, pure (no filesystem access, no symlink
  resolution, no environment). True when the path as given is under `/usr` or `/opt`, except under
  `/usr/local`. Matching is by whole path components (`Path::starts_with`): `/optional/x` and
  `/usrx/bin/x` are not owned, `/usr/localfoo/bin/x` is. Relative and empty paths are not owned.
- A symlink is judged on the path given, never followed: `/usr/local/bin/drydock` is not owned even if
  it links into `/usr/bin`.
- `install_for_current_user` (Linux) calls it on `std::env::current_exe()` first and returns at once
  when true: nothing written, no helper commands run, no message.
- `install()` and every other function are unchanged. Update the module docs to say that a packaged
  install (system prefix) leaves the entry to the package.

## Tests

`app/crates/drydock/tests/desktop_entry_owned.rs` (frozen): `/usr/bin`, `/usr/local/bin`, `/opt/...`,
home paths, whole-component cases, and a symlink judged on its own path. The skeleton in
`desktop_entry.rs` has `is_package_owned` as `unimplemented!()` and the early return already wired in
`install_for_current_user`; fill in the body.

## Where to look

- `desktop_entry::install_for_current_user`, `desktop_entry::install`, `desktop_entry::data_dir_from`
  in `app/crates/drydock/src/desktop_entry.rs`.
- Existing tests `app/crates/drydock/tests/desktop_entry.rs` (`temp` helper, `exe()`).
