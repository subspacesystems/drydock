#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

set -euo pipefail

usage() {
    cat <<'EOF'
Usage: install-test.sh --package FILE --version X.Y.Z (--image IMAGE | --inside)

Install a drydock .deb or .rpm, check that it runs and lays out its files,
then remove it and check it is gone.

  --package FILE    required; the .deb or .rpm to test
  --version X.Y.Z   required; the version drydock --version must report
  --image IMAGE     run the test in this docker image (needs docker on the host)
  --inside          run the test itself, as root, on this machine; this is the
                    only mode that installs software
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

absolute_path() {
    case $1 in
        /*) printf '%s\n' "$1" ;;
        *) printf '%s\n' "$PWD/$1" ;;
    esac
}

package=
version=
image=
inside=0

while [ $# -gt 0 ]; do
    case $1 in
        --package)
            if [ $# -lt 2 ]; then
                usage_error "--package needs a value"
            fi
            package=$2
            shift 2
            ;;
        --package=*)
            package=${1#--package=}
            shift
            ;;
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
        --image)
            if [ $# -lt 2 ]; then
                usage_error "--image needs a value"
            fi
            image=$2
            shift 2
            ;;
        --image=*)
            image=${1#--image=}
            shift
            ;;
        --inside)
            inside=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            usage_error "unknown option: $1"
            ;;
    esac
done

if [ -z "$package" ]; then
    usage_error "--package is required"
fi
if [ -z "$version" ]; then
    usage_error "--version is required"
fi
if [[ ! $version =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    usage_error "--version must be digits and dots: $version"
fi
if [ "$inside" -eq 1 ] && [ -n "$image" ]; then
    usage_error "choose one of --image or --inside, not both"
fi
if [ "$inside" -eq 0 ] && [ -z "$image" ]; then
    usage_error "one of --image or --inside is required"
fi

# The package is checked before anything else happens (and before docker is
# looked for): a typo'd path should not pull an image.
if [ ! -f "$package" ]; then
    echo "install-test: --package: no such file: $package" >&2
    exit 1
fi
case $package in
    *.deb | *.rpm) ;;
    *)
        echo "install-test: --package: not a .deb or .rpm: $package" >&2
        exit 1
        ;;
esac

script_path=$(absolute_path "${BASH_SOURCE[0]}")
package_file=${package##*/}
case $package in
    */*) package_dir=$(absolute_path "${package%/*}") ;;
    *) package_dir=$PWD ;;
esac

if [ "$inside" -eq 1 ]; then
    if [ "$(id -u)" -ne 0 ]; then
        echo "install-test: --inside must run as root" >&2
        exit 1
    fi

    # Container images leave documentation out when they install a package (Ubuntu: a dpkg
    # path-exclude; Fedora: tsflags=nodocs in dnf.conf). A normal system doesn't, so the install
    # commands turn that off: the guide and LICENSE are among the files checked below.
    echo "== install"
    case $package in
        *.deb)
            cp "$package" "/tmp/$package_file"
            apt-get update
            DEBIAN_FRONTEND=noninteractive apt-get install -y \
                -o 'Dpkg::Options::=--path-include=/usr/share/doc/drydock/*' "/tmp/$package_file"
            ;;
        *.rpm)
            if command -v dnf >/dev/null 2>&1; then
                dnf install -y --setopt=tsflags= "$package"
            elif command -v zypper >/dev/null 2>&1; then
                zypper --non-interactive install --allow-unsigned-rpm "$package"
            else
                echo "install-test: no dnf or zypper to install the rpm" >&2
                exit 1
            fi
            ;;
    esac

    echo "== run"
    output=$(drydock --version 2>&1)
    case $output in
        *"$version"*) ;;
        *)
            echo "install-test: drydock --version does not report $version: $output" >&2
            exit 1
            ;;
    esac

    echo "== files"
    files=(
        /usr/bin/drydock
        /usr/share/applications/com.subspacesystems.Drydock.desktop
        /usr/share/icons/hicolor/48x48/apps/com.subspacesystems.Drydock.png
        /usr/share/icons/hicolor/128x128/apps/com.subspacesystems.Drydock.png
        /usr/share/icons/hicolor/256x256/apps/com.subspacesystems.Drydock.png
        /usr/share/doc/drydock/LICENSE
        /usr/share/doc/drydock/guide/index.html
    )
    for file in "${files[@]}"; do
        if [ ! -s "$file" ]; then
            echo "install-test: missing or empty: $file" >&2
            exit 1
        fi
    done
    if [ ! -x /usr/bin/drydock ]; then
        echo "install-test: /usr/bin/drydock is not executable" >&2
        exit 1
    fi
    if ! grep -q 'Exec=' /usr/share/applications/com.subspacesystems.Drydock.desktop; then
        echo "install-test: the desktop file has no Exec= line" >&2
        exit 1
    fi

    echo "== remove"
    case $package in
        *.deb)
            apt-get remove -y drydock
            ;;
        *.rpm)
            if command -v dnf >/dev/null 2>&1; then
                dnf remove -y drydock
            elif command -v zypper >/dev/null 2>&1; then
                zypper --non-interactive remove drydock
            else
                echo "install-test: no dnf or zypper to remove drydock" >&2
                exit 1
            fi
            ;;
    esac

    echo "== gone"
    leftovers=
    for file in "${files[@]}" /usr/share/doc/drydock; do
        if [ -e "$file" ]; then
            leftovers="$leftovers $file"
        fi
    done
    if [ -n "$leftovers" ]; then
        echo "install-test: still present after removal:$leftovers" >&2
        exit 1
    fi

    . /etc/os-release
    echo "install test passed: $package_file in ${PRETTY_NAME:-unknown}"
else
    if ! command -v docker >/dev/null 2>&1; then
        echo "install-test: --image needs docker, which is not installed" >&2
        exit 1
    fi
    # The listed images all have bash; the sh -c installs it in minimal images.
    # The docker exit status is the script's.
    docker run --rm \
        -v "$package_dir:/pkg:ro" \
        -v "$script_path:/install-test.sh:ro" \
        "$image" \
        sh -c "command -v bash >/dev/null 2>&1 || { apt-get update && apt-get install -y bash || dnf install -y bash; }
exec bash /install-test.sh --inside --package /pkg/$package_file --version $version"
fi