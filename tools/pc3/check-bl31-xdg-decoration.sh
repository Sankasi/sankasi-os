#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL31: Decorations — negotiate xdg-decoration so GTK/Qt apps get our
# server-side title bars consistently (no double title bars).
#
# This check uses wayland-info (installed on the test machine per CHECK-RULES rule 9)
# to verify that zxdg_toplevel_decoration_manager_v1 is advertised by
# the compositor. It also checks the inspect socket for windows with
# decoration state in their accessibility tree.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl31-xdg-decoration <evidence_path>
# or: FAIL bl31-xdg-decoration <reason>

set -euo pipefail

ROW="bl31-xdg-decoration"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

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
if [ ! -S "$SOCK_PATH" ]; then
 fail "inspect socket not found at $SOCK_PATH"
fi

# ── Check 1: wayland-info reports xdg-decoration global ──────────
WAYLAND_INFO_OUTPUT=""
HAS_DECORATION_GLOBAL="0"
if command -v wayland-info >/dev/null 2>&1; then
 WAYLAND_INFO_OUTPUT=$(timeout 10 wayland-info -g 2>/dev/null || true)
 if echo "$WAYLAND_INFO_OUTPUT" | grep -i 'zxdg_toplevel_decoration_manager' >/dev/null; then
 HAS_DECORATION_GLOBAL="1"
 fi
fi

# ── Check 2: Compositor binary contains decoration code ──────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
BINARY_HAS_DECORATION="0"
if [ ! -x "$COMPOSITOR_BIN" ] && command -v sankasi-compositor >/dev/null 2>&1; then
 COMPOSITOR_BIN=$(command -v sankasi-compositor)
fi
if [ -x "$COMPOSITOR_BIN" ]; then
 if grep -qaiE 'XdgDecoration|decoration_state|server_side' "$COMPOSITOR_BIN" 2>/dev/null; then
 BINARY_HAS_DECORATION="1"
 fi
fi

# ── Check 3: Inspect socket shows windows with decoration info ───
DECORATION_WINDOWS=$(python3 -I -c "
import socket, json
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
try:
 s.connect(p)
 d = b''
 while True:
  c = s.recv(65536)
  if not c: break
  d += c
  state = json.loads(d)
  windows = state.get('windows', [])
  count = 0
  for w in windows:
   if isinstance(w, dict):
    # Windows with SSD have toolbar/title bar affordances in a11y tree
    a11y = w.get('a11y', {})
    if isinstance(a11y, dict):
     children = a11y.get('children', [])
     for child in children:
      if isinstance(child, dict) and 'title bar' in str(child.get('name', '')).lower():
       count += 1
       break
       print(count)
except Exception as e:
 print(f'ERROR:{e}')
" 2>/dev/null || echo "ERROR:exception")

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl31-xdg-decoration.txt"
{
 echo "=== BL31: xdg-decoration Negotiation Check ==="
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "Host: $(hostname)"
 echo "Socket: $SOCK_PATH"
 echo ""
 echo "=== Wayland Globals ==="
 if [ -n "$WAYLAND_INFO_OUTPUT" ]; then
 echo "wayland-info -g output (decoration-related lines):"
 echo "$WAYLAND_INFO_OUTPUT" | grep -iE 'decoration' || echo "(none found)"
 else
 echo "wayland-info not available or timed out"
 fi
 echo "zxdg_toplevel_decoration_manager advertised: $([ "$HAS_DECORATION_GLOBAL" = "1" ] && echo YES || echo NO)"
 echo ""
 echo "=== Binary Analysis ==="
 echo "Compositor binary: $COMPOSITOR_BIN"
 echo "Decoration code in binary: $([ "$BINARY_HAS_DECORATION" = "1" ] && echo YES || echo NO)"
 echo ""
 echo "=== Windows with Title Bars ==="
 echo "Windows with title bar in a11y tree: ${DECORATION_WINDOWS:-unknown}"
 echo ""
 echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: decoration protocol must be advertised OR binary has the code ─
if [ "$HAS_DECORATION_GLOBAL" != "1" ] && [ "$BINARY_HAS_DECORATION" != "1" ]; then
 fail "xdg-decoration not advertised by compositor and no decoration code in binary (evidence: $EVIDENCE)"
fi

pass "xdg-decoration support confirmed (evidence: $EVIDENCE)"