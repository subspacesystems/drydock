# m14-ci-deny-install: the advisories job installs cargo-deny when the cached binary exists

CI run 49801662276 (ci.yml on main, job `advisories`, step `cargo-deny`) failed. `actions/cache` restored
`~/.cargo/bin/cargo-deny`, but the probe `cargo deny --version | grep -qF "$CARGO_DENY_VERSION"` goes through the
rustup `cargo` proxy. The job runs in `app/`, whose `rust-toolchain.toml` pins a toolchain the runner did not
have, so the probe failed, `cargo install` ran, and it died with "binary cargo-deny already exists in destination".
It fails on every cache hit.

## Change (only `.github/workflows/ci.yml`, the `advisories` job)

1. Add a step before the `cargo-deny` step, copied from the windows job:
   `run: rustup show active-toolchain || rustup toolchain install` (name it like the windows one:
   "Rust toolchain (app/rust-toolchain.toml)").
2. The probe runs the cached binary itself, with no cargo proxy:
   `"$HOME/.cargo/bin/cargo-deny" --version 2>/dev/null | grep -qF "$CARGO_DENY_VERSION"`.
3. The install gets `--force`: `cargo install --locked --force cargo-deny --version "$CARGO_DENY_VERSION"`,
   so a stale or unrunnable cached binary is replaced.

Keep unchanged: the cache step (path `~/.cargo/bin/cargo-deny`, key), the `CARGO_DENY_VERSION` pin, and the
`advisories` step. Never add advisory ignores.

## Tests

`app/crates/drydock-release/tests/ci_workflow.rs` (frozen) reads the advisories job's text and checks the four
points above. It cannot run GitHub Actions: the real proof is the next main run's advisories job
(`gh run list -w ci.yml`). Do not edit the test.

## Where to look

- `.github/workflows/ci.yml`: the `advisories` job (~lines 111-130) and the `windows` job's "Rust toolchain" step.
- `app/crates/drydock-release/tests/ci_workflow.rs`: `advisories_job`, the four tests.
