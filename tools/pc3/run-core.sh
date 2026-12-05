#!/usr/bin/env bash
# BL372: tools/pc3/run-core.sh — run every core-checklist check (SB..AS)
# in row order, unlock the session before each, 240 s cap each, write
# evidence/run-core-<time>.md with one line per check so the coordinator
# can paste it.
#
# Checks must be standalone scripts under tools/pc3/check-*.sh that
# source pc3-input-lock.sh, print PASS/FAIL with evidence, and exit 0/1.
# This runner never runs them on the test machine; the coordinator does.
#
# Usage: ./tools/pc3/run-core.sh [--timeout SECONDS] [--filter PREFIX]
#   --timeout  per-check wall-clock limit (default 240)
#   --filter   only run checks whose row prefix matches (e.g. "ca", "tb")

set -uo pipefail

# BL4239: augment PATH so runtime-dep checks (BL472) find losetup, mkfs.ext4,
# useradd, userdel, lpadmin which live in /usr/sbin or /sbin on Debian systems.
export PATH="$PATH:/usr/sbin:/sbin"

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# ── BL4239: environment pre-flight warnings ────────────────────────────
# Warn about conditions that cause known check failures when running from
# a partial checkout or ssh environment instead of a full the test machine session.
REPO_ROOT="${REPO_ROOT:-$(cd "$SCRIPT_DIR/../.." && pwd)}"
_bl4239_warnings=0
if [ ! -f "$REPO_ROOT/design/tokens.json" ]; then
    echo "WARN BL4239: design/tokens.json not found at $REPO_ROOT/design/tokens.json (check-bl200-tokens will FAIL)" >&2
    _bl4239_warnings=$((_bl4239_warnings + 1))
fi
if ! command -v cargo >/dev/null 2>&1; then
    echo "WARN BL4239: cargo not found in PATH (check-bl984-frosted-glass-validation will FAIL; run from a build host or install rustup)" >&2
    _bl4239_warnings=$((_bl4239_warnings + 1))
fi
if ! command -v sk-click >/dev/null 2>&1 && [ ! -x /usr/local/bin/sk-click ]; then
    echo "WARN BL4239: sk-click not installed at /usr/local/bin/sk-click (check-bl550-power-pane will FAIL; run tools/install-sk-click.sh first)" >&2
    _bl4239_warnings=$((_bl4239_warnings + 1))
fi
for _bl4239_cmd in losetup mkfs.ext4 useradd userdel lpadmin; do
    if ! command -v "$_bl4239_cmd" >/dev/null 2>&1; then
        echo "WARN BL4239: $_bl4239_cmd not found in PATH (check-bl472-runtime-deps may FAIL; ensure /usr/sbin and /sbin are in PATH)" >&2
        _bl4239_warnings=$((_bl4239_warnings + 1))
        break  # one warning covers all /usr/sbin commands
    fi
done
if [ "$_bl4239_warnings" -gt 0 ]; then
    echo "WARN BL4239: $_bl4239_warnings environment issue(s) detected above; some checks may fail" >&2
fi

. "$SCRIPT_DIR/harness-lib.sh"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
DATE_TAG="$(date +%Y%m%d-%H%M%S)"
RESULTS_FILE="${EVIDENCE_DIR}/run-core-${DATE_TAG}.md"
TIMEOUT_SECS=240
FILTER=""

mkdir -p "$EVIDENCE_DIR"

# ── Parse arguments ──────────────────────────────────────────────
while [[ $# -gt 0 ]]; do
    case "$1" in
        --timeout) TIMEOUT_SECS="$2"; shift 2 ;;
        --filter)  FILTER="$2"; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

# ── Core checklist row order (SB → SC → TB → WP → WN → LT → CA → AS) ──
# Each entry is a regex prefix matched against check script basenames.
# Order within a section is alphabetical by script name.
ROW_ORDER=(sb sc tb wp wn lt ca as)

