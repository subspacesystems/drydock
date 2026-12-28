#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Signs one .app or .dmg and verifies the result. See docs/specs/m18-mac-sign.md.
#
# Usage: sign.sh PATH
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: sign.sh PATH

Signs one .app folder or one .dmg file with the project's Developer ID
certificate and verifies the signature: the team, the chain and a secure
timestamp (and the hardened runtime flag for a .app).

This is what DRYDOCK_MAC_SIGN_COMMAND points at; see dmg.sh.

Needs DRYDOCK_SIGN_IDENTITY (the identity's hash), DRYDOCK_SIGN_KEYCHAIN and
APPLE_TEAM_ID.
EOF
}

case ${1:-} in
    -h | --help)
        usage
        exit 0
        ;;
esac

if [ $# -ne 1 ] || [ -z "$1" ]; then
    echo "sign.sh: exactly one PATH argument is needed" >&2
    usage >&2
    exit 2
fi
path=$1

case $path in
    *.app) kind=app ;;
    *.dmg) kind=dmg ;;
    *)
        echo "sign.sh: not a .app or a .dmg: $path" >&2
        exit 2
        ;;
esac

for name in DRYDOCK_SIGN_IDENTITY DRYDOCK_SIGN_KEYCHAIN APPLE_TEAM_ID; do
    if [ -z "${!name:-}" ]; then
        echo "sign.sh: $name is not set" >&2
        exit 1
    fi
done

if [ "$kind" = app ] && [ ! -d "$path" ]; then
    echo "sign.sh: not a folder: $path" >&2
    exit 1
fi
if [ "$kind" = dmg ] && [ ! -f "$path" ]; then
    echo "sign.sh: not a file: $path" >&2
    exit 1
fi

# Sign, without --deep: the bundle's inner files were signed by their builders.
if [ "$kind" = app ]; then
    codesign --force --options runtime --timestamp \
        --keychain "$DRYDOCK_SIGN_KEYCHAIN" --sign "$DRYDOCK_SIGN_IDENTITY" "$path"
else
    codesign --force --timestamp \
        --keychain "$DRYDOCK_SIGN_KEYCHAIN" --sign "$DRYDOCK_SIGN_IDENTITY" "$path"
fi

if [ "$kind" = app ]; then
    codesign --verify --strict --deep --verbose=2 "$path"
else
    codesign --verify --strict --verbose=2 "$path"
fi

# Read the signature back and require what we asked for. It prints to stderr.
work=$(mktemp -d "${TMPDIR:-/tmp}/drydock-check.XXXXXX")
trap 'rm -rf "$work"' EXIT
codesign --display --verbose=4 "$path" >"$work/display" 2>&1

if ! grep -qx "TeamIdentifier=$APPLE_TEAM_ID" "$work/display"; then
    echo "sign.sh: no TeamIdentifier=$APPLE_TEAM_ID line in the signature of $path" >&2
    exit 1
fi
if ! grep -q '^Authority=Developer ID Application:' "$work/display"; then
    echo "sign.sh: the signature of $path has no Authority=Developer ID Application: chain" >&2
    exit 1
fi
if ! grep -q '^Timestamp=' "$work/display"; then
    echo "sign.sh: the signature of $path has no secure timestamp" >&2
    exit 1
fi
if [ "$kind" = app ]; then
    flags=$(sed -n 's/.*flags=\([^ ]*\).*/\1/p' "$work/display" | head -n 1)
    inner=${flags#*(}
    inner=${inner%%)*}
    case ",$inner," in
        *,runtime,*) ;;
        *)
            echo "sign.sh: the signature of $path has no hardened runtime flag" >&2
            exit 1
            ;;
    esac
fi