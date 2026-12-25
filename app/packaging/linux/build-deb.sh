#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

set -euo pipefail

usage() {
    cat <<'EOF'
Usage: build-deb.sh --version X.Y.Z --binary PATH --out DIR [--guide DIR]

Pack the staged Linux file tree (stage.sh) into a Debian package,
drydock_<version>_amd64.deb, written to DIR (created if missing).

  --version X.Y.Z   required; digits and dots
  --binary PATH     required; the drydock binary to pack
  --out DIR         required; where the .deb is written
  --guide DIR       a built user guide to include; without it, no guide

Set DRYDOCK_PKG_NO_COMPRESS=1 (environment) to skip compression; for tests.
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

absolute_path() {
    case $1 in
        /*) printf '%s\n' "$1" ;;
        *) printf '%s\n' "$PWD/$1" ;;
    esac
}

version=
binary=
out=
guide=

while [ $# -gt 0 ]; do
    case $1 in
        --version)
            if [ $# -lt 2 ]; then
                usage_error "--version needs a value"
            fi
            version=$2
            shift 2
            ;;
        --version=*)
            version=${1#--version=}
            shift
            ;;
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
        --out)
            if [ $# -lt 2 ]; then
                usage_error "--out needs a value"
            fi
            out=$2
            shift 2
            ;;
        --out=*)
            out=${1#--out=}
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
        -h | --help)
            usage
            exit 0
            ;;
        *)
            usage_error "unknown argument: $1"
            ;;
    esac
done

# Everything is checked before anything is written: an error leaves --out alone.
if [ -z "$version" ]; then
    usage_error "--version is required"
fi
if [ -z "$binary" ]; then
    usage_error "--binary is required"
fi
if [ -z "$out" ]; then
    usage_error "--out is required"
fi

if ! [[ $version =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    usage_error "invalid version: '$version' (want digits and dots, X.Y.Z)"
fi

# Relative paths are absolute before anything changes directory.
binary=$(absolute_path "$binary")
out=$(absolute_path "$out")
if [ ! -f "$binary" ]; then
    echo "binary not found: $binary" >&2
    exit 1
fi

if [ -n "$guide" ]; then
    guide=$(absolute_path "$guide")
    if [ ! -d "$guide" ]; then
        echo "guide folder not found: $guide" >&2
        exit 1
    fi
fi

if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "dpkg-deb is not installed" >&2
    exit 1
fi

mkdir -p "$out"

tmp_root=$(mktemp -d)
shlib_dir=
trap 'rm -rf "$tmp_root" "${shlib_dir:-}"' EXIT

stage_args=("$tmp_root" --binary "$binary" --version "$version")
if [ -n "$guide" ]; then
    stage_args+=(--guide "$guide")
fi
"$script_dir/stage.sh" "${stage_args[@]}"

staged_binary=$tmp_root/usr/bin/drydock
debian_dir=$tmp_root/DEBIAN
mkdir -p "$debian_dir"

# dpkg-shlibdeps insists on a debian/control in the current directory, so it
# runs in a throwaway directory; any failure or warning means "not available".
shlib_deps=
if command -v dpkg-shlibdeps >/dev/null 2>&1; then
    shlib_dir=$(mktemp -d)
    mkdir -p "$shlib_dir/debian"
    printf 'Source: drydock\nPackage: drydock\nArchitecture: amd64\n' \
        > "$shlib_dir/debian/control"
    shlib_deps=$(
        cd "$shlib_dir" &&
            dpkg-shlibdeps -O -e"$staged_binary" 2>/dev/null |
                sed -n 's/^shlibs:Depends=//p'
    ) || shlib_deps=
fi
if [ -z "$shlib_deps" ]; then
    shlib_deps="libc6 (>= 2.35), libx11-6, libxcb1, libxkbcommon0, libwayland-client0, libfontconfig1"
fi
# wgpu opens Vulkan, or GL as a fallback, with dlopen: dpkg-shlibdeps cannot see it.
depends="$shlib_deps, libvulkan1 | libgl1"

# Apparent size: the staged binary may keep the sparse layout of the original,
# and the control field must cover the whole file.
installed_size=$(du -sk --apparent-size "$tmp_root/usr" | cut -f1)
if [ "$installed_size" -lt 1 ]; then
    installed_size=1
fi

cat > "$debian_dir/control" <<EOF
Package: drydock
Version: $version
Architecture: amd64
Section: graphics
Priority: optional
Maintainer: Subspace Systems <support@subspacesystems.com>
Homepage: https://github.com/subspacesystems/drydock
Installed-Size: $installed_size
Depends: $depends
Recommends: mesa-vulkan-drivers
Description: 3D modeling for woodworking, 3D printing and design
 Drydock is a free 3D modeler for drawing, push-pull modelling and
 exporting to 3D printers. It runs on Windows, macOS and Linux.
EOF

cat > "$debian_dir/postinst" <<'EOF'
#!/bin/sh
set -e

case $1 in
    configure)
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database -q /usr/share/applications || true
        fi
        if command -v gtk-update-icon-cache >/dev/null 2>&1; then
            gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
        fi
        ;;
esac

exit 0
EOF

cat > "$debian_dir/postrm" <<'EOF'
#!/bin/sh
set -e

case $1 in
    remove | purge)
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database -q /usr/share/applications || true
        fi
        if command -v gtk-update-icon-cache >/dev/null 2>&1; then
            gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
        fi
        ;;
esac

exit 0
EOF

# Whatever the caller's umask, the package is uniform.
chmod 0755 "$debian_dir"
chmod 0644 "$debian_dir/control"
chmod 0755 "$debian_dir/postinst" "$debian_dir/postrm"

# Tests can ask for no compression; anything else keeps the default.
compression=-Zxz
if [ "${DRYDOCK_PKG_NO_COMPRESS:-}" = 1 ]; then
    compression=-Znone
fi

deb=$out/drydock_${version}_amd64.deb
dpkg-deb --root-owner-group "$compression" --build "$tmp_root" "$deb"

printf '%s\n' "$deb"