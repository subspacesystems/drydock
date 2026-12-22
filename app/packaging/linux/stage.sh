#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

set -euo pipefail

usage() {
    cat <<'EOF'
Usage: stage.sh ROOT [--binary PATH] [--guide DIR] [--version V]

Lay out the file tree the Linux packages (.deb, .rpm, ...) are made from
under ROOT, the way the installed system looks. Existing files in ROOT are
overwritten, nothing else is deleted, so running twice gives the same tree.

  ROOT            required; the tree root, created if missing
  --binary PATH   the drydock binary (default: app/target/release/drydock)
  --guide DIR     a built user guide; without it, no guide/ is staged
  --version V     echoed in the last line (default: $DRYDOCK_VERSION, else unknown)
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$script_dir/../../.." && pwd)
app_dir=$repo/app

root=
root_set=0
binary=
guide=
version=
version_set=0

while [ $# -gt 0 ]; do
    case $1 in
        --binary)
            if [ $# -lt 2 ]; then
                usage_error "--binary needs a value"
            fi
            binary=$2
            shift 2
            ;;
        --binary=*)
            binary=${1#--binary=}
            shift
            ;;
        --guide)
            if [ $# -lt 2 ]; then
                usage_error "--guide needs a value"
            fi
            guide=$2
            shift 2
            ;;
        --guide=*)
            guide=${1#--guide=}
            shift
            ;;
        --version)
            if [ $# -lt 2 ]; then
                usage_error "--version needs a value"
            fi
            version=$2
            version_set=1
            shift 2
            ;;
        --version=*)
            version=${1#--version=}
            version_set=1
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
            if [ "$root_set" = 1 ]; then
                usage_error "unexpected argument: $1"
            fi
            root=$1
            root_set=1
            shift
            ;;
    esac
done

if [ "$root_set" = 0 ]; then
    usage_error "ROOT is required"
fi

if [ "$version_set" = 1 ]; then
    if ! [[ $version =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
        usage_error "invalid version: '$version' (want digits and dots, X.Y.Z)"
    fi
elif [ -n "${DRYDOCK_VERSION:-}" ]; then
    version=$DRYDOCK_VERSION
else
    version=unknown
fi

# Everything is checked before anything is written: an error leaves nothing in ROOT.
if [ -z "$binary" ]; then
    binary=$app_dir/target/release/drydock
fi
if [ ! -f "$binary" ]; then
    echo "binary not found: $binary" >&2
    exit 1
fi

if [ -n "$guide" ] && [ ! -d "$guide" ]; then
    echo "guide folder not found: $guide" >&2
    exit 1
fi

doc=$root/usr/share/doc/drydock

mkdir -p "$root/usr/bin" "$doc"
cp "$binary" "$root/usr/bin/drydock"
chmod 0755 "$root/usr/bin/drydock"
# The desktop entry and icons are the very bytes the app writes per user.
"$root/usr/bin/drydock" --write-desktop-files "$root/usr/share"

cp "$repo/README.md" "$doc/README.md"
cp "$repo/LICENSE" "$doc/LICENSE"
cp "$app_dir/NOTICE" "$doc/NOTICE"

cat > "$doc/copyright" <<'EOF'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Drydock
Upstream-Contact: Subspace Systems

Files: *
Copyright: 2026 Subspace Systems
License: GPL-3.0-or-later

License: GPL-3.0-or-later
 The full text is in /usr/share/doc/drydock/LICENSE
 (on Debian systems also /usr/share/common-licenses/GPL-3).
EOF

if [ -n "$guide" ]; then
    mkdir -p "$doc/guide"
    cp -R "$guide"/. "$doc/guide"/
fi

# Whatever the caller's umask or the source files' modes, the tree is uniform.
find "$root" -type d -exec chmod 0755 {} +
find "$root" -type f ! -path "$root/usr/bin/drydock" -exec chmod 0644 {} +

printf 'staged drydock %s into %s\n' "$version" "$root"