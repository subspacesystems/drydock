#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

set -euo pipefail

usage() {
    cat <<'EOF'
Usage: build-rpm.sh --binary PATH --version X.Y.Z --out DIR [--release N] [--guide DIR]

Pack the staged Linux file tree into an .rpm with rpmbuild.

  --binary PATH   required; the built drydock binary
  --version V     required; package version (digits and dots)
  --out DIR       required; where the built .rpm is written
  --release N     package release (digits only; default: 1)
  --guide DIR     a built user guide, passed on to stage.sh

Set DRYDOCK_PKG_NO_COMPRESS=1 (environment) to skip compression; for tests.
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
stage_sh=$script_dir/stage.sh
spec=$script_dir/drydock.spec

binary=
version=
out=
release=1
guide=
binary_set=0
version_set=0
out_set=0

while [ $# -gt 0 ]; do
    case $1 in
        --binary)
            if [ $# -lt 2 ]; then
                usage_error "--binary needs a value"
            fi
            binary=$2
            binary_set=1
            shift 2
            ;;
        --binary=*)
            binary=${1#--binary=}
            binary_set=1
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
        --out)
            if [ $# -lt 2 ]; then
                usage_error "--out needs a value"
            fi
            out=$2
            out_set=1
            shift 2
            ;;
        --out=*)
            out=${1#--out=}
            out_set=1
            shift
            ;;
        --release)
            if [ $# -lt 2 ]; then
                usage_error "--release needs a value"
            fi
            release=$2
            shift 2
            ;;
        --release=*)
            release=${1#--release=}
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
        -*)
            usage_error "unknown option: $1"
            ;;
        *)
            usage_error "unexpected argument: $1"
            ;;
    esac
done

if [ "$binary_set" = 0 ]; then
    usage_error "--binary is required"
fi
if [ "$version_set" = 0 ]; then
    usage_error "--version is required"
fi
if [ "$out_set" = 0 ]; then
    usage_error "--out is required"
fi

if ! [[ $version =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    usage_error "invalid version: '$version' (want digits and dots, X.Y.Z)"
fi
if ! [[ $release =~ ^[0-9]+$ ]]; then
    usage_error "invalid release: '$release' (want digits only)"
fi

# Everything is checked before rpmbuild is looked for and before anything is written.
if [ ! -f "$binary" ]; then
    echo "binary not found: $binary" >&2
    exit 1
fi
if [ -n "$guide" ] && [ ! -d "$guide" ]; then
    echo "guide folder not found: $guide" >&2
    exit 1
fi

absolute_path() {
    case $1 in
        /*) printf '%s\n' "$1" ;;
        *) printf '%s\n' "$PWD/$1" ;;
    esac
}

binary=$(cd "$(dirname "$binary")" && pwd)/$(basename "$binary")
if [ -n "$guide" ]; then
    guide=$(cd "$guide" && pwd)
fi
out=$(absolute_path "$out")

if ! command -v rpmbuild >/dev/null 2>&1; then
    echo "rpmbuild not found" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/BUILD" "$work/RPMS" "$work/SOURCES" "$work/SPECS" "$work/SRPMS"
mkdir -p "$work/home"

define_args=(
    --define "drydock_version $version"
    --define "drydock_release $release"
    --define "drydock_binary $binary"
    --define "drydock_stage $stage_sh"
    --define "_topdir $work"
)
if [ -n "$guide" ]; then
    define_args+=(--define "drydock_guide $guide")
fi
# Tests can ask for no compression; anything else keeps rpm's default.
if [ "${DRYDOCK_PKG_NO_COMPRESS:-}" = 1 ]; then
    define_args+=(--define "_binary_payload w.ufdio")
fi

env \
    HOME="$work/home" \
    XDG_CACHE_HOME="$work/home/.cache" \
    XDG_CONFIG_HOME="$work/home/.config" \
    XDG_DATA_HOME="$work/home/.local/share" \
    rpmbuild -bb "${define_args[@]}" "$spec" >&2

built=
for candidate in "$work"/RPMS/*/*.rpm; do
    if [ -f "$candidate" ]; then
        built=$candidate
        break
    fi
done
if [ -z "$built" ]; then
    echo "rpmbuild did not produce an rpm" >&2
    exit 1
fi

mkdir -p "$out"
out=$(cd "$out" && pwd)
cp -f "$built" "$out/$(basename "$built")"
printf '%s\n' "$out/$(basename "$built")"
