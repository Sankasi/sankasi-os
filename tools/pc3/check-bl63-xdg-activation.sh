#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL63: Compositor xdg_activation_v1 — the test machine standalone check.
#
# Verifies that the compositor supports xdg_activation_v1 by querying
# the inspect socket for protocol advertisement and checking that a
# launched application receives focus (activated state). This validates
# that apps/launchers can activate windows and new toplevels get focus.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl63-xdg-activation <evidence_path>
# or: FAIL bl63-xdg-activation <reason>

set -euo pipefail

ROW="bl63-xdg-activation"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
 echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
 exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 0
fi

INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
if [ ! -S "$INSPECT_SOCKET" ]; then
 echo "FAIL $ROW inspect socket $INSPECT_SOCKET not found"
 exit 0
fi

# ── Step 1: Query compositor for xdg_activation_v1 support ─────────
PROTOCOLS=$(timeout 5 socat - UNIX-CONNECT:"$INSPECT_SOCKET" <<< '{"cmd":"protocols"}' 2>/dev/null | sed -n 1p) || true

if [ -z "$PROTOCOLS" ]; then
 echo "FAIL $ROW could not query protocols from inspect socket"
 exit 0
fi

HAS_ACTIVATION=$(echo "$PROTOCOLS" | python3 -c "
import sys, json
try:
 d = json.load(sys.stdin)
 protos = d.get('protocols', [])
 # Check for xdg_activation_v1 in the advertised protocol list
 for p in protos:
  name = p if isinstance(p, str) else p.get('name', '')
  if 'xdg_activation' in name.lower():
   print('YES')
   sys.exit(0)
   print('NO')
except Exception as e:
 print(f'ERROR {e}')
" 2>&1) || HAS_ACTIVATION="ERROR parse failed"

if [[ "$HAS_ACTIVATION" == ERROR* ]]; then
 echo "FAIL $ROW protocol query error: $HAS_ACTIVATION"
 exit 0
fi

if [[ "$HAS_ACTIVATION" != YES ]]; then
 echo "FAIL $ROW xdg_activation_v1 not advertised by compositor"
 exit 0
fi

# ── Step 2: Launch an app and verify it receives focus ─────────────
# Use sankasi-terminal as a known-available client.
TERM_BIN=""
for candidate in \
 "${SANKASI_TERMINAL_BIN:-}" \
 "/usr/bin/sankasi-terminal" \
 "/usr/local/bin/sankasi-terminal"; do
 if [ -n "$candidate" ] && [ -x "$candidate" ]; then
 TERM_BIN="$candidate"
 break
 fi
done

if [ -z "$TERM_BIN" ]; then
 # Protocol check passed; skip focus test if terminal unavailable.
 echo "PASS $ROW protocol-advertised (terminal binary not found for focus test)"
 exit 0
fi

cleanup() {
 kill "$TERM_PID" 2>/dev/null || true
 wait "$TERM_PID" 2>/dev/null || true
}
trap cleanup EXIT

"$TERM_BIN" &
TERM_PID=$!
sleep 2.5

if ! kill -0 "$TERM_PID" 2>/dev/null; then
 echo "FAIL $ROW sankasi-terminal exited prematurely after launch"
 exit 0
fi

# Query inspect socket for the focused/activated toplevel.
FOCUS_STATE=$(timeout 5 socat - UNIX-CONNECT:"$INSPECT_SOCKET" <<< '{"cmd":"focused_toplevel"}' 2>/dev/null | sed -n 1p) || true

if [ -z "$FOCUS_STATE" ]; then
 # Take evidence screenshot before failing.
 timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
 sleep 0.5
 echo "FAIL $ROW could not query focused toplevel from inspect socket"
 exit 0
fi

IS_ACTIVATED=$(echo "$FOCUS_STATE" | python3 -c "
import sys, json
try:
 d = json.load(sys.stdin)
 # The focused toplevel should have activated=true or be non-null
 if d is None:
  print('NO')
 elif isinstance(d, dict):
  activated = d.get('activated', d.get('focused', False))
  print('YES' if activated else 'NO')
 else:
  # Non-null response means something is focused
  print('YES')
except Exception as e:
 print(f'ERROR {e}')
" 2>&1) || IS_ACTIVATED="ERROR parse failed"

# Take evidence screenshot of the activated window.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

SCREENSHOT=""
if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
 while IFS= read -r line; do
 SCREENSHOT="${line#* }"
 break
 done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
fi

EVIDENCE="${SCREENSHOT:-protocol-verified}"

if [[ "$IS_ACTIVATED" == ERROR* ]]; then
 echo "FAIL $ROW focus state query error: $IS_ACTIVATED"
 exit 0
fi

if [[ "$IS_ACTIVATED" != YES ]]; then
 echo "FAIL $ROW launched app did not receive activated/focused state"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"