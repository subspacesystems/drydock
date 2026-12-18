# m14-library-url: the official library URL

The official library is served from `https://drydock-library.subspacesystems.com`. The app still
points at an older host.

## What to do
- Set `OFFICIAL_LIBRARY_URL` in `app/crates/drydock/src/library_source.rs` to exactly
  `"https://drydock-library.subspacesystems.com"`: https, no trailing slash. It is the only
  place the address is written in the sources (the test `the_official_url_is_written_once_in_the_app_sources`
  checks that); do not add another literal.
- Replace any other use of the old host (`library.subspacesystems.com`) in the app's sources or
  test fixtures. There should be none besides the constant.
- Do NOT write the host in `docs/library-protocol.md` or the user guide; they deliberately name no server.

## Tests
`app/crates/drydock/tests/library_source.rs::the_official_url_is_the_drydock_library_host` pins the
exact value. The existing tests in `library_source.rs` and `library_choice.rs` must keep passing.

## Where to look
- `show OFFICIAL_LIBRARY_URL` (library_source.rs)
- `app/crates/drydock/tests/library_source.rs`, `tests/library_choice.rs`
