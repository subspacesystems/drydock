# m17-test-corpus-split: corpus silhouettes per model, slow tests listed

The slowest test in the check compared every corpus model against its reference
screenshots in one function, one model after another.

## Already done in the spec commit

`app/crates/drydock-render/tests/corpus_render.rs` now has one test per model
folder, so nextest runs them side by side. Cases, thresholds and environment
variables are unchanged. Nothing is left to do there.

## To do

In `app/.config/nextest.toml`, for the default profile:

- report a test as slow once it has run for 30 seconds: `slow-timeout` with a
  `period` of `"30s"`, written as a table;
- set `final-status-level` to `"slow"`, so slow tests are listed again at the
  end of the run (failures are still listed);
- do **not** set `terminate-after` anywhere: no test may be killed for being
  slow.

Add a short comment saying what the two settings are for. Keep the window test
group, its override and the existing comments as they are.

Do not change any crate's `opt-level` or other build profile settings.

## Acceptance

`app/crates/drydock/tests/nextest_config.rs` passes:
`run-tests -p drydock --test nextest_config`.

## Where to look

- `app/.config/nextest.toml`
- `default_profile`, `config`, `a_test_running_past_30_seconds_is_reported_as_slow`
  and `slow_tests_are_listed_at_the_end_of_the_run` in `nextest_config.rs`
