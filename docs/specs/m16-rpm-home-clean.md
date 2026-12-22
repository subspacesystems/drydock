# m16-rpm-home-clean: build-rpm.sh leaves $HOME empty

CI (Ubuntu runner with `rpm` installed) fails `linux_rpm.rs`
`building_leaves_nothing_behind_and_works_without_a_guide`: after `build-rpm.sh` the
`$HOME` directory has one entry. Something in rpm (an rpm database or cache directory,
`~/.rpmdb`, `~/.cache`, `~/.config`) is created there. We can't see which entry, so fix it
for all of them.

## Change (only `app/packaging/linux/build-rpm.sh`)
- After the `rpmbuild` presence check, make a private home **inside the temp work dir**
  (`$work/home`, created with `mkdir -p`), and run rpmbuild with `HOME` set to it. Also
  point `XDG_CACHE_HOME`, `XDG_CONFIG_HOME` and `XDG_DATA_HOME` at dirs under it
  (`export` them just for the rpmbuild call, e.g. `env HOME=... XDG_...=... rpmbuild ...`).
- The existing `trap` already removes `$work`, so the litter goes with it. The caller's
  real `$HOME` (including a `~/.rpmmacros` they own) must not be read-modified or written.
- Keep everything else (arguments, `_topdir`, output handling) as is. Do not edit
  `drydock.spec` unless needed.
- Do not weaken the existing test; its failure message now lists what was found in HOME.

## Tests (already written, frozen)
- `crates/drydock/tests/linux_rpm_home.rs`: puts a stand-in `rpmbuild` first on PATH that
  writes `~/.rpmdb`, `~/.cache/rpm` and `~/.rpmmacros`, then drops an rpm in `_topdir/RPMS`.
  Asserts HOME stays empty (or keeps only the user's own `.rpmmacros` unchanged), cwd stays
  empty, the rpm lands in `--out`. Runs without rpm installed.
- `linux_rpm.rs` (real rpm, skipped when missing) has the clearer HOME message.
- Run: `run-tests -p drydock --test linux_rpm_home`.

## Where to look
- `app/packaging/linux/build-rpm.sh`: the `work=$(mktemp -d)` / `trap` block and the
  `rpmbuild -bb "${define_args[@]}"` call.
- Tests: `build()` and `building_leaves_nothing_behind_and_works_without_a_guide` in
  `crates/drydock/tests/linux_rpm.rs`; `run()` in `linux_rpm_home.rs`.
