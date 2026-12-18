#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
app_dir=$(cd "$script_dir/../.." && pwd)
cargo=${CARGO:-cargo}

case ${HAS_GPU:-} in
    true)
        cd "$app_dir"
        exec "$cargo" test --workspace --locked --no-fail-fast
        ;;
    false)
        ;;
    *)
        echo "HAS_GPU must be true or false (got '${HAS_GPU:-}')" >&2
        exit 2
        ;;
esac

cd "$app_dir"

entries=()
while IFS= read -r line; do
    line=${line%%#*}
    line=${line#"${line%%[![:space:]]*}"}
    line=${line%"${line##*[![:space:]]}"}
    if [ -n "$line" ]; then
        entries+=("$line")
    fi
done < "$script_dir/gpu-tests.txt"

skip_report="no usable Metal adapter: skipping the tests that need a graphics adapter:"
printf '%s\n' "$skip_report"
for entry in "${entries[@]}"; do
    printf '%s\n' "$entry"
done
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    {
        printf '### Graphics tests skipped\n\n'
        printf '%s\n\n' "$skip_report"
        for entry in "${entries[@]}"; do
            printf -- '- `%s`\n' "$entry"
        done
    } >> "$GITHUB_STEP_SUMMARY"
fi

in_entries() {
    local needle=$1 entry
    for entry in "${entries[@]}"; do
        if [ "$entry" = "$needle" ]; then
            return 0
        fi
    done
    return 1
}

listed_target() {
    local needle=$1 entry
    for entry in "${entries[@]}"; do
        if [ "${entry#*/}" = "$needle" ]; then
            return 0
        fi
    done
    return 1
}

seen_target() {
    local needle=$1 target
    for target in "${seen_targets[@]}"; do
        if [ "$target" = "$needle" ]; then
            return 0
        fi
    done
    return 1
}

main_args=(test --workspace --locked --no-fail-fast --lib --bins)
seen_targets=()
collisions=()
for path in "$app_dir"/crates/*/tests/*.rs; do
    [ -f "$path" ] || continue
    rel=${path#"$app_dir"/crates/}
    crate=${rel%%/*}
    target=${rel##*/}
    target=${target%.rs}
    key="$crate/$target"
    if in_entries "$key"; then
        continue
    fi
    if listed_target "$target"; then
        collisions+=("$key")
        continue
    fi
    if ! seen_target "$target"; then
        seen_targets+=("$target")
        main_args+=(--test "$target")
    fi
done

first_status=0
run_step() {
    local status=0
    "$@" || status=$?
    if [ "$first_status" -eq 0 ] && [ "$status" -ne 0 ]; then
        first_status=$status
    fi
    return 0
}

run_step "$cargo" "${main_args[@]}"
for key in "${collisions[@]}"; do
    run_step "$cargo" test --locked --no-fail-fast -p "${key%%/*}" --test "${key#*/}"
done
run_step "$cargo" test --workspace --locked --no-fail-fast --doc

exit "$first_status"
