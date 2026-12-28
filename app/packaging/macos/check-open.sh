#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Opens a .drydock file through macOS with the app from a built .dmg, once with the app closed
# and once with it running. See docs/specs/m18-mac-ci-open.md and
# docs/specs/m18-mac-ci-open-fix.md. The app is copied to a folder of its own in
# ~/Applications, removed afterwards.
#
# Usage: check-open.sh DMG MODEL
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: check-open.sh DMG MODEL

Mount DMG, copy Drydock.app to a folder of its own in ~/Applications, register it
with the system and open MODEL through the system twice: once with Drydock closed
and once with it running. The folder is removed afterwards.
EOF
}

usage_error() {
    echo "$@" >&2
    usage >&2
    exit 2
}

dmg=
model=
dmg_set=0
model_set=0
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
            if [ "$dmg_set" = 0 ]; then
                dmg=$1
                dmg_set=1
            elif [ "$model_set" = 0 ]; then
                model=$1
                model_set=1
            else
                usage_error "unexpected argument: $1"
            fi
            shift
            ;;
    esac
done

if [ "$dmg_set" = 0 ]; then
    usage_error "DMG is required"
fi
if [ "$model_set" = 0 ]; then
    usage_error "MODEL is required"
fi
if [ -z "$dmg" ]; then
    usage_error "DMG must not be empty"
fi
if [ -z "$model" ]; then
    usage_error "MODEL must not be empty"
fi

if [ ! -f "$dmg" ]; then
    echo "DMG not found: $dmg" >&2
    exit 1
fi
if [ ! -f "$model" ]; then
    echo "MODEL not found: $model" >&2
    exit 1
fi

work=
mnt=
tag=
attached=0
closed_pid=
registered=0
made_apps=0

stop_apps() {
    [ -n "${tag:-}" ] || return 0
    pattern="/$tag/Drydock.app/Contents/MacOS/drydock"
    pids=$(pgrep -f "$pattern" 2>/dev/null || true)
    [ -n "$pids" ] || return 0
    for pid in $pids; do
        kill "$pid" 2>/dev/null || true
    done
    tries=0
    while [ "$tries" -lt 5 ]; do
        sleep 1
        pids=$(pgrep -f "$pattern" 2>/dev/null || true)
        [ -n "$pids" ] || return 0
        tries=$((tries + 1))
    done
    for pid in $pids; do
        kill -9 "$pid" 2>/dev/null || true
    done
    return 0
}

cleanup() {
    status=$?
    stop_apps || true
    # Unregister while the app is still there; a failure is ignored.
    if [ "$registered" = 1 ] && [ -n "$work" ]; then
        "$lsregister" -u "$work/Drydock.app" >/dev/null 2>&1 || true
    fi
    if [ "$attached" = 1 ] && [ -n "$mnt" ]; then
        if ! hdiutil detach "$mnt" >/dev/null 2>&1; then
            if hdiutil detach -force "$mnt" >/dev/null 2>&1; then
                attached=0
            fi
        else
            attached=0
        fi
    fi
    if [ -n "$work" ] && [ -d "$work" ]; then
        if [ -n "$mnt" ] && [ -d "$mnt" ]; then
            if rmdir "$mnt" 2>/dev/null; then
                rm -rf "$work"
            fi
        else
            rm -rf "$work"
        fi
    fi
    # Only this run's own Applications folder, and only when empty.
    if [ "$made_apps" = 1 ]; then
        rmdir "$HOME/Applications" 2>/dev/null || true
    fi
    return "$status"
}

trap cleanup EXIT

if pgrep -x drydock >/dev/null 2>&1; then
    echo "Drydock is already running" >&2
    exit 1
fi

# macOS registers an app under a temporary folder without an error but never chooses it
# to open anything, so work in ~/Applications instead (docs/specs/m18-mac-ci-open-fix.md).
if [ ! -d "$HOME/Applications" ]; then
    if ! mkdir "$HOME/Applications"; then
        echo "could not create $HOME/Applications" >&2
        exit 1
    fi
    made_apps=1
