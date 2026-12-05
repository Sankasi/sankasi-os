#!/usr/bin/env bash
# BL307: tools/pc3/run-all.sh — run every tools/pc3 check one at a time
# with a per-check timeout, unlock/clean up between checks (close apps
# it opened, never reboot), write a results table file.
#
# Output: ~/.local/state/sankasi/evidence/pc3-run-all-<date>.txt
# Format: CHECK | RESULT | LAST_LINE | SCREENSHOT
#
# Usage: ./tools/pc3/run-all.sh [--timeout SECONDS] [--filter PATTERN]
#   --timeout  per-check wall-clock limit (default 120s)
#   --filter   only run checks whose basename matches this glob
#
# Never reboots the test machine. Cleans up by killing orphaned app processes and
# closing any windows the check may have opened via wmctrl/sk-press.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/harness-lib.sh"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"
DATE_TAG="$(date +%Y%m%d-%H%M%S)"
RESULTS_FILE="${EVIDENCE_DIR}/pc3-run-all-${DATE_TAG}.txt"
TIMEOUT_SECS=120
FILTER=""

mkdir -p "$EVIDENCE_DIR"

# ── Parse arguments ──────────────────────────────────────────────
while [[ $# -gt 0 ]]; do
    case "$1" in
        --timeout)
            TIMEOUT_SECS="$2"
            shift 2
            ;;
        --filter)
            FILTER="$2"
            shift 2
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

# ── Collect check scripts ────────────────────────────────────────
CHECKS=()
for script in "${SCRIPT_DIR}"/check-*.sh; do
    [ -f "$script" ] || continue
    base="$(basename "$script")"
    if [ -n "$FILTER" ]; then
        # shellcheck disable=SC2254
        case "$base" in
            $FILTER) ;;
            *) continue ;;
        esac
    fi
    CHECKS+=("$script")
done

