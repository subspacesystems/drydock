#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Adds the notarized .dmg to an existing draft release, with its SHA256SUMS line and the macOS
# sentence in the release notes. See docs/specs/m18-mac-release-rerun.md.
#
# Usage: attach-dmg.sh VERSION DMG
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: attach-dmg.sh VERSION DMG

Adds DMG, the image drydock-VERSION-macos-universal.dmg, to the draft release vVERSION:
the image itself, its line in the release's SHA256SUMS and the macOS sentence in the
notes. Needs GH_REPO and GH_TOKEN. Changes nothing unless the release is a draft whose
SHA256SUMS lists the other files.
EOF
}

if [ $# -ne 2 ] || [ -z "$1" ] || [ -z "$2" ]; then
    echo "attach-dmg.sh: VERSION and DMG are required" >&2
    usage >&2
    exit 2
fi
version=$1
dmg=$2
dmg_name=${dmg##*/}
if [ ! -f "$dmg" ]; then
    echo "attach-dmg.sh: DMG not found: $dmg" >&2
    exit 1
fi
if [ "$dmg_name" != "drydock-$version-macos-universal.dmg" ]; then
    echo "attach-dmg.sh: DMG must be named drydock-$version-macos-universal.dmg: $dmg" >&2
    exit 1
fi

tag=v$version
mac_note="macOS: download $dmg_name and drag Drydock to Applications."

work=$(mktemp -d "${TMPDIR:-/tmp}/drydock-attach.XXXXXX")
trap 'rm -rf "$work"' EXIT

if ! draft=$(gh release view "$tag" --json isDraft --jq .isDraft) ||
    [ "$draft" != true ]; then
    echo "attach-dmg.sh: release $tag is not a draft; not changing it" >&2
    exit 1
fi

# Only a list that is really missing calls for a new draft; a failed request stops here with gh's
# own error, and running the job again is enough.
assets=$(gh release view "$tag" --json assets --jq '.assets[].name')
if ! grep -Fxq SHA256SUMS <<<"$assets"; then
    echo "attach-dmg.sh: the draft release has no SHA256SUMS; delete the draft release $tag and use \"Re-run all jobs\"" >&2
    exit 1
fi
gh release download "$tag" --pattern SHA256SUMS --dir "$work"
# The old lines for every other file, unchanged and in order; the DMG's own line comes last.
awk -v name="$dmg_name" '
    { line = $0; sub(/^[^[:space:]]+[[:space:]]+/, "", line); if (line != name) print }
' "$work/SHA256SUMS" >"$work/others"
if [ ! -s "$work/others" ]; then
    echo "attach-dmg.sh: the draft's SHA256SUMS has no line for any other file; delete the draft release $tag and use \"Re-run all jobs\"" >&2
    exit 1
fi
sum=$(cd "$(dirname -- "$dmg")" && sha256sum -- "$(basename -- "$dmg")")
mkdir "$work/upload"
{ cat "$work/others"; printf '%s\n' "$sum"; } >"$work/upload/SHA256SUMS"

gh release upload "$tag" "$dmg" --clobber
gh release upload "$tag" "$work/upload/SHA256SUMS" --clobber

gh release view "$tag" --json body --jq .body >"$work/body"
if ! grep -Fq -- "$mac_note" "$work/body"; then
    { cat "$work/body"; printf '\n%s\n' "$mac_note"; } >"$work/notes"
    gh release edit "$tag" --notes "$(cat "$work/notes")"
fi
echo "attached $dmg_name to $tag"
