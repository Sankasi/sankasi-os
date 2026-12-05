#!/usr/bin/env bash
# BL66: Boot-to-desktop time measurement on the test machine.
# Measures three phases:
#   1. Firmware → systemd target (from systemd-analyze)
#   2. Systemd target → greeter ready (from session log or journalctl)
#   3. Greeter login → compositor first frame (from SC4 marker in session log)
#
# Run on the test machine over ssh as user sankasi after a fresh boot.
# Prints PASS BL66 <evidence> if all phases are measured and total is within budget,
# or FAIL BL66 <reason> with measured partial times.
#
# Budget: total boot-to-desktop ≤ 30 s (firmware + systemd + greeter + first frame).
# This is a measurement script; the coordinator sets the final budget after seeing
# real numbers. The script reports measured times regardless of pass/fail.

set -euo pipefail

ROW="BL66"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE="$EVIDENCE_DIR/bl66_boot_to_desktop_$(date +%Y%m%d_%H%M%S).txt"
BUDGET_TOTAL_S=30

mkdir -p "$EVIDENCE_DIR"

# --- Phase 1: firmware → systemd multi-user.target ---
FIRMWARE_MS=""
KERNEL_MS=""
USERSPACE_MS=""
TOTAL_BOOT_MS=""

if command -v systemd-analyze >/dev/null 2>&1; then
 # systemd-analyze outputs lines like:
 #   Startup finished in 1.234s (firmware) + 2.345s (loader) + 3.456s (kernel) + 4.567s (userspace) = 11.602s
 ANALYZE_LINE=$(systemd-analyze 2>/dev/null | grep -i "Startup finished" || true)
 if [[ -n "$ANALYZE_LINE" ]]; then
 FIRMWARE_MS=$(echo "$ANALYZE_LINE" | grep -oP '\(([^)]+)\)' | sed -n 1p | tr -d '()' | sed 's/s$//' || true)
 KERNEL_MS=$(echo "$ANALYZE_LINE" | grep -oP '[0-9.]+s \(kernel\)' | grep -oP '[0-9.]+' || true)
 USERSPACE_MS=$(echo "$ANALYZE_LINE" | grep -oP '[0-9.]+s \(userspace\)' | grep -oP '[0-9.]+' || true)
 TOTAL_BOOT_MS=$(echo "$ANALYZE_LINE" | grep -oP '= [0-9.]+s' | grep -oP '[0-9.]+' || true)
 fi
fi

# Convert seconds strings to milliseconds for uniform comparison
sec_to_ms() {
 local s="${1:-0}"
 # Handle both "1.234" and "1234ms" formats
 s=$(echo "$s" | sed 's/ms$//')
 echo "$s" | awk '{printf "%d", $1 * 1000}'
}

FIRMWARE_MS_NUM=$(sec_to_ms "$FIRMWARE_MS")
KERNEL_MS_NUM=$(sec_to_ms "$KERNEL_MS")
USERSPACE_MS_NUM=$(sec_to_ms "$USERSPACE_MS")
TOTAL_BOOT_MS_NUM=$(sec_to_ms "$TOTAL_BOOT_MS")

# --- Phase 2: systemd target → greeter/compositor start ---
GREETER_START_MS=""
COMPOSITOR_START_MS=""

# Try session log first (compositor writes timestamps)
if [[ -f "$SESSION_LOG" ]]; then
 # Look for compositor start timestamp
 COMP_START_LINE=$(grep -iE 'Sankasi OS compositor (starting|started)|compositor init' "$SESSION_LOG" | sed -n 1p || true)
 if [[ -n "$COMP_START_LINE" ]]; then
 # Extract epoch seconds from log line if present
 COMP_EPOCH=$(echo "$COMP_START_LINE" | grep -oP '\d{10,}\.\d+' | sed -n 1p || true)
 if [[ -n "$COMP_EPOCH" ]]; then
 COMPOSITOR_START_MS=$(echo "$COMP_EPOCH" | awk '{printf "%d", $1 * 1000}')
 fi
 fi
fi

# Fallback: journalctl for display-manager / greeter service
if [[ -z "$COMPOSITOR_START_MS" ]] && command -v journalctl >/dev/null 2>&1; then
 # Get boot epoch from journal
 BOOT_EPOCH=$(journalctl -b --no-pager -o short-monotonic 2>/dev/null | sed -n 1p | grep -oP '\d+' || true)
 # Get compositor/greeter start time relative to boot
 GREETER_REL=$(journalctl -b --no-pager -u sankasi-greeter -u display-manager 2>/dev/null \
 | grep -iE 'Started|Ready' | sed -n 1p | grep -oP '^\[?\s*([0-9.]+)' | grep -oP '[0-9.]+' || true)
 if [[ -n "$GREETER_REL" && -n "$BOOT_EPOCH" ]]; then
 GREETER_START_MS=$(echo "$GREETER_REL" | awk '{printf "%d", $1 * 1000}')
 fi
fi

# --- Phase 3: compositor first frame ---
FIRST_FRAME_MS=""

