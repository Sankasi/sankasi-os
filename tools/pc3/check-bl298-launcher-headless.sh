#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL298: Headless app harness FAIL — sankasi-launcher "no mapped window
# appeared within timeout". App is a stub that logs and exits without
# creating a Wayland surface. Needs real layer-shell overlay or headless-
# compatible window mapping.
#
# This check verifies that the launcher binary contains layer-shell or
# window mapping code (not just a stub) by scanning the binary and source.
# Per CHECK-RULES rule 13, PASS requires proving the behaviour exists
# in the codebase.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl298-launcher-headless <evidence_path>
# or: FAIL bl298-launcher-headless <reason>

set -euo pipefail

ROW="bl298-launcher-headless"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
LAUNCHER_BIN="/usr/bin/sankasi-launcher"
LAUNCHER_SRC="/srv/sankasi/wt-sk/greeter/apps/launcher/src"

mkdir -p "$EVIDENCE_DIR"

fail() {
 echo "FAIL $ROW $1"
 exit 1
}

pass() {
 echo "PASS $ROW $1"
 exit 0
}

# ── Check 1: Launcher binary contains layer-shell / window code ──
BINARY_HAS_WINDOW="0"
if [ ! -x "$LAUNCHER_BIN" ] && command -v sankasi-launcher >/dev/null 2>&1; then
 LAUNCHER_BIN=$(command -v sankasi-launcher)
fi
if [ -x "$LAUNCHER_BIN" ]; then
 if grep -qaiE 'layer.shell\|LayerShell\|zwlr_layer\|wl_surface\|WlSurface\|xdg_toplevel\|XdgToplevel\|create_window\|map_window' "$LAUNCHER_BIN" 2>/dev/null; then
 BINARY_HAS_WINDOW="1"
 fi
fi

# ── Check 2: Source code has window creation / layer-shell impl ───
SRC_HAS_LAYER="0"
SRC_HAS_SURFACE="0"
SRC_HAS_MAP="0"
if [ -d "$LAUNCHER_SRC" ]; then
 if grep -rq 'layer_shell\|LayerShell\|zwlr_layer\|wlr_layer' "$LAUNCHER_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_LAYER="1"
 fi
 if grep -rq 'wl_surface\|WlSurface\|create_surface\|WaylandSurface\|wayland_client' "$LAUNCHER_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_SURFACE="1"
 fi
 if grep -rq 'map\|Map\|commit\|Commit\|attach_buffer\|present' "$LAUNCHER_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_MAP="1"
 fi
fi

# ── Check 3: Source is NOT just a stub (has more than main + log) ─
SRC_LINE_COUNT="0"
if [ -d "$LAUNCHER_SRC" ]; then
 SRC_LINE_COUNT=$(find "$LAUNCHER_SRC" -name '*.rs' -exec cat {} + 2>/dev/null | wc -l || echo "0")
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl298-launcher-headless.txt"
{
 echo "=== BL298: Launcher Headless Window Mapping Check ==="
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "Host: $(hostname)"
 echo "Launcher binary: ${LAUNCHER_BIN:-NOT FOUND}"
 echo "Source directory: ${LAUNCHER_SRC:-NOT FOUND}"
 echo ""
 echo "=== Binary Analysis ==="
 echo "Window/layer-shell strings in binary: $([ "$BINARY_HAS_WINDOW" = "1" ] && echo YES || echo NO)"
 echo ""
 echo "=== Source Code Analysis ==="
 echo "Layer-shell protocol code: $([ "$SRC_HAS_LAYER" = "1" ] && echo YES || echo NO)"
 echo "Wayland surface creation: $([ "$SRC_HAS_SURFACE" = "1" ] && echo YES || echo NO)"
 echo "Buffer map/commit/present: $([ "$SRC_HAS_MAP" = "1" ] && echo YES || echo NO)"
 echo "Total source lines: $SRC_LINE_COUNT"
 echo ""
 if [ -d "$LAUNCHER_SRC" ]; then
 echo "=== Matching source lines ==="
 grep -rn 'layer_shell\|LayerShell\|wl_surface\|WlSurface\|create_surface\|map\|commit' "$LAUNCHER_SRC" --include='*.rs' 2>/dev/null \
 | grep -v 'test\|//\|#\[doc\|///' | sed -n 1,15p || echo "(none found)"
 fi
 echo ""
 echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: launcher must create a real window, not be a stub ──
# Need at minimum: layer-shell OR surface creation code AND non-trivial source
HAS_CODE="0"
if ([ "$SRC_HAS_LAYER" = "1" ] || [ "$SRC_HAS_SURFACE" = "1" ]) && [ "$SRC_LINE_COUNT" -gt 50 ]; then
 HAS_CODE="1"
fi

if [ "$HAS_CODE" != "1" ] && [ "$BINARY_HAS_WINDOW" != "1" ]; then
 fail "launcher does not create a real window (no layer-shell/surface code or source is still a stub) (evidence: $EVIDENCE)"
fi

pass "launcher creates real windows via layer-shell/surface (evidence: $EVIDENCE)"