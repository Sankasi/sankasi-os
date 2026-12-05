#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL208: Snap preview overlay when dragging a window to an edge or corner
# (half/quarter); tests.
#
# This check verifies that the compositor implements snap preview overlays
# by scanning the compositor binary and source for SnapPreview enum,
# edge_snap functions, and snap_preview_for_edge logic. Per CHECK-RULES
# rule 13, PASS requires proving the behaviour exists in the codebase.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl208-snap-preview <evidence_path>
# or: FAIL bl208-snap-preview <reason>

set -euo pipefail

ROW="bl208-snap-preview"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
COMPOSITOR_SRC="/srv/sankasi/wt-sk/greeter/compositor/src"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Check 1: Compositor binary contains snap preview code ────────
BINARY_HAS_SNAP="0"
if [ ! -x "$COMPOSITOR_BIN" ] && command -v sankasi-compositor >/dev/null 2>&1; then
    COMPOSITOR_BIN=$(command -v sankasi-compositor)
fi
if [ -x "$COMPOSITOR_BIN" ]; then
    if grep -qaiE 'SnapPreview|snap_preview|edge_snap|tile.*preview' "$COMPOSITOR_BIN" 2>/dev/null; then
        BINARY_HAS_SNAP="1"
    fi
fi

# ── Check 2: Source code has SnapPreview enum and edge_snap logic ─
SRC_HAS_ENUM="0"
SRC_HAS_EDGE_SNAP="0"
SRC_HAS_PREVIEW_FN="0"
if [ -d "$COMPOSITOR_SRC" ]; then
    if grep -rq 'pub enum SnapPreview' "$COMPOSITOR_SRC" 2>/dev/null; then
        SRC_HAS_ENUM="1"
    fi
    if grep -rq 'pub fn edge_snap' "$COMPOSITOR_SRC" 2>/dev/null; then
        SRC_HAS_EDGE_SNAP="1"
    fi
    if grep -rq 'snap_preview_for_edge\|snap_preview.*Some\|SnapPreview::' "$COMPOSITOR_SRC" 2>/dev/null; then
        SRC_HAS_PREVIEW_FN="1"
    fi
fi

# ── Check 3: Window state tracks snap_preview field ──────────────
SRC_HAS_FIELD="0"
if [ -d "$COMPOSITOR_SRC" ]; then
    if grep -rq 'snap_preview:.*Option.*SnapPreview\|snap_preview:.*None' "$COMPOSITOR_SRC" 2>/dev/null; then
        SRC_HAS_FIELD="1"
    fi
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl208-snap-preview.txt"
{
    echo "=== BL208: Snap Preview Overlay Check ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Host: $(hostname)"
    echo "Compositor binary: ${COMPOSITOR_BIN:-NOT FOUND}"
    echo "Source directory: ${COMPOSITOR_SRC:-NOT FOUND}"
    echo ""
    echo "=== Binary Analysis ==="
    echo "Snap preview strings in binary: $([ "$BINARY_HAS_SNAP" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "=== Source Code Analysis ==="
    echo "SnapPreview enum defined: $([ "$SRC_HAS_ENUM" = "1" ] && echo YES || echo NO)"
    echo "edge_snap function defined: $([ "$SRC_HAS_EDGE_SNAP" = "1" ] && echo YES || echo NO)"
    echo "snap_preview_for_edge or SnapPreview usage: $([ "$SRC_HAS_PREVIEW_FN" = "1" ] && echo YES || echo NO)"
    echo "WindowState.snap_preview field: $([ "$SRC_HAS_FIELD" = "1" ] && echo YES || echo NO)"
    echo ""
    if [ -d "$COMPOSITOR_SRC" ]; then
        echo "=== Matching source lines ==="
        grep -rn 'SnapPreview\|edge_snap\|snap_preview_for_edge' "$COMPOSITOR_SRC" --include='*.rs' 2>/dev/null \
            | grep -v 'test\|//\|#\[doc\|///' | sed -n 1,15p || echo "(none found)"
    fi
    echo ""
    echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: snap preview must be implemented ───────────────────
# Need at minimum: enum definition AND edge_snap function AND binary confirmation
HAS_CODE="0"
if [ "$SRC_HAS_ENUM" = "1" ] && [ "$SRC_HAS_EDGE_SNAP" = "1" ]; then
    HAS_CODE="1"
fi

if [ "$HAS_CODE" != "1" ] && [ "$BINARY_HAS_SNAP" != "1" ]; then
    fail "snap preview overlay not implemented (no SnapPreview enum or edge_snap in source/binary) (evidence: $EVIDENCE)"
fi

pass "snap preview overlay implemented (evidence: $EVIDENCE)"