#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Opens a .drydock file through macOS with the app from a built .dmg, once with the app closed
# and once with it running. See docs/specs/m18-mac-ci-open.md.
#
# Usage: check-open.sh DMG MODEL
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: check-open.sh DMG MODEL

Mount DMG, copy Drydock.app out of it, register it with the system and open MODEL
through the system twice: once with Drydock closed and once with it running.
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
    return "$status"
}

trap cleanup EXIT

if pgrep -x drydock >/dev/null 2>&1; then
    echo "Drydock is already running" >&2
    exit 1
fi

# A bare mktemp -d ignores TMPDIR on a Mac, so give the template.
work=$(mktemp -d "${TMPDIR:-/tmp}/drydock-open-check.XXXXXX")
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

fail_open() {
    which=$1
    why=$2
    file=$work/$which.drydock
    diagnostics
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

open --stderr "$work/app.log" "$work/closed.drydock" || fail_open closed "open failed"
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

open "$work/running.drydock" || fail_open running "open failed"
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
