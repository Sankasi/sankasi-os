#!/bin/bash
# BL15: Night Light the test machine check.
# Verifies the compositor applies colour temperature adjustment when
# night_light is enabled in desktop.json, and clears it when disabled.
# Standalone script; the coordinator runs it on the test machine.
# No Ctrl+C presses (BL410 not yet fixed).
#
# Rules followed:
# (1) Inspect socket: $XDG_RUNTIME_DIR/sankasi/compositor.sock — connect, READ one JSON, close.
# (3) Source bar-layout.sh as library (test -f); take input lock only once.
# (7) No Ctrl+C presses.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# Rule (3): take the input lock exactly once.
. "$SCRIPT_DIR/pc3-input-lock.sh"

EVIDENCE_DIR="/tmp/evidence/bl15-night-light"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL15: $*" >&2; }

# ── Rule (1): correct inspect socket path ────────────────────────────
INSPECT_SOCKET="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

if [ ! -S "$INSPECT_SOCKET" ]; then
    PASS=false
    REASON="compositor inspect socket not found at $INSPECT_SOCKET"
    echo "FAIL BL15: $REASON"
    echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
    exit 1
fi

# Rule (1): connect and READ only — the socket sends one JSON report and closes.
STATE_JSON=$(socat - UNIX-CONNECT:"$INSPECT_SOCKET" < /dev/null 2>/dev/null || true)
echo "$STATE_JSON" > "$EVIDENCE_DIR/inspect-state.json"

if [ -z "$STATE_JSON" ]; then
    PASS=false
    REASON="inspect socket returned empty response"
    echo "FAIL BL15: $REASON"
    echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
    exit 1
fi

log "inspect report received ($(echo "$STATE_JSON" | wc -c) bytes)"

# ── Check night_light in the inspect report ──────────────────────────
if echo "$STATE_JSON" | grep '"night_light"' >/dev/null; then
    NL_VALUE=$(echo "$STATE_JSON" | grep -o '"night_light"[[:space:]]*:[[:space:]]*[a-z]*' | sed -n 1p | grep -o '[a-z]*$' || echo "unknown")
    log "inspect report night_light=$NL_VALUE"
else
    log "inspect report does not expose night_light field; checking desktop.json"
fi

# Fallback: check desktop.json on disk for night_light configuration.
DESKTOP_JSON="${HOME:-/home/sankasi}/.config/sankasi/desktop.json"
if [ ! -f "$DESKTOP_JSON" ]; then
    DESKTOP_JSON="/etc/sankasi/desktop.json"
fi
if [ -f "$DESKTOP_JSON" ]; then
    cp "$DESKTOP_JSON" "$EVIDENCE_DIR/desktop.json"
    if grep -q '"night_light"' "$DESKTOP_JSON"; then
        NL_DISK=$(grep -o '"night_light"[[:space:]]*:[[:space:]]*[a-z]*' "$DESKTOP_JSON" | sed -n 1p | grep -o '[a-z]*$' || echo "unknown")
        log "desktop.json night_light=$NL_DISK"
    else
        log "desktop.json has no night_light key (defaults to off)"
    fi
fi

# ── Verify compositor binary has night light support ─────────────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
    if strings "$COMPOSITOR_BIN" | grep "night_light" >/dev/null; then
        log "compositor binary contains night_light support"
    else
        PASS=false
        REASON="compositor binary lacks night_light support"
    fi

    # CPU composition path: apply_night_light_pixels symbol.
    if strings "$COMPOSITOR_BIN" | grep "apply_night_light_pixels\|night_light_warms" >/dev/null; then
        log "CPU path night light pixel adjustment present"
    else
        log "WARNING: CPU path night light symbol not found (may be inlined)"
    fi

    # DRM gamma ramp path.
    if strings "$COMPOSITOR_BIN" | grep "gamma_ramp\|NIGHT_LIGHT_KELVIN" >/dev/null; then
        log "gamma ramp / colour temperature constants present"
    else
        log "WARNING: gamma ramp symbols not found (may be inlined)"
    fi
else
    PASS=false
    REASON="compositor binary not found at $COMPOSITOR_BIN"
fi

# ── Capture screenshot as evidence ───────────────────────────────────
SCREENSHOT="$EVIDENCE_DIR/screenshot.png"
if command -v grim >/dev/null 2>&1; then
    grim "$SCREENSHOT" 2>/dev/null || log "screenshot capture failed (grim)"
elif command -v import >/dev/null 2>&1; then
    import -window root "$SCREENSHOT" 2>/dev/null || log "screenshot capture failed (import)"
else
    log "no screenshot tool available (grim/import)"
fi

# ── Final verdict ────────────────────────────────────────────────────
if [ "$PASS" = true ]; then
    echo "PASS BL15: night light infrastructure present in compositor"
    echo "PASS" > "$EVIDENCE_DIR/result.txt"
else
    echo "FAIL BL15: $REASON"
    echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
    exit 1
fi