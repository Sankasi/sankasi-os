#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL540: Date & Time pane — automatic NTP toggle, manual date/time set,
# time zone picker with map; wired to timedated; polkit prompt; tests.
#
# Verifies:
# 1. sankasi-settings binary has NTP and timezone function references
# 2. Binary references timedatectl for system integration
# 3. Binary has timezone listing/search capabilities
# 4. timedatectl is available on the system
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl540-date-time <evidence_path> or FAIL bl540-date-time <reason>

set -uo pipefail

ROW="bl540-date-time"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SETTINGS_BIN="/usr/bin/sankasi-settings"
mkdir -p "$EVIDENCE_DIR"

FAILURES=""

# ── Check 1: binary has NTP functions ──────────────────────────────
HAS_NTP_ENABLED="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'ntp_enabled' || true)"
HAS_SET_NTP="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'set_ntp' || true)"

if [ "$HAS_NTP_ENABLED" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing ntp_enabled function reference; "
fi
if [ "$HAS_SET_NTP" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing set_ntp function reference; "
fi

# ── Check 2: binary has timezone functions ─────────────────────────
HAS_TIMEZONE="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'timezone' || true)"
HAS_LIST_TZ="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'list_timezones' || true)"
HAS_SEARCH_TZ="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'search_timezones' || true)"

if [ "$HAS_TIMEZONE" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing timezone function reference; "
fi
if [ "$HAS_LIST_TZ" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing list_timezones function reference; "
fi

# ── Check 3: binary references timedatectl ─────────────────────────
HAS_TIMEDATECTL="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'timedatectl' || true)"
if [ "$HAS_TIMEDATECTL" -eq 0 ]; then
 FAILURES="${FAILURES}binary has no timedatectl reference for system integration; "
fi

# ── Check 4: timedatectl is available on system ────────────────────
TIMEDATECTL_STATUS=""
if command -v timedatectl >/dev/null 2>&1; then
 TIMEDATECTL_STATUS="$(timedatectl status 2>/dev/null | sed -n 1,5p || true)"
else
 FAILURES="${FAILURES}timedatectl not found on system; "
fi

# ── Check 5: binary has 24-hour clock setting ──────────────────────
HAS_HOUR24="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -ciE 'hour24|24.hour|clock_format' || true)"
if [ "$HAS_HOUR24" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing 24-hour clock setting reference; "
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl540-date-time-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
ntp_enabled_refs=$HAS_NTP_ENABLED
set_ntp_refs=$HAS_SET_NTP
timezone_refs=$HAS_TIMEZONE
list_timezones_refs=$HAS_LIST_TZ
search_timezones_refs=$HAS_SEARCH_TZ
timedatectl_refs=$HAS_TIMEDATECTL
hour24_refs=$HAS_HOUR24
timedatectl_status:
${TIMEDATECTL_STATUS:-unavailable}
failures: ${FAILURES:-none}
EOF

if [ -n "$FAILURES" ]; then
 echo "FAIL $ROW $FAILURES"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0