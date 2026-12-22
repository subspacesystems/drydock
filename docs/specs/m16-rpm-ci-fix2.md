# m16-rpm-ci-fix2: rpmbuild must not write into the caller's HOME

CI run 51005386428 (ci.yml, job linux, commit fb0d50d1) still fails `linux_rpm`, after the
changelog weekday fix. The failing assertion, from the job's annotations:

```
thread 'building_leaves_nothing_behind_and_works_without_a_guide' panicked at
crates/drydock/tests/linux_rpm.rs:353:5: assertion `left == right` failed  left: 1  right: 0
```

Line 353 is `assert_eq!(read_dir(&home).count(), 0)`: on the GitHub runner (Ubuntu 24.04, rpm 4.18)
`rpmbuild` creates one entry under `$HOME` (the test passes a fresh empty HOME). The worker
image has no rpm, so this never showed here. The test is right: a packaging script must not
litter the user's home (a `~/.rpmmacros` there would also change the build).

## What to do

In `app/packaging/linux/build-rpm.sh`, once the temporary `$work` dir exists, give rpmbuild a
private home inside it and export it, so every rpm tool the script runs sees it:

```bash
mkdir -p "$work/home"
export HOME="$work/home"
```

The trap already removes `$work`. Do this before the `rpmbuild` call; paths the script
resolved earlier (`binary`, `guide`, `out`) are already absolute, so nothing else changes.
Do not change `drydock.spec`, `stage.sh`, the other tests or the workflow.

## Tests (frozen)

`app/crates/drydock/tests/linux_rpm.rs`:
- new `rpmbuild_never_sees_the_callers_home` (runs everywhere, no rpm): puts a stand-in
  `rpmbuild` first on PATH that writes into `$HOME` and produces a fake rpm under the given
  `_topdir`; fails until the script sets its own HOME. The existing
  `building_leaves_nothing_behind_and_works_without_a_guide` covers the real rpmbuild where it exists.

If `rpmbuild` exists where you run, also run `cargo test -p drydock --test linux_rpm` and print
the exact panic text of any failure. Do not weaken assertions.

## Where to look

- `app/packaging/linux/build-rpm.sh`: `work=$(mktemp -d)`, the trap, `define_args`, the `rpmbuild` call.
- `app/crates/drydock/tests/linux_rpm.rs`: `rpmbuild_never_sees_the_callers_home`, `building_leaves_nothing_behind_and_works_without_a_guide`, `build`.
