# Maintaining and releasing Drydock

For maintainers. Contributors only need [CONTRIBUTING.md](../CONTRIBUTING.md).

## Where the code lives

Subspace Systems' own Git server is the source of truth. It push-mirrors `main` and the tags to
[github.com/subspacesystems/drydock](https://github.com/subspacesystems/drydock), where issues,
pull requests, CI and releases live.

A push mirror overwrites GitHub with the source repository. So:

- **Don't merge pull requests with GitHub's Merge button**, and don't push branches or tags to
  GitHub directly. The next mirror push replaces `main` and deletes anything that isn't in the
  source repository.
- **To merge a pull request**, fetch it into the source repository, merge it there and push. The
  mirror brings the merge to GitHub, and GitHub marks the pull request as merged because its
  commits are now on `main`:

  ```sh
  git fetch https://github.com/subspacesystems/drydock.git pull/123/head:pr-123
  git merge --no-ff pr-123     # after review, CI green and the CLA signed
  git push origin main
  ```

## CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request. Its Linux job runs
the same gates as Drydock's own test oracle:

- formatting, clippy and the tests, including the real-window tests on Xvfb and rendering on Mesa's
  software Vulkan;
- clippy for the Windows target;
- the installer script;
- the dependency license policy.

The advisories job checks RustSec separately, because a new advisory can fail it without any code
change. The Windows job builds the program and runs the tests that need no graphics adapter.

The macOS job runs separately from `ci.yml` on pushes to `main` that change the Mac packaging
(`app/packaging/macos/**`) or `.github/workflows/macos.yml`, and by hand. Otherwise
`.github/workflows/macos-retry.yml` checks every 30 minutes and starts it about every 6 hours if
main's current commit has not been run; it also re-runs a run that got no runner, up to 5 attempts
in total. To start one by hand, run `gh workflow run macos.yml`, or choose **Run workflow** on the
Actions tab for the macOS workflow. `.github/workflows/macos.yml` builds and tests on an Apple
silicon runner, renders the UI screenshot set, and builds, mounts and checks the universal `.dmg`;
it opens a `.drydock` file through the system with the built app once closed and once running, and
keeps the image as the `drydock-macos-universal-dmg` artifact. Both artifacts can be downloaded
from the workflow run page: the image as `drydock-macos-universal-dmg` and the screenshots (the
PNGs and `index.md`) as `macos-screenshots`. That image is unsigned, so Gatekeeper refuses it by
default: it is for testing, not for users.

## Update signing key

Windows builds check for updates at
`https://github.com/subspacesystems/drydock/releases/latest/download/manifest`. Each release's
`manifest` names the installer's size and SHA-256. Its `manifest.sig` is an Ed25519 signature of
the manifest, and the program checks it against the public key built into it. The private key
never goes to GitHub, so a compromised GitHub account can't push an update.

Mac builds check
`https://github.com/subspacesystems/drydock/releases/latest/download/manifest-mac`, and its
`manifest-mac.sig` is an Ed25519 signature of that manifest with the same key. The mac job gets
`DRYDOCK_UPDATE_URL` (the manifest-mac address) and `DRYDOCK_UPDATE_KEY` (the repository variable
named above) built in. Mac updates also require the new program to be signed by the same Apple
team as the installed one, so there is no `DRYDOCK_UPDATE_SIGNER` for it.

To make the key pair, once, on a trusted Linux machine:

```sh
cd app
cargo run --release -p drydock-release -- keygen ~/drydock-update-key   # prints the public key
```

- Keep the private key file offline, with a backup. Anyone who has it can sign updates that
  every installed copy will accept.
- On GitHub, set the repository variable (Settings > Secrets and variables > Actions >
  Variables) `DRYDOCK_UPDATE_KEY` to the printed public key. It's public, and it is not a secret.
  The Release workflow refuses to build without it, because a build without it would carry the
  test key in `app/packaging/update-key.pub`, whose private half is in the tests.

The key built into installed copies can't be changed without users reinstalling, so losing the
private key ends automatic updates for every copy that has it.

## Making a release

1. Set `version` under `[workspace.package]` in `app/Cargo.toml` to the new version, commit and
   push.
2. Tag the commit and push the tag to the source repository:
   `git tag -a v0.13.0 -m "Drydock 0.13.0" && git push origin v0.13.0`. The mirror brings the
   tag to GitHub.
3. On GitHub, `.github/workflows/release.yml` builds:
   - the Windows installer, cross-compiled with `app/packaging/release.sh`, with the update URL
     and public key built in;
   - a Linux build, `drydock-X.Y.Z-linux-x86_64.tar.gz`, with the user guide;
   - the Linux packages, `drydock_X.Y.Z_amd64.deb` and `drydock-X.Y.Z-1.x86_64.rpm` (see
     "Linux packages" below);
   - `drydock-X.Y.Z-macos-universal.dmg`, signed, notarized and stapled (Apple silicon and
     Intel), with the Mac update URL and public key built in;
   - `SHA256SUMS` for the files above; the `mac-attach` job adds the `.dmg` and its line to the
     list.

   It puts them on a **draft** release. Drafts are visible only to maintainers. The draft holds
   the Windows and Linux files first, so it can appear while the mac job is still running or
   waiting for approval; the `mac-attach` job then adds the `.dmg`, its `SHA256SUMS` line and the
   macOS sentence to the notes. Do not publish until the `.dmg` is on the draft.

   The Windows and mac jobs wait for approval first, because they code-sign (see "Code signing"
   below). GitHub emails the reviewers. Open the run and choose **Review deployments > Approve and
   deploy**.

   If the mac job got no runner (GitHub cancels a job that waits for one after 15 minutes) or
   failed for a passing reason, choose **Re-run failed jobs** on the run and approve the mac job
   again: `mac-attach` then adds the image to the draft. Do not use **Re-run all jobs**: the check
   step skips a tag that already has a release. The one exception is `attach-dmg.sh`'s "no
   SHA256SUMS" error: delete the draft release first, then **Re-run all jobs**. A failure of the
   mac job leaves the Windows and Linux files and the draft as they are.

   The mirror sometimes delivers a tag twice, which starts two runs. The second one skips its build
   and names the first in a notice. If a release fails, re-run the first run, not the skipped one;
   a fix to the workflow or its scripts needs a new version, because a run uses the tag's files.
4. Check the draft: write the release notes, and try the installer if the release warrants it.
5. Sign and publish. Subspace does this with the **Sign and publish release** button on its Slipway
   dashboard. The button does not run the script below: it runs its own copy of the same steps
   (`actions/sign-release.sh` in the private repository), so that the update key never reaches
   code from this one. **A change to what the script does needs the same change there.** The
   button has no `--without-mac`: use the script for that.

   By hand, where the private key is:

   ```sh
   DRYDOCK_UPDATE_SIGNING_KEY=$(cat ~/drydock-update-key) app/packaging/sign-github-release.sh 0.13.0
   ```

   The script:
   - downloads the draft's installer and checks it against `SHA256SUMS`;
   - refuses to continue if the draft has no `.dmg`, so a release is not published without the
     Mac image by accident: if the `mac` job failed, **Re-run failed jobs** on the run, wait for
     the `.dmg` to appear on the draft, then run the script again; or pass `--without-mac` to
     publish without it (a note says Mac copies get no update from that release);
   - signs a manifest for it;
   - when the draft also carries `drydock-X.Y.Z-macos-universal.dmg` (with or without
     `--without-mac`), checks the image against `SHA256SUMS`, signs a manifest for it and signs
     and uploads `manifest-mac` and `manifest-mac.sig` too;
   - uploads `manifest` and `manifest.sig`;
   - publishes the release as the latest;
   - checks that the update URL serves the new manifest, and the Mac update URL serves the new
     `manifest-mac` when there is one.

   It needs `gh`, signed in to an account that can edit the repository's releases. Pass
   `--dry-run` to stop before uploading, and `--without-mac` to publish a draft that has no
   `.dmg`.

Installed copies find the new version within a day: they check 20 seconds after starting and then
every 24 hours.

`app/packaging/publish.sh` publishes to a Gitea server's releases instead. It isn't used for public
releases, because our Gitea requires sign-in to download.

## Linux packages

Every release also carries one `.deb` and one `.rpm`. The Release workflow's **packages** job builds
both on a clean Ubuntu 24.04 runner: it builds `drydock` and the guide, then runs
`app/packaging/linux/build-deb.sh` and `build-rpm.sh` from the same directory. Both pack the file
tree that `stage.sh` (same directory) lays out: the program under `/usr/bin`, the desktop entry
and icons, and the guide and licences under `/usr/share/doc/drydock`. The outputs are
`drydock_X.Y.Z_amd64.deb` and `drydock-X.Y.Z-1.x86_64.rpm`. The deb's dependencies are derived
with `dpkg-shlibdeps` from the binary built on that runner, so the job builds them itself instead
of repacking the tarball build.

### How they are published

The draft job uploads both packages to the draft release, and `SHA256SUMS` lists them too. The
draft holds the Windows and Linux files first and may appear while the mac job is still running
or waiting for approval; the `mac-attach` job then adds the notarized `.dmg` and its
`SHA256SUMS` line. Step 5 of "Making a release" publishes the release, and the packages go out
with the rest. They are not signed by the update key: Linux copies never check for updates.

### Install tests

The Release workflow's **install-test** job installs each package, runs `drydock --version` and
removes it again, in `ubuntu:24.04`, `debian:stable` and Fedora containers (the latest and 44),
with `app/packaging/linux/install-test.sh`. Container images are set up to leave out documentation
when they install a package, which a normal system isn't, so the script turns that off: the guide
and `LICENSE` are among the files it checks.

### Building by hand

To build the packages yourself, from `app/`:

```sh
cargo build --release -p drydock
cargo run --release -p drydock-guide -- ../docs/guide guide
packaging/linux/build-deb.sh --version X.Y.Z --binary target/release/drydock --guide guide --out dist
packaging/linux/build-rpm.sh --version X.Y.Z --binary target/release/drydock --guide guide --out dist
```

`build-deb.sh` needs `dpkg-deb` and `build-rpm.sh` needs `rpmbuild`; `--guide` is optional. The
scripts print the path of each package they wrote.

### Not offered

Flatpak, Snap, AppImage and a hosted apt or dnf repository are not offered.

## Code signing

The Release workflow signs `drydock.exe`, the uninstaller and the installer with
[Azure Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/). The
certificate names Subspace Systems LLC. Signing is separate from the update key: Windows checks
the code signature, and Drydock checks the update manifest's signature.

Official builds name the publisher (Subspace Systems LLC), and the updater refuses an installer
whose code signature is not issued to that name. A channel file for testing can leave out
`signer` (or name another publisher) to skip that check.

- `release.sh` signs when `DRYDOCK_SIGN_COMMAND` names a program that signs, in place, each file
  given to it. It signs `drydock.exe` before packing it. makensis runs the same command on the
  uninstaller before packing that (`!uninstfinalize` in `drydock.nsi`), and `release.sh` then
  signs the installer. Without the variable the build is unsigned and says "signing skipped".
- `app/packaging/sign-azure.sh` is that program for releases. It runs
  [jsign](https://ebourg.github.io/jsign/) with an access token from the Azure CLI. Every
  signature is timestamped, because the certificates last three days.
- The workflow's windows job runs in the GitHub environment **release**, which requires a
  maintainer's approval. It signs in to Azure with OIDC through a federated credential that
  trusts only that environment, so no Azure secret is stored on GitHub.

The Azure side:
- **Account:** `subspace-signing`, in West US 2 (`wus2.codesigning.azure.net`).
- **Certificate profile:** `subspace-public` (Public Trust). It has its own resource group.
- **App registration:** holds the federated credential.
  - Issuer: GitHub.
  - Subject: `repo:subspacesystems@215106533/drydock@1464992125:environment:release`. The repository
    was created after GitHub switched new repositories to subjects with the immutable owner and
    repository IDs (July 2026), so the IDs are part of it. They don't change if the repository is
    renamed or moved.
- **Role:** the app has "Artifact Signing Certificate Profile Signer" on the account.

The GitHub side is the **release** environment:
- **Protection:** required reviewers, and deployments limited to tags `v*`.
- **Variables:** `AZURE_CLIENT_ID` and `AZURE_TENANT_ID`.

A new publisher has no SmartScreen reputation yet, so Windows may still warn for a while after
the first signed releases.

To check a signed file on Windows, open its Properties > Digital Signatures. The signer should be
Subspace Systems LLC, with a timestamp.

### macOS

The Release workflow's **mac** job builds the universal `.dmg` on a Mac, signs `Drydock.app` and
the image with the project's Developer ID certificate, has Apple notarize it, staples the ticket
to the image and checks it with Gatekeeper. Like the windows job it runs in the **release**
environment. The certificate comes from that environment's three secrets: `MACOS_CERT_P12` holds
the `.p12` file in base64, `MACOS_CERT_PASSWORD` its password and `APPLE_TEAM_ID` the team the
certificate was issued to. Notarization uses that environment's three other secrets:
`APPLE_API_KEY_P8` holds the `.p8` key file's contents, `APPLE_API_KEY_ID` its key ID and
`APPLE_API_ISSUER_ID` the issuer ID. The `mac-attach` job adds the notarized, stapled image to
the draft release, with its `SHA256SUMS` line and the macOS sentence in the notes. If the notary
rejects it, the notary log is in the job's output. A failure of the mac job leaves the Windows
and Linux files and the draft as they are; if mac got no runner or failed for a passing reason,
**Re-run failed jobs** on the run adds the image to the draft afterwards (see "Making a
release").
