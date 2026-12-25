# m17-test-packaging: faster deb and rpm tests

The packaging tests built packages from the 177 MB debug binary with full compression, many times
over. The tests now package a small stand-in program (`tests/pkg_common/mod.rs`) and set
`DRYDOCK_PKG_NO_COMPRESS=1`. This task makes the two package scripts honour that variable.

No behaviour changes for users: release and CI packages stay compressed.

## What to do

In `app/packaging/linux/`:

- `build-deb.sh`: when `DRYDOCK_PKG_NO_COMPRESS` is exactly `1`, call `dpkg-deb` with `-Znone`
  instead of `-Zxz`. Any other value, empty or unset: `-Zxz` as now.
- `build-rpm.sh`: when it is exactly `1`, pass `--define "_binary_payload w.ufdio"` to `rpmbuild`
  (add it to `define_args`). Otherwise pass nothing new, so rpm's default compression applies.
  `drydock.spec` does not need to change.
- The scripts run with `set -u`: read the variable as `${DRYDOCK_PKG_NO_COMPRESS:-}`.
- Mention the variable in each script's `usage` text, as one line saying it is for tests.

Do not set the variable in any workflow under `.github/`.

## Timings

On the build host (8 cores), test run only: `linux_deb` took 189.8 s when it packaged the real
binary. With the stand-in it takes 9.1 s with compression and 6.2 s without (a trial of this
change). `linux_rpm` was not timed: that host has no `rpmbuild`.

`linux_stage.rs` (under 4 s), `linux_rpm_home.rs` (fake `rpmbuild`) and `linux_pkg_ci.rs` (no
build) are cheap and stay as they were.

## Tests

Written and frozen, in `app/crates/drydock/tests/`:

- `linux_pkg_compress.rs` (new): with the variable set to `1` the package is at least as large as
  the 4 MiB stand-in; unset, empty or `0` it is under 1 MiB. The rpm case skips itself without
  `rpmbuild` and `rpm`.
- `linux_deb.rs`, `linux_rpm.rs`: the same checks as before, on the stand-in.

Run: `run-tests -p drydock --test linux_pkg_compress --test linux_deb --test linux_rpm`

## Where to look

- `app/packaging/linux/build-deb.sh`: `usage`, and the `dpkg-deb --root-owner-group -Zxz --build`
  line near the end.
- `app/packaging/linux/build-rpm.sh`: `usage`, and the `define_args` array before `rpmbuild -bb`.
- Test helpers: `stand_in`, `package_size`, `check`.
