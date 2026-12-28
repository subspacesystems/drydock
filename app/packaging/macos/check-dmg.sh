#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Mounts a built .dmg and checks it. See docs/specs/m18-mac-ci-dmg.md.
#
# Usage: check-dmg.sh DMG
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: check-dmg.sh DMG

Mount DMG read-only, check the Drydock.app bundle inside it and run its
--version, then detach it again.
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

dmg=
dmg_set=0
while [ $# -gt 0 ]; do
    case $1 in
        -h | --help)
            usage
            exit 0
            ;;
        -*)
            usage_error "unknown option: $1"
            ;;
        *)
            if [ "$dmg_set" = 1 ]; then
                usage_error "unexpected argument: $1"
            fi
            dmg=$1
            dmg_set=1
            shift
            ;;
    esac
done

if [ "$dmg_set" = 0 ]; then
    usage_error "DMG is required"
fi
if [ -z "$dmg" ]; then
    usage_error "DMG must not be empty"
fi
if [ ! -f "$dmg" ]; then
    echo "DMG not found: $dmg" >&2
    exit 1
fi

mnt=
attached=0
cleanup() {
    status=$?
    if [ "$attached" = 1 ]; then
        if ! hdiutil detach "$mnt" >/dev/null 2>&1; then
            if ! hdiutil detach -force "$mnt" >/dev/null 2>&1; then
                echo "warning: could not detach $mnt" >&2
            fi
        fi
        rmdir "$mnt" 2>/dev/null || true
    fi
    return "$status"
}
trap cleanup EXIT

# A bare mktemp -d ignores TMPDIR on a Mac, so give the template.
mnt=$(mktemp -d "${TMPDIR:-/tmp}/drydock-dmg-check.XXXXXX")
if ! hdiutil attach -nobrowse -readonly -mountpoint "$mnt" "$dmg"; then
    rmdir "$mnt" 2>/dev/null || true
    echo "could not mount DMG: $dmg" >&2
    exit 1
fi
attached=1

app=$mnt/Drydock.app
contents=$app/Contents
program=$contents/MacOS/drydock
if [ ! -f "$program" ] || [ ! -x "$program" ]; then
    echo "not an executable file: $program" >&2
    exit 1
fi

for rel in \
    Contents/Info.plist \
    Contents/Resources/guide/index.html \
    Contents/Resources/drydock.icns \
    Contents/Resources/LICENSE; do
    if [ ! -f "$app/$rel" ]; then
        echo "missing file: $app/$rel" >&2
        exit 1
    fi
done

apps=$mnt/Applications
if [ ! -L "$apps" ]; then
    echo "not a symbolic link to /Applications: $apps" >&2
    exit 1
fi
target=$(readlink "$apps")
if [ "$target" != /Applications ]; then
    echo "Applications link points to $target, not /Applications" >&2
    exit 1
fi

if ! lipo "$program" -verify_arch arm64 x86_64; then
    echo "not a universal program (arm64 and x86_64): $program" >&2
    exit 1
fi

plist=$contents/Info.plist
plist_version=$(sed -n '/<key>CFBundleShortVersionString<\/key>/{n;s/.*<string>\(.*\)<\/string>.*/\1/p;}' "$plist" | head -n 1)

version_output=
if ! version_output=$("$program" --version); then
    echo "running $program --version failed" >&2
    exit 1
fi
expected="Drydock $plist_version"
if [ "$version_output" != "$expected" ]; then
    echo "unexpected $program --version output: $version_output (expected: $expected)" >&2
    exit 1
fi

printf '%s\n%s\n' "$(basename "$dmg")" "$version_output"
exit 0
