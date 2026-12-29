#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

# Sign the update manifest for a draft GitHub release that the Release workflow built, add it to
# the release and publish the release (docs/releasing.md). When the draft also carries the Mac
# image drydock-VERSION-macos-universal.dmg, sign its manifest (manifest-mac) too. Refuse a draft
# with no .dmg unless --without-mac is passed, so a release is not published without the Mac
# image by accident. Run it where the private update key is, never on GitHub. Needs gh (signed in
# to an account that can edit the repository's releases), cargo, sha256sum and curl.

set -euo pipefail

usage() {
    cat <<'USAGE'
Usage: sign-github-release.sh [--repo OWNER/NAME] [--key-env NAME] [--dry-run] [--without-mac] VERSION

Download the draft release vVERSION's installer, check it against the release's SHA256SUMS,
sign a manifest for it with the private key in the environment variable NAME (default
DRYDOCK_UPDATE_SIGNING_KEY), upload manifest and manifest.sig, and publish the release as the
latest. When the draft also carries the Mac image drydock-VERSION-macos-universal.dmg, sign its
manifest-mac (and manifest-mac.sig) the same way and upload them too. Refuse a draft with no .dmg
unless --without-mac is passed. --repo defaults to subspacesystems/drydock. --dry-run signs and
prints the manifests but uploads and publishes nothing.
USAGE
}

repo=subspacesystems/drydock
key_env=DRYDOCK_UPDATE_SIGNING_KEY
dry_run=0
without_mac=0
version=

while [ $# -gt 0 ]; do
    case $1 in
        --repo) repo=${2:?--repo needs a value}; shift 2 ;;
        --repo=*) repo=${1#--repo=}; shift ;;
        --key-env) key_env=${2:?--key-env needs a value}; shift 2 ;;
        --key-env=*) key_env=${1#--key-env=}; shift ;;
        --dry-run) dry_run=1; shift ;;
        --without-mac) without_mac=1; shift ;;
        -h | --help) usage; exit 0 ;;
        -*) echo "unknown argument: $1" >&2; exit 2 ;;
        *)
            if [ -n "$version" ]; then
                echo "only one VERSION" >&2
                exit 2
            fi
            version=$1
            shift
            ;;
    esac
done

if ! [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]]; then
    echo "VERSION must look like 1.2.3 (got '$version')" >&2
    exit 2
fi
if ! [[ $repo =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]]; then
    echo "--repo must be owner/name" >&2
    exit 2
fi
if [ -z "${!key_env:-}" ]; then
    echo "the private update key is not in the environment variable $key_env" >&2
    exit 1
fi

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
app_dir=$(cd "$script_dir/.." && pwd)

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$@"
    else
        shasum -a 256 "$@"
    fi
}
tag=v$version
installer=drydock-$version-setup.exe
dmg=drydock-$version-macos-universal.dmg
base=https://github.com/$repo/releases

if [ "$(gh release view "$tag" --repo "$repo" --json isDraft --jq .isDraft)" != true ]; then
    echo "release $tag in $repo is not a draft; not changing it" >&2
    exit 1
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/drydock-sign.XXXXXX")
trap 'rm -rf "$work"' EXIT

gh release download "$tag" --repo "$repo" --dir "$work" --pattern "$installer" --pattern SHA256SUMS
(cd "$work" && grep -F "  $installer" SHA256SUMS | sha256 -c -)

# The release has a Mac image when the .dmg is among its assets or is named in its SHA256SUMS.
gh release view "$tag" --repo "$repo" --json assets --jq '.assets[].name' > "$work/assets.txt"
have_mac=0
if grep -Fx "$dmg" "$work/assets.txt" >/dev/null ||
    grep -F "  $dmg" "$work/SHA256SUMS" >/dev/null; then
    have_mac=1
fi

if [ "$have_mac" = 0 ] && [ "$without_mac" = 0 ]; then
    echo "the draft release has no .dmg ($dmg); refusing to publish without the Mac image." >&2
    echo "If the workflow's Mac job failed, run it again with Re-run failed jobs, wait for the .dmg to appear on the draft, then run this script again." >&2
    echo "Or pass --without-mac to publish without it." >&2
    exit 1
fi

(
    cd "$app_dir"
    cargo run --quiet --release --locked -p drydock-release -- sign \
        --key-env "$key_env" --version "$version" \
        --notes-url "$base/tag/$tag" --installer-url "$base/download/$tag/$installer" \
        "$work/$installer" "$work/out"
    cat "$work/out/manifest"
)
if [ "$have_mac" = 1 ]; then
    gh release download "$tag" --repo "$repo" --dir "$work" --pattern "$dmg"
    if ! grep -F "  $dmg" "$work/SHA256SUMS" >/dev/null; then
        echo "no SHA256SUMS line for $dmg" >&2
        exit 1
    fi
    (cd "$work" && grep -F "  $dmg" SHA256SUMS | sha256 -c -)
    (
        cd "$app_dir"
        cargo run --quiet --release --locked -p drydock-release -- sign --mac \
            --key-env "$key_env" --version "$version" \
            --notes-url "$base/tag/$tag" --installer-url "$base/download/$tag/$dmg" \
            "$work/$dmg" "$work/out"
        cat "$work/out/manifest-mac"
    )
else
    echo "no .dmg in the release; Mac copies get no update from this release"
fi

if [ "$dry_run" = 1 ]; then
    echo "dry run: not uploading or publishing"
    exit 0
fi

if [ "$have_mac" = 1 ]; then
    gh release upload "$tag" --repo "$repo" \
        "$work/out/manifest" "$work/out/manifest.sig" \
        "$work/out/manifest-mac" "$work/out/manifest-mac.sig"
else
    gh release upload "$tag" --repo "$repo" "$work/out/manifest" "$work/out/manifest.sig"
fi
gh release edit "$tag" --repo "$repo" --draft=false --latest

# The URLs built into the programs must now serve these manifests.
sleep 5
curl --silent --show-error --fail --location --output "$work/served" "$base/latest/download/manifest"
if ! cmp -s "$work/served" "$work/out/manifest"; then
    echo "published, but $base/latest/download/manifest does not serve the new manifest yet; check it" >&2
    exit 1
fi
if [ "$have_mac" = 1 ]; then
    curl --silent --show-error --fail --location --output "$work/served-mac" "$base/latest/download/manifest-mac"
    if ! cmp -s "$work/served-mac" "$work/out/manifest-mac"; then
        echo "published, but $base/latest/download/manifest-mac does not serve the new manifest-mac yet; check it" >&2
        exit 1
    fi
fi
echo "published $tag; $base/latest/download/manifest serves its manifest"
