#!/usr/bin/env bash
# BL167: run all real-app tests across the workspace and write evidence.
#
# Discovers every integration test whose filename contains "real" (plus known
# real-app tests like bl70_firefox_regression), runs each with
# SANKASI_REAL_APPS=1, parses cargo test output for per-test PASS/FAIL counts,
# and writes a timestamped report to evidence/ci/<date>-real-apps.txt.
#
# A test that skips when its client is missing is NOT a pass under
# SANKASI_REAL_APPS=1 — it must fail. Never weaken a test to pass.
#
# Usage: tools/real-app-nightly.sh
# Output: evidence/ci/<YYYY-MM-DD>-real-apps.txt
# Exit: 0 if all tests pass, 1 otherwise.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

DATE="$(date +%Y-%m-%d)"
EVIDENCE_DIR="$REPO_ROOT/evidence/ci"
mkdir -p "$EVIDENCE_DIR"
REPORT="$EVIDENCE_DIR/${DATE}-real-apps.txt"

export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"

# Resolve the cargo package name for a given directory by reading Cargo.toml.
pkg_name_for_dir() {
    local dir="$1"
    while [ "$dir" != "$REPO_ROOT" ] && [ "$dir" != "/" ]; do
        if [ -f "$dir/Cargo.toml" ]; then
            grep -m1 '^name' "$dir/Cargo.toml" 2>/dev/null | sed 's/.*"\(.*\)".*/\1/'
            return
        fi
        dir="$(dirname "$dir")"
    done
}

# Discover real-app test binaries.
# Strategy: find all .rs files under */tests/ matching *real*, plus known
# real-app tests that don't have "real" in their name (e.g. bl70_firefox_regression).
discover_tests() {
    local -A seen
    local results=()

    # Find test files with "real" in the name.
    while IFS= read -r -d '' f; do
        local base
        base="$(basename "$f" .rs)"
        local dir
        dir="$(dirname "$f")"
        local pkg
        pkg="$(pkg_name_for_dir "$dir")"
        if [ -z "$pkg" ]; then continue; fi
        local key="${pkg}::${base}"
        if [ -z "${seen[$key]+x}" ]; then
            seen[$key]=1
            results+=("$key")
        fi
    done < <(find "$REPO_ROOT" -path '*/tests/*' -name '*real*' -name '*.rs' \
             -not -path '*/target/*' -print0 2>/dev/null)

    # Known real-app tests without "real" in the filename.
    local extra_patterns=("bl70_firefox_regression")
    while IFS= read -r -d '' f; do
        local base
        base="$(basename "$f" .rs)"
        for pat in "${extra_patterns[@]}"; do
            if [[ "$base" == "$pat" ]]; then
                local dir
                dir="$(dirname "$f")"
                local pkg
                pkg="$(pkg_name_for_dir "$dir")"
                if [ -z "$pkg" ]; then continue; fi
                local key="${pkg}::${base}"
                if [ -z "${seen[$key]+x}" ]; then
                    seen[$key]=1
                    results+=("$key")
                fi
                break
            fi
        done
    done < <(find "$REPO_ROOT" -path '*/tests/*' -name '*.rs' \
             -not -path '*/target/*' -print0 2>/dev/null)

    printf '%s\n' "${results[@]+"${results[@]}"}"
}

echo "=== BL167 Real App Nightly Test Run ===" | tee "$REPORT"
echo "Date: $DATE" | tee -a "$REPORT"
echo "Host: $(hostname)" | tee -a "$REPORT"
echo "" | tee -a "$REPORT"

TESTS_DISCOVERED=$(discover_tests)
if [ -z "$TESTS_DISCOVERED" ]; then
    echo "WARNING: no real-app tests discovered in workspace" | tee -a "$REPORT"
    echo "RESULT: SKIP (no tests found)" | tee -a "$REPORT"
    exit 0
fi

TOTAL_PASS=0
TOTAL_FAIL=0
TOTAL_TESTS=0

while IFS= read -r test_entry; do
    [ -z "$test_entry" ] && continue
    pkg="${test_entry%%::*}"
    test_name="${test_entry##*::}"

    echo -n "[$pkg] $test_name ... " | tee -a "$REPORT"

    rc=0
    extra_args=()
    # Execute opt-in external app tests, including the real AT-SPI session.
    if [ "$test_name" = bl154_thunderbird_real_app ] || [ "$test_name" = bl448_atspi_real_apps ]; then extra_args=(-- --ignored); fi
    output=$(SANKASI_REAL_APPS=1 cargo test -p "$pkg" --test "$test_name" "${extra_args[@]}" 2>&1) || rc=$?

    # Parse per-test results from cargo output.
    passed=$(echo "$output" | grep '^test result:' | grep -oE '[0-9]+ passed' | awk '{s+=$1} END{print s+0}')
    failed=$(echo "$output" | grep '^test result:' | grep -oE '[0-9]+ failed' | awk '{s+=$1} END{print s+0}')

    TOTAL_TESTS=$((TOTAL_TESTS + passed + failed))

    if [ "$rc" -ne 0 ] || [ "$failed" -gt 0 ]; then
        echo "FAIL ($passed passed, $failed failed)" | tee -a "$REPORT"
        echo "$output" | grep -E '^(error|thread .* panicked|---- |test .* FAILED)' | head -10 | sed 's/^/    /' >> "$REPORT"
        TOTAL_FAIL=$((TOTAL_FAIL + 1))
    elif [ "$passed" -eq 0 ]; then
        # No tests ran under SANKASI_REAL_APPS=1 is a failure, never a pass.
        echo "FAIL (no tests ran — client likely missing)" | tee -a "$REPORT"
        TOTAL_FAIL=$((TOTAL_FAIL + 1))
    else
        echo "PASS ($passed passed)" | tee -a "$REPORT"
        TOTAL_PASS=$((TOTAL_PASS + 1))
    fi
done <<< "$TESTS_DISCOVERED"

echo "" | tee -a "$REPORT"
echo "=== Summary ===" | tee -a "$REPORT"
echo "Test suites: $((TOTAL_PASS + TOTAL_FAIL))" | tee -a "$REPORT"
echo "Individual tests: $TOTAL_TESTS" | tee -a "$REPORT"
echo "Suites PASS: $TOTAL_PASS" | tee -a "$REPORT"
echo "Suites FAIL: $TOTAL_FAIL" | tee -a "$REPORT"
echo "" | tee -a "$REPORT"

if [ "$TOTAL_FAIL" -gt 0 ]; then
    echo "RESULT: FAIL" | tee -a "$REPORT"
    exit 1
else
    echo "RESULT: PASS" | tee -a "$REPORT"
    exit 0
fi