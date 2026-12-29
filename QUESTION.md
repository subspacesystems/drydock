# m18-mac-release-rerun: the frozen `mac_sign.rs` and the merged `mac_update.rs` contradict each other; one of the two tests cannot pass

This task's implementation is done and was green (commit 53c7a790): `draft` no longer needs
`mac`, the new `mac-attach` job adds the `.dmg`, its `SHA256SUMS` line and the macOS note to
the draft that is already there via `packaging/macos/attach-dmg.sh`, and `docs/releasing.md`
matches the spec.

The review blocked on `app/crates/drydock/tests/mac_sign.rs` differing from the spec commit
f00af1549d. The only difference came from the dependency merge 1207c653: main had brought in
m18-mac-update, whose skeleton commit 48e2dfd2 deleted one line from this frozen file:

    assert!(!text.contains("DRYDOCK_UPDATE"));
    (in the_release_workflow_has_a_mac_job_behind_the_release_environment)

I restored the file to the spec commit's exact content (commit a7ad2f11). That makes the test
above fail:

    FAILED the_release_workflow_has_a_mac_job_behind_the_release_environment (mac_sign.rs:498)
        assertion failed: !text.contains("DRYDOCK_UPDATE")

The reason is that the merged m18-mac-update work added these to the `mac` job's `env`
(`.github/workflows/release.yml`, lines 297-298):

    DRYDOCK_UPDATE_URL: https://github.com/${{ github.repository }}/releases/latest/download/manifest-mac
    DRYDOCK_UPDATE_KEY: ${{ vars.DRYDOCK_UPDATE_KEY }}

and m18-mac-update's own frozen test requires those lines to stay:

    app/crates/drydock/tests/mac_update.rs,
    the_mac_release_is_built_to_update_itself_from_the_mac_manifest (lines 618-628)
    asserts the `mac` job contains the DRYDOCK_UPDATE_URL .../manifest-mac line and the
    DRYDOCK_UPDATE_KEY line.

Both files are frozen acceptance tests I must not edit, and both test helpers read the same
section of `.github/workflows/release.yml` — the lines of job `mac` with comments filtered
(`mac_sign.rs`'s `job("mac")` and `mac_update.rs`'s `workflow_job("mac")`; the env lines are
indented six spaces, so both include them). `mac_sign.rs` forbids the substring
`DRYDOCK_UPDATE` there while `mac_update.rs` requires the `DRYDOCK_UPDATE_URL: ...` line
there. No `.github/workflows/release.yml` can satisfy both, so with the frozen `mac_sign.rs`
restored `cargo test --workspace` cannot be green; with the merged `mac_sign.rs` (assertion
removed, as main has it) everything is green but the frozen file differs from this task's
spec commit. m18-mac-update is already merged and accepted on main, so its side cannot be
the one this task changes either.

I stopped here as the rules require. With the restored `mac_sign.rs` everything else passes:
`--test mac_sign` 8 of 9 (only the test above fails), `--test mac_notarize` 21 pass,
`it t_linux_pkg_ci::` 13, `it t_mac_docs::` 7, `it t_pkg_docs::` 9, `it t_release_script::` 41,
`it t_mac_update::` 18 and `-p drydock-guide` 77 all pass; `cargo fmt --all --check` is clean.

Suggested resolutions (the orchestrator's choice):
- Accept the merged `mac_sign.rs` for this task (the dependency merge legitimately updated
  the frozen file, as main has it), keeping this task's `needs` change; or
- Re-cut this task's spec commit against current main, so its `mac_sign.rs` matches main's
  (no `DRYDOCK_UPDATE` assertion) before the next attempt.