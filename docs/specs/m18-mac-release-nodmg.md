# m18-mac-release-nodmg: do not publish a release without the Mac image by accident

Issue #80. The draft release now appears before the Mac `.dmg` is attached to it, so running
`app/packaging/sign-github-release.sh` too early would publish a release that Mac copies get no
update from. Today the script only prints a note and carries on.

## Behaviour

"The draft has no `.dmg`" means what it means today: `drydock-VERSION-macos-universal.dmg` is
neither among the release's assets nor named in its `SHA256SUMS`.

- **No `.dmg`, no `--without-mac`** (with or without `--dry-run`): print a message to stderr and
  exit non-zero. Nothing is signed, uploaded or published. The message says:
  - the draft has no `.dmg` (use the words `no .dmg`);
  - if the workflow's Mac job failed, run it again with `Re-run failed jobs` (those words), wait
    for the `.dmg` to appear on the draft, then run this script again;
  - or pass `--without-mac` to publish without it.
- **No `.dmg`, `--without-mac`**: as today without a `.dmg`: a note containing `no .dmg` saying
  Mac copies get no update, then sign, upload and publish the Windows manifest only.
- **A `.dmg`, `--without-mac`**: the flag changes nothing. `manifest-mac` is signed and uploaded
  as usual.
- A `.dmg` listed in `SHA256SUMS` but not on the release, or on the release but not listed,
  still stops the script, with or without the flag.

## Also change

- The script's `usage` text (synopsis line and description) and its header comment name
  `--without-mac` and the refusal.
- `docs/releasing.md`, the "sign and publish" step of "Making a release" (step 5): say that the
  script refuses a draft without the `.dmg`, what to do then (re-run the failed `mac` job), and
  that `--without-mac` publishes without it. Say too that with a `.dmg` it also signs and uploads
  `manifest-mac` and `manifest-mac.sig`, which the step's list does not mention yet. The task
  `m18-mac-release-rerun` edits the same file and is merged before this one: keep its text.

The script must still run under macOS's bash 3.2 (`tests/mac_scripts.rs`). Do not change the
workflow.

## Tests

`app/crates/drydock/tests/sign_release_script.rs` (frozen; a module of `tests/it.rs`).

## Where to look

- `app/packaging/sign-github-release.sh`: `usage`, the argument `while` loop (an unknown `-` flag
  exits 2), and the `have_mac` block after the asset list. Refuse right after `have_mac` is set,
  before the first `cargo run`.
- `tests/sign_release_script.rs`: `Rig::new(name, dmg)`, `Rig::run`, `untouched`, `GH_STUB`.
- `docs/releasing.md`: "Making a release".
