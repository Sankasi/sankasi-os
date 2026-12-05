#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

# BL323: Screencopy protocol support and recording indicator in the bar.
#
# MEASURED ASSERTION: verifies the compositor advertises a screencopy
# protocol (ext-image-copy-capture-v1 or wlr-screencopy-unstable-v1) via
# wayland-info, AND that the bar layout contains a capture/recording
# indicator element. PASS only when both conditions are met.
#
# Standalone: uses only bash + wayland-info + bar-layout.sh (installed on the test machine).
# Outputs exactly: PASS bl323-screencopy <evidence_path>
# or:              FAIL bl323-screencopy <reason>

set -euo pipefail

ROW="bl323-screencopy"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Pre-flight checks ────────────────────────────────────────────
if ! command -v wayland-info >/dev/null 2>&1; then
    fail "wayland-info not installed"
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    fail "WAYLAND_DISPLAY not set (no Wayland session)"
fi

# Source bar-layout.sh for bx helper (CHECK-RULES rule 2).
if [ -f "${SCRIPT_DIR}/bar-layout.sh" ]; then
    . "${SCRIPT_DIR}/bar-layout.sh"
else
    fail "bar-layout.sh not found at ${SCRIPT_DIR}/bar-layout.sh"
fi

# ── Check 1: Screencopy protocol advertised ──────────────────────
WAYLAND_OUTPUT=$(timeout 10 wayland-info -g 2>/dev/null || true)

if [ -z "$WAYLAND_OUTPUT" ]; then
    fail "wayland-info returned no output"
fi

HAS_SCREENCOPY=false
SCREENCOPY_PROTO=""
if echo "$WAYLAND_OUTPUT" | grep -E 'ext_image_copy_capture_v1|ext-image-copy-capture' >/dev/null; then
    HAS_SCREENCOPY=true
    SCREENCOPY_PROTO="ext-image-copy-capture-v1"
elif echo "$WAYLAND_OUTPUT" | grep -E 'zwlr_screencopy_manager_v1|wlr-screencopy' >/dev/null; then
    HAS_SCREENCOPY=true
    SCREENCOPY_PROTO="wlr-screencopy-unstable-v1"
fi

# ── Check 2: Recording indicator element in bar layout ───────────
HAS_INDICATOR=false
INDICATOR_KIND=""
for kind in capture recording screen-capture capture-indicator recorder; do
    if bx "$kind" >/dev/null 2>&1; then
        HAS_INDICATOR=true
        INDICATOR_KIND="$kind"
        break
    fi
done

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL323 Screencopy Protocol Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "=== Advertised screencopy globals ==="
    echo "$WAYLAND_OUTPUT" | grep -iE 'screencopy|image.copy.capture' || echo "(none found)"
    echo ""
    echo "Screencopy protocol present: $HAS_SCREENCOPY ($SCREENCOPY_PROTO)"
    echo ""
    echo "=== Bar recording indicator ==="
    echo "Indicator element found: $HAS_INDICATOR (kind: ${INDICATOR_KIND:-(none)})"
    echo ""
    if [ "$HAS_SCREENCOPY" = true ] && [ "$HAS_INDICATOR" = true ]; then
        echo "Result: PASS — screencopy protocol advertised and indicator present"
    else
        echo "Result: FAIL — missing screencopy support or indicator"
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ "$HAS_SCREENCOPY" = true ] && [ "$HAS_INDICATOR" = true ]; then
    pass "$EVIDENCE_FILE"
else
    MISSING=""
    [ "$HAS_SCREENCOPY" != true ] && MISSING="screencopy protocol (ext-image-copy-capture or wlr-screencopy)"
    [ "$HAS_INDICATOR" != true ] && {
        [ -n "$MISSING" ] && MISSING="$MISSING, "
        MISSING="${MISSING}bar recording indicator element"
    }
    fail "missing: $MISSING"
fi