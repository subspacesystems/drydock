#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems
#
# Per-file line coverage (docs/specs/m17-coverage-report.md): runs the workspace tests under
# cargo-llvm-cov and writes DIR/report.txt, one line per source file, lowest coverage first,
# with a TOTAL line. No threshold: nothing fails for being low. Needs cargo-llvm-cov and the
# llvm-tools-preview component; bash 3.2 and BSD tools only (awk, sort, cut).

set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
app_dir=$(cd "$script_dir/.." && pwd -P)
cargo=${CARGO:-cargo}

usage() {
    echo "usage: coverage.sh [--out DIR]" >&2
    exit 2
}

out=
while [ $# -gt 0 ]; do
    case $1 in
        --out)
            [ $# -ge 2 ] || usage
            out=$2
            shift 2
            ;;
        *)
            usage
            ;;
    esac
done

# A relative DIR is relative to the caller's directory.
if [ -z "$out" ]; then
    out="$app_dir/target/coverage"
else
    case $out in
        /*) ;;
        *) out=$(pwd -P)/"$out" ;;
    esac
fi

mkdir -p "$out"
rm -f "$out/lcov.info" "$out/report.txt"

cd "$app_dir"

status=0
"$cargo" llvm-cov clean --workspace || status=$?
if [ "$status" -ne 0 ]; then
    exit "$status"
fi

# A failing test run still gets a report; its status is kept for the end.
test_status=0
"$cargo" llvm-cov --no-report --workspace --no-fail-fast || test_status=$?

status=0
# --failure-mode all: a killed test can leave a cut-short profile; without it one bad
# profile fails the whole merge and no report is written. Bad ones are warned about
# and skipped instead (docs/specs/m17-coverage-fix.md).
"$cargo" llvm-cov report --failure-mode all --lcov --output-path "$out/lcov.info" \
    --ignore-filename-regex /vendor/ || status=$?
if [ "$status" -ne 0 ]; then
    exit "$status"
fi

tab=$(printf '\t')
tmp="$out/report.txt.tmp"
# One row per file: sort key (exact share), percent, hit/instrumented, path relative to
# app/. Files with no instrumented lines and anything under the top-level vendor/ are left
# out; the TOTAL row's key (2) sorts it last.
if awk -v app="$app_dir" '
    BEGIN { prefix = app "/" }
    /^SF:/ { sf = substr($0, 4); next }
    /^LF:/ { found = substr($0, 4) + 0; next }
    /^LH:/ { hit = substr($0, 4) + 0; next }
    /^end_of_record/ {
        rel = sf
        if (substr(sf, 1, length(prefix)) == prefix) {
            rel = substr(sf, length(prefix) + 1)
        }
        if (found > 0 && substr(rel, 1, 7) != "vendor/") {
            n++
            total_hit += hit
            total_found += found
            printf "%.17g\t%.10g\t%d/%d\t%s\n", \
                hit / found, 100 * hit / found, hit, found, rel
        }
        hit = 0
        found = 0
    }
    END {
        if (n == 0) {
            print "coverage: no instrumented source files in the LCOV report" > "/dev/stderr"
            exit 1
        }
        printf "2\t%.10g\t%d/%d\tTOTAL\n", \
            100 * total_hit / total_found, total_hit, total_found
    }
' "$out/lcov.info" \
    | LC_ALL=C sort -t"$tab" -k1,1n -k2,2 \
    | awk -F'\t' '{ printf "%6.1f%% %11s  %s\n", $2, $3, $4 }' > "$tmp"
then
    cat "$tmp"
    mv "$tmp" "$out/report.txt"
else
    rm -f "$tmp"
    exit 1
fi

exit "$test_status"