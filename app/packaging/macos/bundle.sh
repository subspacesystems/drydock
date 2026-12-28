#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Lays out Drydock.app. See docs/specs/m18-mac-bundle.md.
#
# Usage: bundle.sh DEST [--binary PATH] [--guide DIR] [--version V]
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: bundle.sh DEST [--binary PATH] [--guide DIR] [--version V]

Lay out the Mac application bundle Drydock.app in DEST (created if missing),
around an already built program. An existing DEST/Drydock.app is replaced
whole; nothing else in DEST is touched.

  DEST            required; the folder Drydock.app goes in
  --binary PATH   the program to bundle (default: app/target/release/drydock)
  --guide DIR     a built user guide (a folder with index.html at its top);
                  without it, the bundle has no guide
  --version V     the version in Info.plist (default: $DRYDOCK_VERSION if set
                  and not blank, else the workspace version in app/Cargo.toml)
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
app_dir=$(cd "$script_dir/../.." && pwd)
repo=$(cd "$app_dir/.." && pwd)

dest=
dest_set=0
binary=
guide=
version=
version_set=0

while [ $# -gt 0 ]; do
    case $1 in
        --binary)
            if [ $# -lt 2 ] || [ -z "$2" ]; then
                usage_error "--binary needs a value"
            fi
            binary=$2
            shift 2
            ;;
        --binary=*)
            binary=${1#--binary=}
            if [ -z "$binary" ]; then
                usage_error "--binary needs a value"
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

if [ "$version_set" = 0 ]; then
    probe=${DRYDOCK_VERSION:-}
    if [ -n "${probe//[[:space:]]/}" ]; then
        version=$DRYDOCK_VERSION
    else
        version=$(sed -n '/^\[workspace\.package\]/,/^\[/{s/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p;}' \
            "$app_dir/Cargo.toml" | head -n 1)
    fi
fi
if ! [[ $version =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    usage_error "invalid version: '$version' (want digits and dots, X.Y.Z)"
fi

# Everything is checked before anything is written or removed.
if [ -z "$binary" ]; then
    binary=$app_dir/target/release/drydock
fi
if [ ! -f "$binary" ]; then
    echo "binary not found: $binary" >&2
    exit 1
fi

if [ -n "$guide" ] && { [ ! -d "$guide" ] || [ ! -f "$guide/index.html" ]; }; then
    echo "guide folder with index.html not found: $guide" >&2
    exit 1
fi

icon=$app_dir/crates/drydock/assets/drydock.icns
if [ ! -f "$icon" ]; then
    echo "icon not found: $icon" >&2
    exit 1
fi

app=$dest/Drydock.app
contents=$app/Contents
resources=$contents/Resources

# Replace an old bundle whole, so no old file stays in it; build the new one.
rm -rf "$app"
mkdir -p "$contents/MacOS" "$resources"

cat > "$contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Drydock model</string>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
			<key>LSHandlerRank</key>
			<string>Owner</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>com.subspacesystems.Drydock.model</string>
			</array>
			<key>CFBundleTypeIconFile</key>
			<string>drydock.icns</string>
		</dict>
	</array>
	<key>CFBundleDisplayName</key>
	<string>Drydock</string>
	<key>CFBundleExecutable</key>
	<string>drydock</string>
	<key>CFBundleIconFile</key>
	<string>drydock.icns</string>
	<key>CFBundleIdentifier</key>
	<string>com.subspacesystems.Drydock</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>Drydock</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$version</string>
	<key>CFBundleVersion</key>
	<string>$version</string>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.graphics-design</string>
	<key>LSMinimumSystemVersion</key>
	<string>11.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSHumanReadableCopyright</key>
	<string>Copyright (C) 2026 Subspace Systems</string>
	<key>UTExportedTypeDeclarations</key>
	<array>
		<dict>
			<key>UTTypeIdentifier</key>
			<string>com.subspacesystems.Drydock.model</string>
			<key>UTTypeDescription</key>
			<string>Drydock model</string>
			<key>UTTypeConformsTo</key>
			<array>
				<string>public.data</string>
			</array>
			<key>UTTypeIconFile</key>
			<string>drydock.icns</string>
			<key>UTTypeTagSpecification</key>
			<dict>
				<key>public.filename-extension</key>
				<array>
					<string>drydock</string>
				</array>
			</dict>
		</dict>
	</array>
</dict>
</plist>
EOF

cp "$binary" "$contents/MacOS/drydock"
cp "$repo/LICENSE" "$resources/LICENSE"
cp "$app_dir/NOTICE" "$resources/NOTICE"
cp "$icon" "$resources/drydock.icns"

if [ -n "$guide" ]; then
    mkdir -p "$resources/guide"
    cp -R "$guide"/. "$resources/guide"/
fi

# Whatever the caller's umask or the source files' modes, the bundle is uniform.
find "$app" -type d -exec chmod 0755 {} +
find "$app" -type f ! -path "$app/Contents/MacOS/drydock" -exec chmod 0644 {} +
chmod 0755 "$contents/MacOS/drydock"

printf 'bundled Drydock.app %s into %s\n' "$version" "$app"