# ── Collect and sort check scripts by row order ──────────────────
ORDERED_SCRIPTS=()
for prefix in "${ROW_ORDER[@]}"; do
    # Match scripts starting with the prefix followed by digits or hyphen-digits.
    for script in "${SCRIPT_DIR}"/check-${prefix}[0-9]*.sh "${SCRIPT_DIR}"/check-${prefix}-[0-9]*.sh; do
        [ -f "$script" ] || continue
        base="$(basename "$script")"
        if [ -n "$FILTER" ] && [[ ! "$base" =~ ^check-${FILTER} ]]; then
            continue
        fi
        ORDERED_SCRIPTS+=("$script")
    done
done

# Also include non-prefixed core checks that map to known rows.
for script in "${SCRIPT_DIR}"/check-wp-*.sh "${SCRIPT_DIR}"/check-session-*.sh \
              "${SCRIPT_DIR}"/check-files-*.sh "${SCRIPT_DIR}"/check-firefox-*.sh \
              "${SCRIPT_DIR}"/check-settings-*.sh "${SCRIPT_DIR}"/check-a11y-*.sh \
              "${SCRIPT_DIR}"/check-bl[0-9]*.sh; do
    [ -f "$script" ] || continue
    base="$(basename "$script")"
    # Skip if already added via prefix matching.
    already=false
    for s in "${ORDERED_SCRIPTS[@]}"; do
        [ "$s" = "$script" ] && { already=true; break; }
    done
    $already && continue
    if [ -n "$FILTER" ] && [[ ! "$base" =~ ^check-${FILTER} ]]; then
        continue
    fi
    ORDERED_SCRIPTS+=("$script")
done

