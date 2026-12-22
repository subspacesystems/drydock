# m16-rpm-ci-fix: make `linux_rpm` pass where rpm exists

CI (ci.yml, job linux, step test) failed on main: `cargo test -p drydock --test linux_rpm`.
The oracle and the worker image have no `rpm`/`rpmbuild`, so the build tests skipped
themselves there and never ran until the CI runner (which has them).

## What was found

Reproduced with rpm 4.20 unpacked from the Debian packages (no root needed). Two real problems:

- **Test bug (already fixed in the committed test):** `owner_modes_and_digests_come_from_the_staged_tree`
  walked `rpm -qp --dump`, which also lists the directories the package owns (mode `040755`,
  e.g. `/usr/share/doc/drydock/guide/a`), and required every non-binary entry to end in `644`.
  The test now checks directories for root:root and `755` and moves on.
- **Spec bug (yours to fix):** `app/packaging/linux/drydock.spec` has `* Mon Dec 22 2026` in
  `%changelog`; 22 Dec 2026 is a Tuesday. rpm prints `bogus date in %changelog` (a warning
  in 4.20, and rpm can be configured to refuse it; Fedora's rpm is stricter than Debian's).
  Change the weekday to `Tue`. Keep the entry's date fixed; do not compute it at build time.

With that one change every test in `linux_rpm.rs` passed locally against a real rpm.

## What to do

1. Fix the weekday in `drydock.spec`. Nothing else in the script or spec is known to be wrong.
2. If rpm and rpmbuild exist where you run (`command -v rpmbuild`), run
   `cargo test -p drydock --test linux_rpm` and confirm all 10 tests pass. If they are
   missing, the build tests skip; say so in your report. Do not install packages system-wide.
3. **In your report print the exact panic text of any failing test**, not just the target name:
   the CI log showed only the target, which is why this took a reproduction.
4. Do not weaken or delete assertions. The test file is frozen; if you think a test is wrong,
   say which one and why in the report.

## Tests (frozen)

`app/crates/drydock/tests/linux_rpm.rs`:
- new `changelog_entry_has_a_real_weekday` (runs everywhere, no rpm): fails until the weekday is fixed;
- `built_with_guide` now also asserts the build's stderr has no `bogus date`;
- directory entries accepted in `owner_modes_and_digests_come_from_the_staged_tree`.

## Deb check (done, nothing to change)

`linux_deb.rs` builds with `dpkg-deb` and uses `dpkg-shlibdeps` when present, falling back to a
fixed list otherwise (build-deb.sh around line 150, test around line 221). The same CI run
reported only `linux_rpm` as failed, so `linux_deb` passed on the runner, where both tools exist.
No change.

## Where to look

- `app/packaging/linux/drydock.spec`: the `%changelog` line.
- `app/crates/drydock/tests/linux_rpm.rs`: `changelog_entry_has_a_real_weekday`, `weekday`, `built_with_guide`, `dump`.
- `app/packaging/linux/build-rpm.sh`: how rpmbuild is called (`define_args`).
