#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Puts the Developer ID certificate in a temporary keychain and builds the signed .dmg.
# See docs/specs/m18-mac-sign.md.
#
# Usage: signed-dmg.sh DEST [dmg.sh options]
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: signed-dmg.sh DEST [dmg.sh options]

Builds the universal .dmg in DEST (see dmg.sh) signed with the project's
Developer ID certificate. The certificate is put in a temporary keychain, and
the keychain is removed whatever the result.

Needs MACOS_CERT_P12 (the .p12 in base64), MACOS_CERT_PASSWORD and
APPLE_TEAM_ID. Any further argument goes to dmg.sh unchanged.
EOF
}

case ${1:-} in
    -h | --help)
        usage
        exit 0
        ;;
esac

if [ $# -lt 1 ] || [ -z "$1" ]; then
    echo "signed-dmg.sh: DEST is required" >&2
    usage >&2
    exit 2
fi
dest=$1
shift

# Everything the certificate work needs is checked before `security` runs.
for name in MACOS_CERT_P12 MACOS_CERT_PASSWORD APPLE_TEAM_ID; do
    if [ -z "${!name:-}" ]; then
        echo "signed-dmg.sh: $name is not set" >&2
        exit 1
    fi
done

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

work=
keychain=
old_list=()

# Whatever happens, the keychain is gone, the search list is back and nothing is
# left behind, and the exit status stays the one of whatever failed.
cleanup() {
    status=$?
    trap - EXIT
    if [ -n "$keychain" ]; then
        security list-keychains -d user -s ${old_list[@]+"${old_list[@]}"} || true
        security delete-keychain "$keychain" || true
    fi
    if [ -n "$work" ] && [ -d "$work" ]; then
        rm -rf "$work"
    fi
    exit "$status"
}

# Remember the user's keychain search list: one quoted path per line, indented.
old_list_text=$(security list-keychains -d user | sed 's/^[[:space:]]*//; s/^"//; s/"$//')
while IFS= read -r line; do
    if [ -n "$line" ]; then
        old_list+=("$line")
    fi
done <<<"$old_list_text"

work=$(mktemp -d "${TMPDIR:-/tmp}/drydock-sign.XXXXXX")
keychain=$work/sign.keychain
trap cleanup EXIT

# A private keychain with a throwaway password, so the login keychain is untouched.
keychain_password=$(od -An -tx1 -N 24 /dev/urandom | tr -d ' \n')
security create-keychain "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"

(umask 077; printf '%s\n' "$MACOS_CERT_P12" | base64 --decode >"$work/cert.p12")
security import "$work/cert.p12" -k "$keychain" -P "$MACOS_CERT_PASSWORD" -T /usr/bin/codesign
rm -f "$work/cert.p12"

# Otherwise codesign asks for a dialog the first time it signs.
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain"

security list-keychains -d user -s "$keychain" ${old_list[@]+"${old_list[@]}"}

found=$(security find-identity -v -p codesigning "$keychain")
identity=$(printf '%s\n' "$found" | awk -v team="$APPLE_TEAM_ID" '
    index($0, "\"Developer ID Application:") && index($0, "(" team ")\"") { print $2; exit }')
if [ -z "$identity" ]; then
    echo "signed-dmg.sh: no Developer ID Application identity of $APPLE_TEAM_ID in the keychain" >&2
    exit 1
fi

# The certificate and its password reach no program from here on.
unset MACOS_CERT_P12 MACOS_CERT_PASSWORD
export DRYDOCK_SIGN_IDENTITY=$identity
export DRYDOCK_SIGN_KEYCHAIN=$keychain
export APPLE_TEAM_ID
export DRYDOCK_MAC_SIGN_COMMAND=$script_dir/sign.sh

# A child, not exec: the trap must still run after dmg.sh is done.
"$script_dir/dmg.sh" "$dest" ${1+"$@"}