if [ ${#ORDERED_SCRIPTS[@]} -eq 0 ]; then
    echo "No check scripts found matching filter '${FILTER:-*}'" >&2
    exit 1
fi

echo "BL372: running ${#ORDERED_SCRIPTS[@]} core checks with ${TIMEOUT_SECS}s timeout each"
echo "Results: $RESULTS_FILE"
echo ""

# ── Header for results markdown ──────────────────────────────────
{
    echo "# Core Checklist Run — ${DATE_TAG}"
    echo ""
    echo "| Row | Result | Reason | Evidence |"
    echo "|-----|--------|--------|----------|"
} > "$RESULTS_FILE"

# ── Unlock session helper ────────────────────────────────────────
unlock_session() {
    # If the screen is locked, try to unlock via loginctl or busctl.
    # Never fails the script; best-effort so checks can interact.
    if command -v loginctl &>/dev/null; then
        local sess
        sess=$(loginctl show-user "${USER:-$(whoami)}" --property=Sessions --value 2>/dev/null | tr ' ' '\n' | sed -n 1p || true)
        if [ -n "$sess" ]; then
            loginctl unlock-session "$sess" 2>/dev/null || true
        fi
    fi
    # Also try busctl for GNOME/KDE/Sankasi screensaver unlock.
    if command -v busctl &>/dev/null; then
        busctl --user call org.freedesktop.ScreenSaver /ScreenSaver \
            org.freedesktop.ScreenSaver SimulateUserActivity 2>/dev/null || true
    fi
}

# ── Cleanup helper: close apps opened by a check ─────────────────
cleanup_after_check() {
    # BL850: no name-based pkill and no Alt+F4 sent to "whatever is focused"; only processes started since the snapshot,
    # by PID (see harness-lib.sh).
    harness_kill_new_apps "$_before_windows" \
        sankasi-files sankasi-settings sankasi-terminal sankasi-store sankasi-launcher sankasi-hub \
        sankasi-welcome sankasi-notifications sankasi-installer firefox-esr gtk3-demo gtk4-demo xterm gnome-calculator
    sleep 1
}

# ── Extract row ID from script basename ──────────────────────────
extract_row() {
    local base="$1"
    # e.g. check-ca6-desktop-files.sh → CA6
    #      check-tb7-wifi.sh → TB7
    #      check-bl257-users-pane.sh → BL257
    echo "$base" | sed 's/^check-//;s/\.sh$//' | grep -oE '^[a-zA-Z]+[0-9]+' | tr '[:lower:]' '[:upper:]' | sed -n 1p
}

# ── Run each check ───────────────────────────────────────────────
PASS_COUNT=0
FAIL_COUNT=0
NORESULT_COUNT=0

# BL850: one persistent key daemon for the batch; stopped when the batch ends however it ends
harness_start_keyd
trap 'harness_stop_keyd' EXIT

for script in "${ORDERED_SCRIPTS[@]}"; do
    base="$(basename "$script")"
    row="$(extract_row "$base")"
    [ -z "$row" ] && row="$(echo "$base" | sed 's/^check-//;s/\.sh$//' | tr '[:lower:]' '[:upper:]')"

    echo -n "[$(date +%T)] $row ($base) ... "

    # BL850: the windows open before the check, to find any it leaves behind
    _before_windows="$(mktemp)"
    harness_snapshot "$_before_windows"

    # Unlock session before each check.
    unlock_session

    # Run with timeout, capture output.
    output=""
    exit_code=0
    timed_out=false

    if command -v timeout &>/dev/null; then
        output=$(timeout --signal=KILL "${TIMEOUT_SECS}s" bash "$script" 2>&1) || exit_code=$?
        [ "$exit_code" -eq 137 ] && timed_out=true  # SIGKILL from timeout
    else
        output=$(bash "$script" 2>&1) || exit_code=$?
    fi

    # Extract result line (PASS/FAIL/NO RESULT).
    result_line="$(echo "$output" | grep -E "^PASS |^FAIL " | tail -1 || true)"
    reason=""
    evidence=""
    result="NO RESULT"

    if [ "$timed_out" = true ]; then
        result="FAIL"
        reason="TIMEOUT after ${TIMEOUT_SECS}s"
    elif [ -n "$result_line" ]; then
        # Parse "PASS ROW reason" or "FAIL ROW reason"
        result_word="$(echo "$result_line" | awk '{print $1}')"
        reason="$(echo "$result_line" | sed "s/^${result_word} [^ ]* //")"
        case "$result_word" in
            PASS) result="PASS" ;;
            FAIL) result="FAIL" ;;
        esac
        # Extract evidence path if present.
        evidence="$(echo "$reason" | grep -oE '/[^ ]+\.(png|txt|md|log)' | tail -1 || true)"
    elif [ "$exit_code" -eq 0 ]; then
        result="PASS"
        reason="(no explicit PASS line, exit 0)"
    else
        result="FAIL"
        reason="exit code $exit_code"
        last_line="$(echo "$output" | tail -1 || echo "(no output)")"
        if [ ${#last_line} -le 80 ]; then
            reason="$reason: $last_line"
        fi
    fi

    # Count results.
    case "$result" in
        PASS) ((PASS_COUNT++)) || true ;;
        FAIL) ((FAIL_COUNT++)) || true ;;
        *)    ((NORESULT_COUNT++)) || true ;;
    esac

    echo "$result"

    # Escape pipe characters in reason for markdown table.
    reason_escaped="$(echo "$reason" | sed 's/|/\\|/g')"
    evidence_escaped="$(echo "$evidence" | sed 's/|/\\|/g')"

    # Write to results table.
    echo "| $row | $result | $reason_escaped | $evidence_escaped |" >> "$RESULTS_FILE"

    # Clean up between checks.
    cleanup_after_check
    harness_verify_clean "$base" "$_before_windows"
    rm -f "$_before_windows" "$_before_windows.pids"
done

# ── Summary ──────────────────────────────────────────────────────
{
    echo ""
    echo "## Summary"
    echo ""
    echo "- **Total:** ${#ORDERED_SCRIPTS[@]}"
    echo "- **PASS:** $PASS_COUNT"
    echo "- **FAIL:** $FAIL_COUNT"
    echo "- **NO RESULT:** $NORESULT_COUNT"
} >> "$RESULTS_FILE"

echo ""
echo "═══════════════════════════════════════════════════"
echo "BL372 Summary: ${#ORDERED_SCRIPTS[@]} checks run"
echo "  PASS: $PASS_COUNT"
echo "  FAIL: $FAIL_COUNT"
echo "  NO RESULT: $NORESULT_COUNT"
echo "  Results: $RESULTS_FILE"
echo "═══════════════════════════════════════════════════"

# Exit with failure if any check failed (for CI integration).
[ "$FAIL_COUNT" -gt 0 ] && exit 1
exit 0