if [ ${#CHECKS[@]} -eq 0 ]; then
    echo "No check scripts found matching filter '${FILTER:-*}'" >&2
    exit 1
fi

echo "BL307: running ${#CHECKS[@]} checks with ${TIMEOUT_SECS}s timeout each"
echo "Results: $RESULTS_FILE"
echo ""

# ── Header for results table ─────────────────────────────────────
printf "%-50s | %-10s | %-60s | %s\n" "CHECK" "RESULT" "LAST_LINE" "SCREENSHOT" > "$RESULTS_FILE"
printf "%s\n" "$(printf '%.0s-' {1..180})" >> "$RESULTS_FILE"

# ── Cleanup function: close apps opened by a check ───────────────
cleanup_after_check() {
    # BL850: no name-based pkill and no Alt+F4 sent to "whatever is focused" (it could close the bar, a dialog or an owner
    # window). The check's own apps are closed by its PID-tracked cleanup (pc3-input-lock.sh, pc3-track.sh), and the apps
    # that were not running before it started are closed by PID here.
    harness_kill_new_apps "$_before_windows" \
        sankasi-files sankasi-settings sankasi-terminal sankasi-store sankasi-launcher sankasi-hub \
        sankasi-welcome sankasi-notifications sankasi-installer firefox-esr gtk3-demo gtk4-demo xterm gnome-calculator
    sleep 1
}

# ── Find the newest screenshot in a directory ────────────────────
newest_screenshot() {
    ls -t "${SCREENSHOT_DIR}"/*.png 2>/dev/null | sed -n 1p || echo "(none)"
}

# ── Run each check ───────────────────────────────────────────────
PASS_COUNT=0
FAIL_COUNT=0
NORESULT_COUNT=0

# BL850: one persistent key daemon for the batch; stopped when the batch ends however it ends
harness_start_keyd
trap 'harness_stop_keyd' EXIT

for script in "${CHECKS[@]}"; do
    base="$(basename "$script" .sh)"
    echo -n "[$(date +%T)] Running $base ... "

    # BL850: the windows open before the check, to find any it leaves behind
    _before_windows="$(mktemp)"
    harness_snapshot "$_before_windows"

    # Record pre-check screenshot so we can detect new ones.
    pre_shot="$(newest_screenshot)"

    # Run the check with a timeout, capturing its output.
    output=""
    exit_code=0
    timed_out=false

    if command -v timeout &>/dev/null; then
        # Run the check in its own process group via setsid so timeout
        # can kill the entire tree (including children stuck in D state).
        # --kill-after=5 sends SIGKILL 5s after the initial SIGTERM if
        # the process group hasn't exited yet. This prevents checks with
        # uninterruptible children (e.g. sk-press in Wayland protocol
        # wait) from blocking the suite indefinitely.
        output=$(timeout --kill-after=5 "${TIMEOUT_SECS}s" setsid bash "$script" 2>&1) || exit_code=$?
        # timeout returns 124 on timeout, 137 on SIGKILL.
        if [ "$exit_code" -eq 124 ] || [ "$exit_code" -eq 137 ]; then
            timed_out=true
        fi
    else
        # Fallback: no timeout binary available, run without limit.
        output=$(bash "$script" 2>&1) || exit_code=$?
    fi

    # Extract the last meaningful line (PASS/FAIL/NO-RESULT or last non-empty).
    last_line="$(echo "$output" | grep -E "PASS|FAIL|NO-RESULT|NOT-RUN" | tail -1 || true)"
    if [ -z "$last_line" ]; then
        last_line="$(echo "$output" | tail -1 || echo "(no output)")"
    fi
    # Truncate last_line to fit the table column.
    if [ ${#last_line} -gt 60 ]; then
        last_line="${last_line:0:57}..."
    fi

    # Determine result.
    result="NO-RESULT"
    if [ "$timed_out" = true ]; then
        result="FAIL"
        last_line="TIMEOUT after ${TIMEOUT_SECS}s"
    elif echo "$output" | grep "PASS" >/dev/null; then
        result="PASS"
    elif echo "$output" | grep "FAIL" >/dev/null; then
        result="FAIL"
    fi

    # Find the newest screenshot produced by this check.
    post_shot="$(newest_screenshot)"
    screenshot="(none)"
    if [ "$post_shot" != "$pre_shot" ] && [ "$post_shot" != "(none)" ]; then
        screenshot="$(basename "$post_shot")"
    fi

    # Count results.
    case "$result" in
        PASS) ((PASS_COUNT++)) || true ;;
        FAIL) ((FAIL_COUNT++)) || true ;;
        *) ((NORESULT_COUNT++)) || true ;;
    esac

    echo "$result"

    # Write to results table.
    printf "%-50s | %-10s | %-60s | %s\n" "$base" "$result" "$last_line" "$screenshot" >> "$RESULTS_FILE"

    # Clean up between checks: close apps, never reboot.
    cleanup_after_check
    harness_verify_clean "$base" "$_before_windows"
    rm -f "$_before_windows" "$_before_windows.pids"
done

# ── Summary ──────────────────────────────────────────────────────
echo ""
echo "═══════════════════════════════════════════════════"
echo "BL307 Summary: ${#CHECKS[@]} checks run"
echo "  PASS:      $PASS_COUNT"
echo "  FAIL:      $FAIL_COUNT"
echo "  NO-RESULT: $NORESULT_COUNT"
echo "Results: $RESULTS_FILE"
echo "═══════════════════════════════════════════════════"

# Append summary to results file.
{
    echo ""
    echo "SUMMARY: ${#CHECKS[@]} checks, $PASS_COUNT PASS, $FAIL_COUNT FAIL, $NORESULT_COUNT NO-RESULT"
} >> "$RESULTS_FILE"

# Exit with failure if any check failed (for CI integration).
if [ "$FAIL_COUNT" -gt 0 ]; then
    exit 1
fi
exit 0