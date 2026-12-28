#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Builds the universal .dmg. See docs/specs/m18-mac-dmg.md.
#
# Usage: dmg.sh DEST [--arm64 PATH] [--x86_64 PATH] [--guide DIR] [--version V]
#
# With DRYDOCK_MAC_SIGN_COMMAND (a program, not a shell line) set, it signs the
# staged app and the finished image before the image is moved into DEST.
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: dmg.sh DEST [--arm64 PATH] [--x86_64 PATH] [--guide DIR] [--version V]

Join the two Mac programs into a universal Drydock.app and pack it, with a link
to /Applications, into a compressed disk image in DEST (created if missing).

  DEST            required; the folder the .dmg goes in
  --arm64 PATH    the Apple silicon program
                  (default: app/target/aarch64-apple-darwin/release/drydock)
  --x86_64 PATH   the Intel program
                  (default: app/target/x86_64-apple-darwin/release/drydock)
  --guide DIR     passed to bundle.sh (a built user guide)
  --version V     passed to bundle.sh (the version in Info.plist)

Environment:
  DRYDOCK_MAC_SIGN_COMMAND  a program signing one path in place; with it set,
                            the staged app and the finished image are signed
                            before the image reaches DEST
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
app_dir=$(cd "$script_dir/../.." && pwd)

dest=
dest_set=0
arm64=
x86_64=
guide=
version=
version_set=0

while [ $# -gt 0 ]; do
    case $1 in
        --arm64)
            if [ $# -lt 2 ] || [ -z "$2" ]; then
                usage_error "--arm64 needs a value"
            fi
            arm64=$2
            shift 2
            ;;
        --arm64=*)
            arm64=${1#--arm64=}
            if [ -z "$arm64" ]; then
                usage_error "--arm64 needs a value"
            fi
            shift
            ;;
        --x86_64)
            if [ $# -lt 2 ] || [ -z "$2" ]; then
                usage_error "--x86_64 needs a value"
            fi
            x86_64=$2
            shift 2
            ;;
        --x86_64=*)
            x86_64=${1#--x86_64=}
            if [ -z "$x86_64" ]; then
                usage_error "--x86_64 needs a value"
            fi
            shift
            ;;
        --guide)
            if [ $# -lt 2 ] || [ -z "$2" ]; then
                usage_error "--guide needs a value"
            fi
            guide=$2
            shift 2
            ;;
        --guide=*)
            guide=${1#--guide=}
            if [ -z "$guide" ]; then
                usage_error "--guide needs a value"
            fi
            shift
            ;;
        --version)
            if [ $# -lt 2 ] || [ -z "$2" ]; then
                usage_error "--version needs a value"
            fi
            version=$2
            version_set=1
            shift 2
            ;;
        --version=*)
            version=${1#--version=}
            version_set=1
            if [ -z "$version" ]; then
                usage_error "--version needs a value"
            fi
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        -*)
            usage_error "unknown option: $1"
            ;;
        *)
            if [ "$dest_set" = 1 ]; then
                usage_error "unexpected argument: $1"
            fi
            dest=$1
            dest_set=1
            shift
            ;;
    esac
done

if [ "$dest_set" = 0 ]; then
    usage_error "DEST is required"
fi
if [ -z "$dest" ]; then
    usage_error "DEST must not be empty"
fi

# Everything is checked before anything is written or removed.
if [ -z "$arm64" ]; then
    arm64=$app_dir/target/aarch64-apple-darwin/release/drydock
fi
if [ -z "$x86_64" ]; then
    x86_64=$app_dir/target/x86_64-apple-darwin/release/drydock
fi
if [ ! -f "$arm64" ]; then
    echo "arm64 program not found: $arm64" >&2
    exit 1
fi
if [ ! -f "$x86_64" ]; then
    echo "x86_64 program not found: $x86_64" >&2
    exit 1
fi

for tool in lipo hdiutil; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "$tool not found on PATH" >&2
        exit 1
    fi
done

# A bare mktemp -d ignores TMPDIR on a Mac, so give the template.
work=$(mktemp -d "${TMPDIR:-/tmp}/drydock-dmg.XXXXXX")
cleanup() {
    if [ -n "${work:-}" ] && [ -d "$work" ]; then
        rm -rf "$work"
    fi
}
trap cleanup EXIT

lipo -create "$arm64" "$x86_64" -output "$work/drydock"
lipo "$work/drydock" -verify_arch arm64 x86_64

set -- "$work/stage" --binary "$work/drydock"
if [ -n "$guide" ]; then
    set -- "$@" --guide "$guide"
fi
if [ "$version_set" = 1 ]; then
    set -- "$@" --version "$version"
fi
"$script_dir/bundle.sh" "$@"

ln -s /Applications "$work/stage/Applications"

# Sign the staged app before it is packed; a failure here leaves nothing in DEST.
if [ -n "${DRYDOCK_MAC_SIGN_COMMAND:-}" ]; then
    "$DRYDOCK_MAC_SIGN_COMMAND" "$work/stage/Drydock.app"
fi

plist=$work/stage/Drydock.app/Contents/Info.plist
plist_version=$(sed -n '/<key>CFBundleShortVersionString<\/key>/{n;s/.*<string>\(.*\)<\/string>.*/\1/p;}' "$plist" | head -n 1)
name="drydock-${plist_version}-macos-universal.dmg"

hdiutil create -volname Drydock -srcfolder "$work/stage" -fs HFS+ -format UDZO "$work/$name"

# Sign the finished image under its final file name, before it is moved into DEST.
if [ -n "${DRYDOCK_MAC_SIGN_COMMAND:-}" ]; then
    "$DRYDOCK_MAC_SIGN_COMMAND" "$work/$name"
fi

mkdir -p "$dest"
mv -f "$work/$name" "$dest/$name"
printf '%s/%s\n' "$dest" "$name"
