# m14-update-publisher-check: run only installers signed by Subspace Systems LLC (#54)

After the updater has downloaded an installer and its size and SHA-256 match the signed
manifest, it must also check the installer's Windows code signature: valid, and issued to the
publisher the channel names. Only then is the state `Ready`. Otherwise the file is deleted.
The check is a hook, so Linux tests cover the logic with a fake; the Windows implementation
(`WinVerifyTrust`) cannot run on this host or in the oracle, but it must compile and pass
`winclippy`. Tyrel's Windows test covers it. Crate `drydock-update`; skeletons are on the branch.

## 1. Channel: `signer`

- `Channel` has a new field `signer: Option<String>` (already added; `parse` still ignores it).
- `Channel::parse` reads the optional key `signer = <name>` (value trimmed): once at most
  (`Duplicate("signer")`), non-empty and without control characters (`Invalid("signer")`).
  Absent gives `None`.
- `None` means "do not check the signature". That is for test and development channels only.
- The app's built-in channel takes its signer from the build: `update_ui::BUILT_IN_SIGNER` is
  `option_env!("DRYDOCK_UPDATE_SIGNER")` (already added; `built_in_channel` uses it). In
  `.github/workflows/release.yml`, set `DRYDOCK_UPDATE_SIGNER: Subspace Systems LLC` next to
  `DRYDOCK_UPDATE_URL` in the build job's `env`. In `docs/releasing.md` ("Code signing") add two or
  three sentences: official builds name the publisher, the updater refuses an installer not signed
  by it, and a channel file for testing can leave out `signer` (or name another publisher).

## 2. The hook

- `PublisherCheck = Arc<dyn Fn(&Path, &str) -> Result<(), String> + Send + Sync>`: the installer
  file and the expected signer; `Err` is a reason for the log (`eprintln!` with the
  `drydock-update:` prefix), never shown to the user.
- `Updater::with_publisher_check(self, check) -> Updater` replaces it. `Updater::new` sets the
  default: on Windows the real check (section 3), elsewhere none. A missing hook means no check
  even when the channel has a signer.
- `signer_name_matches(expected, actual) -> bool`: exact equality, case-sensitive, no trimming and no
  Unicode folding or normalization, never true when `expected` is empty. This is the only
  comparison the Windows code uses.

## 3. Where it runs in `Updater::download`

Run the hook only when the channel has a `signer` and the updater has a hook.

- **Fresh download:** after `verify_file_sha256` succeeds on the `.part` file and **before** the
  rename to `drydock-<version>-setup.exe`. A failed check deletes the `.part` file (and any final
  file of that name) and never reaches `Ready`.
- **File already in the download folder:** the existing shortcut (hash matches, no download) also runs
  the hook on that file before it is `Ready`; on failure delete it. No re-download in the same call.
- A hash failure never calls the hook.
- On failure the state follows the existing convention (`finish_failed_download`): a manual
  download gives `State::Failed("The downloaded installer is not signed by <signer>.")`
  (`<signer>` is the channel's name, so for the official channel
  "The downloaded installer is not signed by Subspace Systems LLC."); an automatic one goes to
  `State::Idle`. Either way log the hook's reason.
- `check()` keeping an already-`Ready` state for the same version stays as it is (the file was
  checked when it became `Ready`).

## 4. Windows implementation (`cfg(windows)`, new `src/winsign.rs`)

`pub fn check_publisher(path: &Path, signer: &str) -> Result<(), String>`, re-exported from
`lib.rs` under `#[cfg(windows)]`, used as the default in `Updater::new`. Style as `winhttp.rs`
and `winshell.rs`: `#![allow(unsafe_code)]` in the file, a `// SAFETY:` comment per unsafe block,
an RAII guard for what must be closed. Add `Win32_Security_WinTrust` and
`Win32_Security_Cryptography` (and whatever else the compiler asks for, such as
`Win32_Security`) to the `windows` features in `Cargo.toml`.

1. `WinVerifyTrust` with `WINTRUST_ACTION_GENERIC_VERIFY_V2`, `WINTRUST_DATA` for a file
   (`WTD_CHOICE_FILE`, `WINTRUST_FILE_INFO` with the wide path), `WTD_UI_NONE`,
   `WTD_REVOKE_WHOLECHAIN`, `WTD_STATEACTION_VERIFY`, `fdwRevocationChecks`-related provider
   flags as needed so a revoked or untrusted chain fails. Any non-zero result is an `Err` that
   names the code (hex). Always finish with `WTD_STATEACTION_CLOSE`, on every path.
2. While the state is open: `WTHelperProvDataFromStateData`, `WTHelperGetProvSignerFromChain`
   (signer 0, not a counter-signer), `WTHelperGetProvCertFromChain` give the signer's
   `CERT_CONTEXT`. Read its name with `CertGetNameStringW` and `CERT_NAME_SIMPLE_DISPLAY_TYPE`
   (the common name, else the organization), as a `String`.
3. `signer_name_matches(signer, &name)`, else `Err` naming both.
4. Do not pin a thumbprint: the certificates last three days (`docs/releasing.md`, Code
   signing). Signatures are timestamped, so `WinVerifyTrust` accepts them after the certificate
   expires; leave the lifetime-signing flags off.
5. Optional hardening, only if it stays small: open the file with `FILE_SHARE_READ` only and keep
   that handle open from the check to the launch. Skip it if it needs a new public API.

## Tests

`tests/update_publisher.rs` (frozen) covers the name comparison, the `signer` key, and the updater
with a fake hook: expected signer and complete file passed in, pass gives `Ready`, failure
deletes the file and gives the message (manual) or `Idle` (automatic), no signer means no call,
a hash failure means no call, an existing file is checked and deleted too. The two struct
literals of `Channel` in the other tests already have `signer: None`. Run
`run-tests -p drydock-update`. Check the Windows code compiles with the winclippy gate's
command if the target is installed; otherwise review it against the `windows` 0.62 signatures
(`show` on the crate in the registry).

## Where to look

- `Updater::download`, `Updater::finish_failed_download`, `Updater::new` (`src/updater.rs`)
- `PublisherCheck`, `signer_name_matches`, `Updater::with_publisher_check` (skeletons, `src/updater.rs`)
- `Channel`, `Channel::parse`, `ChannelError` (`src/channel.rs`)
- `verify_file_sha256` (`src/verify.rs`)
- `run_elevated` (`src/winshell.rs`) and `WinHttpTransport` (`src/winhttp.rs`): the `windows`-crate FFI style
- `update_ui::BUILT_IN_SIGNER`, `built_in_channel` (`crates/drydock/src/update_ui.rs`)
- Test helpers in `tests/update_publisher.rs`: `setup`, `recording_hook`, `available`, `names`