if [[ -f "$SESSION_LOG" ]]; then
 FF_LINE=$(grep -i 'SC4 first_frame_presented_ms=' "$SESSION_LOG" | tail -1 || true)
 if [[ -n "$FF_LINE" ]]; then
 FIRST_FRAME_MS=$(echo "$FF_LINE" | grep -oP 'first_frame_presented_ms=\K[0-9]+' || true)
 fi
fi

# Fallback: fps_log first entry
if [[ -z "$FIRST_FRAME_MS" ]]; then
 FPS_LOG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/fps_log"
 if [[ -f "$FPS_LOG" ]]; then
 FIRST_FPS=$(head -1 "$FPS_LOG" || true)
 if [[ -n "$FIRST_FPS" ]]; then
 # fps_log doesn't have absolute timestamps; note this limitation
 FIRST_FRAME_MS="N/A (fps_log has no absolute timestamps)"
 fi
 fi
fi

# --- Slowest systemd units ---
SLOW_UNITS=""
if command -v systemd-analyze >/dev/null 2>&1; then
 SLOW_UNITS=$(systemd-analyze blame 2>/dev/null | sed -n 1,10p || true)
fi

# --- Compute totals and determine pass/fail ---
PASS=true
FAIL_REASON=""

# Total boot-to-desktop: we need at least total_boot and first_frame to compute
if [[ -z "$TOTAL_BOOT_MS" ]]; then
 PASS=false
 FAIL_REASON="could not measure systemd boot time (systemd-analyze unavailable or no output)"
elif [[ -z "$FIRST_FRAME_MS" || "$FIRST_FRAME_MS" == "N/A"* ]]; then
 PASS=false
 FAIL_REASON="could not measure compositor first frame time (no SC4 marker in session log)"
else
 # Total = systemd boot + first frame ms (first frame is relative to compositor start,
 # which happens during userspace, so we add it to the userspace portion)
 TOTAL_DESKTOP_MS=$((TOTAL_BOOT_MS_NUM + FIRST_FRAME_MS))
 TOTAL_DESKTOP_S=$(echo "$TOTAL_DESKTOP_MS" | awk '{printf "%.1f", $1 / 1000}')
 BUDGET_EXCEEDED=$(echo "$TOTAL_DESKTOP_S $BUDGET_TOTAL_S" | awk '{print ($1 > $2) ? "yes" : "no"}')
 if [[ "$BUDGET_EXCEEDED" == "yes" ]]; then
 PASS=false
 FAIL_REASON="total boot-to-desktop ${TOTAL_DESKTOP_S}s exceeds budget ${BUDGET_TOTAL_S}s"
 fi
fi

# --- Write evidence ---
{
 echo "Row: $ROW"
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo ""
 echo "=== Phase 1: Firmware → Systemd Target ==="
 echo "Firmware: ${FIRMWARE_MS:-N/A}s (${FIRMWARE_MS_NUM} ms)"
 echo "Kernel: ${KERNEL_MS:-N/A}s (${KERNEL_MS_NUM} ms)"
 echo "Userspace: ${USERSPACE_MS:-N/A}s (${USERSPACE_MS_NUM} ms)"
 echo "Total systemd boot: ${TOTAL_BOOT_MS:-N/A}s (${TOTAL_BOOT_MS_NUM} ms)"
 echo ""
 echo "=== Phase 2: Systemd → Greeter/Compositor Start ==="
 echo "Greeter start offset: ${GREETER_START_MS:-N/A} ms"
 echo "Compositor start: ${COMPOSITOR_START_MS:-N/A} ms"
 echo ""
 echo "=== Phase 3: Compositor First Frame ==="
 echo "First frame presented: ${FIRST_FRAME_MS:-N/A} ms after compositor start"
 echo ""
 if [[ -n "$TOTAL_BOOT_MS" && -n "$FIRST_FRAME_MS" && "$FIRST_FRAME_MS" != "N/A"* ]]; then
 TOTAL_DESKTOP_MS=$((TOTAL_BOOT_MS_NUM + FIRST_FRAME_MS))
 TOTAL_DESKTOP_S=$(echo "$TOTAL_DESKTOP_MS" | awk '{printf "%.1f", $1 / 1000}')
 echo "=== Total Boot-to-Desktop ==="
 echo "Measured: ${TOTAL_DESKTOP_S}s (${TOTAL_DESKTOP_MS} ms)"
 echo "Budget: ${BUDGET_TOTAL_S}s"
 echo ""
 fi
 echo "=== Top 10 Slowest Systemd Units ==="
 echo "${SLOW_UNITS:-N/A (systemd-analyze blame unavailable)}"
 echo ""
 echo "=== Source Files ==="
 echo "session_log: ${SESSION_LOG} ($([ -f "$SESSION_LOG" ] && echo "exists" || echo "missing"))"
 echo "fps_log: ${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/fps_log ($([ -f "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/fps_log" ] && echo "exists" || echo "missing"))"
} > "$EVIDENCE"

# --- Output result ---
if $PASS; then
 echo "PASS $ROW boot-to-desktop ${TOTAL_DESKTOP_S}s ≤ ${BUDGET_TOTAL_S}s budget — $EVIDENCE"
else
 echo "FAIL $ROW $FAIL_REASON — $EVIDENCE"
 exit 1
fi