fi
work=$(mktemp -d "$HOME/Applications/drydock-open-check.XXXXXX")
work=$(cd "$work" && pwd -P)
tag=${work##*/}
mnt=$work/mnt

mkdir "$mnt"
if ! hdiutil attach -nobrowse -readonly -mountpoint "$mnt" "$dmg"; then
    echo "could not mount DMG: $dmg" >&2
    exit 1
fi
attached=1

if ! cp -R "$mnt/Drydock.app" "$work/Drydock.app"; then
    echo "could not copy Drydock.app from $dmg" >&2
    exit 1
fi

detach_image() {
    if ! hdiutil detach "$mnt" >/dev/null 2>&1; then
        if ! hdiutil detach -force "$mnt" >/dev/null 2>&1; then
            return 1
        fi
    fi
    attached=0
    return 0
}

if ! detach_image; then
    echo "could not detach $mnt" >&2
    exit 1
fi

lsregister=${LSREGISTER:-/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister}
if ! "$lsregister" -f "$work/Drydock.app"; then
    echo "could not register $work/Drydock.app" >&2
    exit 1
fi
registered=1

cp "$model" "$work/closed.drydock"
cp "$model" "$work/running.drydock"

recent="$HOME/Library/Application Support/Drydock/recent-files"

wait_for_recent() {
    suffix=$1
    seconds=${DRYDOCK_OPEN_CHECK_SECONDS:-120}
    elapsed=0
    while [ "$elapsed" -lt "$seconds" ]; do
        if [ -f "$recent" ] && grep -Fq "/$tag/$suffix" "$recent"; then
            return 0
        fi
        sleep 1
        elapsed=$((elapsed + 1))
    done
    if [ -f "$recent" ] && grep -Fq "/$tag/$suffix" "$recent"; then
        return 0
    fi
    return 1
}

# Runs open, retrying once a second while it fails, for up to DRYDOCK_OPEN_RETRY_SECONDS
# seconds. The stderr of the last try stays in $work/<name>.open-err for the findings.
open_with_retry() {
    which=$1
    shift
    err=$work/$which.open-err
    retry=${DRYDOCK_OPEN_RETRY_SECONDS:-30}
    tries=1
    while :; do
        if open "$@" 2> "$err"; then
            if [ "$tries" -gt 1 ]; then
                echo "open of $which.drydock took $tries tries: registration may be slow" >&2
            fi
            return 0
        fi
        if [ "$tries" -ge $((retry + 1)) ]; then
            return 1
        fi
        sleep 1
        tries=$((tries + 1))
    done
}

diagnostics() {
    echo "--- recent files ($recent) ---" >&2
    if [ -f "$recent" ]; then
        cat "$recent" >&2 || true
    else
        echo "(missing)" >&2
    fi
    echo "--- app.log ($work/app.log) ---" >&2
    if [ -f "$work/app.log" ]; then
        cat "$work/app.log" >&2 || true
    else
        echo "(missing)" >&2
    fi
    echo "--- system log ---" >&2
    (log show --last 5m --predicate 'process == "drydock"' 2>&1 || true) | tail -n 20 >&2 || true
}

# What the system knows about the app and the file, at most 16 lines of at most 300
# characters each. No tool here may fail the script or hide the failure.
findings() {
    which=$1
    file=$work/$which.drydock
    app=$work/Drydock.app
    echo "--- findings ---" >&2

    # The last line of the last try's stderr, whatever there is.
    err=$work/$which.open-err
    line=
    if [ -f "$err" ]; then
        line=$(tail -n 1 "$err" 2>/dev/null || true)
    fi
    printf 'open: %s\n' "${line:0:300}" >&2

    # The last line of a tool's combined output, whatever there is.
    line=$( { plutil -lint "$app/Contents/Info.plist" 2>&1 || true; } | tail -n 1 || true)
    printf 'plist: %s\n' "${line:0:300}" >&2
    line=$( { mdls -name kMDItemContentType "$file" 2>&1 || true; } | tail -n 1 || true)
    printf 'mdls: %s\n' "${line:0:300}" >&2
    line=$( {
        osascript -l JavaScript -e 'ObjC.import("AppKit");
function run(args) {
  const ws = $.NSWorkspace.sharedWorkspace;
  const type = ObjC.unwrap(ws.typeOfFileError(args[0], null));
  const app = ws.URLForApplicationToOpenURL($.NSURL.fileURLWithPath(args[0]));
  return "type " + type + ", opens with " + (app.isNil() ? "no app" : ObjC.unwrap(app.path));
}' "$file" 2>&1 || true
    } | tail -n 1 || true)
    printf 'system: %s\n' "${line:0:300}" >&2

    # codesign writes its record to stderr; keep the identifying lines, joined with spaces.
    sig=$( {
        codesign -dv "$app" 2>&1 || true
    } | grep -E '^(Identifier|Signature|Info\.plist|TeamIdentifier)=' | tr '\n' ' ' || true)
    sig=${sig% }
    printf 'signature: %s\n' "${sig:0:300}" >&2

    # Our app's record in the register dump: flags and claimed UTIs, blanks squeezed, at most
    # 6 lines. Nothing from other records.
    dump=$work/lsregister-dump
    "$lsregister" -dump > "$dump" 2>/dev/null || true
    reg=$(awk -v tag="$tag" '
        /^-+$/ { found = 0; next }
        $1 == "path:" { found = index($0, "/" tag "/Drydock.app") > 0; next }
        found && n < 6 {
            key = $0
            sub(/:.*/, "", key)
            if (key ~ /flags$/ || key == "claimed UTIs") {
                gsub(/[ \t]+/, " ")
                print substr($0, 1, 300)
                n++
            }
        }
    ' "$dump" 2>/dev/null || true)
    if [ -n "$reg" ]; then
        printf '%s\n' "$reg" | sed 's/^/register: /' >&2
    else
        echo "register: no record of $app" >&2
    fi
}

fail_open() {
    which=$1
    why=$2
    file=$work/$which.drydock
    diagnostics
    findings "$which"
    echo "check-open: $which open failed for $file: $why" >&2
    exit 1
}

count_lines() {
    if [ -z "$1" ]; then
        echo 0
    else
        printf '%s\n' "$1" | wc -l | tr -d ' '
    fi
}

app_pattern="/$tag/Drydock.app/Contents/MacOS/drydock"

open_with_retry closed --stderr "$work/app.log" "$work/closed.drydock" || fail_open closed "open failed"
if ! wait_for_recent closed.drydock; then
    fail_open closed "the file did not appear in the recent files"
fi
pids=$(pgrep -x drydock 2>/dev/null || true)
count=$(count_lines "$pids")
if [ "$count" -ne 1 ]; then
    fail_open closed "expected one drydock process, found $count"
fi
expected=$(pgrep -f "$app_pattern" 2>/dev/null || true)
if ! printf '%s\n' "$expected" | grep -Fxq "$pids"; then
    fail_open closed "the process is not the app from the image"
fi
closed_pid=$pids

open_with_retry running "$work/running.drydock" || fail_open running "open failed"
if ! wait_for_recent running.drydock; then
    fail_open running "the file did not appear in the recent files"
fi
pids=$(pgrep -x drydock 2>/dev/null || true)
if [ "$pids" != "$closed_pid" ]; then
    fail_open running "expected the same drydock process as the closed open"
fi

echo "opened closed: $work/closed.drydock"
echo "opened running: $work/running.drydock"
exit 0
