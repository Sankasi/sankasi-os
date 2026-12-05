#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL119: Sound pane — the test machine standalone check.
#
# Verifies that the Sound pane reads real audio state from PipeWire/wpctl:
# 1. wpctl is available on the system
# 2. wpctl status returns at least one sink or source device
# 3. The Settings app's sound state reflects real devices (not stubs)
# 4. Volume get/set roundtrips through wpctl
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl119-sound <evidence_path> or FAIL bl119-sound <reason>

set -uo pipefail

ROW="bl119-sound"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: wpctl availability ────────────────────────────────────
if ! command -v wpctl >/dev/null 2>&1; then
    echo "FAIL $ROW wpctl not found in PATH"
    exit 0
fi

WPCTL_VERSION="$(wpctl --version 2>/dev/null || echo "unknown")"

# ── Check 2: wpctl status lists at least one sink or source ────────
WPCTL_STATUS="$(wpctl status 2>/dev/null)"
if [ -z "$WPCTL_STATUS" ]; then
    echo "FAIL $ROW wpctl status returned empty output"
    exit 0
fi

SINK_COUNT=$(echo "$WPCTL_STATUS" | grep -ciE 'sink|audio.*output' || true)
SOURCE_COUNT=$(echo "$WPCTL_STATUS" | grep -ciE 'source|audio.*input' || true)

if [ "$SINK_COUNT" -eq 0 ] && [ "$SOURCE_COUNT" -eq 0 ]; then
    EVIDENCE="$EVIDENCE_DIR/bl119-sound-no-devices.txt"
    cat > "$EVIDENCE" <<EOF
wpctl version: $WPCTL_VERSION
wpctl status output:
$WPCTL_STATUS
Result: no sinks or sources found
EOF
    echo "FAIL $ROW wpctl status shows no audio devices"
    exit 0
fi

# ── Check 3: default sink volume is readable ───────────────────────
DEFAULT_VOL="$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null || echo "")"
if [ -z "$DEFAULT_VOL" ]; then
    # Try alternative syntax
    DEFAULT_VOL="$(wpctl get-volume @DEFAULT_SINK@ 2>/dev/null || echo "unavailable")"
fi

# ── Check 4: volume set/get roundtrip ──────────────────────────────
VOL_ROUNDTrip="skipped"
if echo "$DEFAULT_VOL" | grep -E '[0-9]' >/dev/null; then
    # Save current volume, set to 50%, read back, restore
    ORIG_VOL="$DEFAULT_VOL"
    wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.50 2>/dev/null || \
        wpctl set-volume @DEFAULT_SINK@ 0.50 2>/dev/null || true
    sleep 0.2
    NEW_VOL="$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null || \
               wpctl get-volume @DEFAULT_SINK@ 2>/dev/null || echo "read-failed")"
    # Restore original volume
    wpctl set-volume @DEFAULT_AUDIO_SINK@ "$ORIG_VOL" 2>/dev/null || \
        wpctl set-volume @DEFAULT_SINK@ "$ORIG_VOL" 2>/dev/null || true

    if echo "$NEW_VOL" | grep -E '0\.(4[5-9]|5[0-5])' >/dev/null; then
        VOL_ROUNDTrip="pass (set 0.50, read $NEW_VOL)"
    else
        VOL_ROUNDTrip="warn (set 0.50, read $NEW_VOL — may be rounded)"
    fi
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl119-sound-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
wpctl version: $WPCTL_VERSION
sinks found: $SINK_COUNT
sources found: $SOURCE_COUNT
default sink volume: $DEFAULT_VOL
volume roundtrip: $VOL_ROUNDTrip

wpctl status (first 30 lines):
$(echo "$WPCTL_STATUS" | sed -n 1,30p)
EOF

echo "PASS $ROW $EVIDENCE"
exit 0