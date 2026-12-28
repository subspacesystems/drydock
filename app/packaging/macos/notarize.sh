#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Has Apple notarize a signed .dmg, staples the ticket to it and checks the result.
# See docs/specs/m18-mac-notarize.md.
#
# Usage: notarize.sh DMG
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: notarize.sh DMG

Submits DMG to Apple's notary, waits for the result, staples the ticket, validates it
and checks the image with Gatekeeper. Needs APPLE_API_KEY_P8 (the .p8 key file's
contents), APPLE_API_KEY_ID and APPLE_API_ISSUER_ID.
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

case ${1:-} in
    -h | --help)
        usage
        exit 0
        ;;
esac

if [ $# -ne 1 ] || [ -z "$1" ]; then
    usage_error "notarize.sh: DMG is required"
fi
dmg=$1
case $dmg in
    *.dmg) ;;
    *) usage_error "notarize.sh: DMG must end in .dmg: $dmg" ;;
esac

# Everything the notary work needs is checked before any tool runs.
for name in APPLE_API_KEY_P8 APPLE_API_KEY_ID APPLE_API_ISSUER_ID; do
    if [ -z "${!name:-}" ]; then
        echo "notarize.sh: $name is not set" >&2
        exit 1
    fi
done
if [ ! -f "$dmg" ]; then
    echo "notarize.sh: DMG not found: $dmg" >&2
    exit 1
fi

work=
cleanup() {
    status=$?
    trap - EXIT
    if [ -n "$work" ] && [ -d "$work" ]; then
        rm -rf "$work"
    fi
    exit "$status"
}

# A bare mktemp -d ignores TMPDIR on a Mac, so give the template.
work=$(mktemp -d "${TMPDIR:-/tmp}/drydock-notarize.XXXXXX")
trap cleanup EXIT
key=$work/AuthKey.p8
(umask 077; printf '%s\n' "$APPLE_API_KEY_P8" >"$key")
# The key reaches no program from here on except through the file.
unset APPLE_API_KEY_P8

submit_status=0
answer=$(xcrun notarytool submit "$dmg" --key "$key" --key-id "$APPLE_API_KEY_ID" \
    --issuer "$APPLE_API_ISSUER_ID" --wait --timeout 45m --output-format json) || submit_status=$?
if [ -n "$answer" ]; then
    printf '%s\n' "$answer"
fi
id=$(printf '%s\n' "$answer" | sed -n 's/.*"id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
status=$(printf '%s\n' "$answer" | sed -n 's/.*"status"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)

if [ "$submit_status" -ne 0 ] || [ "$status" != "Accepted" ]; then
    if [ -n "$id" ]; then
        xcrun notarytool log "$id" --key "$key" --key-id "$APPLE_API_KEY_ID" \
            --issuer "$APPLE_API_ISSUER_ID" || true
    fi
    exit 1
fi

xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"

assess_status=0
assess=$(spctl --assess --type open --context context:primary-signature --verbose=4 "$dmg" 2>&1) || assess_status=$?
if [ -n "$assess" ]; then
    printf '%s\n' "$assess" >&2
fi
if [ "$assess_status" -ne 0 ] ||
    ! printf '%s\n' "$assess" | grep -Fqx 'source=Notarized Developer ID'; then
    echo "notarize.sh: Gatekeeper did not accept the notarized image: $dmg" >&2
    exit 1
fi
