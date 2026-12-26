#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
app_dir=$(cd "$script_dir/../.." && pwd)
cargo=${CARGO:-cargo}

case ${HAS_GPU:-} in
    true)
        gpu_mode=1
        ;;
    false)
        gpu_mode=0
        ;;
    *)
        echo "HAS_GPU must be true or false (got '${HAS_GPU:-}')" >&2
        exit 2
        ;;
esac

cd "$app_dir"

log_file=$(mktemp "${TMPDIR:-/tmp}/drydock-ci-test.XXXXXX")
trap 'rm -f "$log_file"' EXIT

first_status=0
run_step() {
    local status=0
    "$@" 2>&1 | tee -a "$log_file" || status=${PIPESTATUS[0]}
    if [ "$first_status" -eq 0 ] && [ "$status" -ne 0 ]; then
        first_status=$status
    fi
    return 0
}

print_failures() {
    printf '\nFailed tests:\n'
    awk '
        function emit() {
            if (!grab) return
            key = msg
            gsub(/\([0-9]+\)/, "", key)
            if (!(key in seen) && shown < 10) {
                print msg
                shown++
            }
            seen[key] = 1
            grab = 0
        }
        /panicked at/ {
            if (grab) emit()
            msg = $0
            n = 0
            grab = 1
            next
        }
        grab && (/^$/ || /^note:/ || n == 8) {
            emit()
            next
        }
        grab {
            msg = msg "\n" $0
            n++
        }
        END { emit() }
    ' "$log_file"
    awk '
        /^error:/ {
            if (!($0 in seen)) {
                print
                seen[$0] = 1
            }
            in_error = 1
            next
        }
        in_error && /^[[:space:]]+`/ {
            if (!($0 in seen)) {
                print
                seen[$0] = 1
            }
            next
        }
        { in_error = 0 }
    ' "$log_file"
}

if [ "$gpu_mode" = 1 ]; then
    run_step "$cargo" test --workspace --locked --no-fail-fast
    if [ "$first_status" -ne 0 ]; then
        print_failures
    fi
    exit "$first_status"
fi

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
for entry in ${entries[@]+"${entries[@]}"}; do
    printf '%s\n' "$entry"
done
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    {
        printf '### Graphics tests skipped\n\n'
        printf '%s\n\n' "$skip_report"
        for entry in ${entries[@]+"${entries[@]}"}; do
            printf -- '- `%s`\n' "$entry"
        done
    } >> "$GITHUB_STEP_SUMMARY"
fi

in_entries() {
    local needle=$1 entry
    for entry in ${entries[@]+"${entries[@]}"}; do
        if [ "$entry" = "$needle" ]; then
            return 0
        fi
    done
    return 1
}

listed_target() {
    local needle=$1 entry
    for entry in ${entries[@]+"${entries[@]}"}; do
        if [ "${entry#*/}" = "$needle" ]; then
            return 0
        fi
    done
    return 1
}

seen_target() {
    local needle=$1 target
    for target in ${seen_targets[@]+"${seen_targets[@]}"}; do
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
    # A file its crate's tests/it.rs lists is part of that one program, not a target of its own.
    it=$app_dir/crates/$crate/tests/it.rs
    if [ "$target" != "it" ] && [ -f "$it" ] && grep -qF "#[path = \"$target.rs\"]" "$it"; then
        continue
    fi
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

run_step "$cargo" "${main_args[@]}"
for key in ${collisions[@]+"${collisions[@]}"}; do
    run_step "$cargo" test --locked --no-fail-fast -p "${key%%/*}" --test "${key#*/}"
done
run_step "$cargo" test --workspace --locked --no-fail-fast --doc

if [ "$first_status" -ne 0 ]; then
    print_failures
fi

exit "$first_status"
