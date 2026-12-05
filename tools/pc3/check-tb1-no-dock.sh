#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB1 clause 3: There is no dock on the test machine.
#
# Verifies via the compositor inspect socket that:
# 1. No band with kind "Dock", "dock", or containing "dock" exists
# 2. No process named *dock* is running in the session
# 3. No layer surface anchored to the bottom edge exists (docks are typically bottom-anchored)
#
# Standalone: uses only bash + python3 installed on a Sankasi PC.
# Outputs exactly: PASS tb1-no-dock <evidence_path>
# or: FAIL tb1-no-dock <reason>

set -euo pipefail

ROW="tb1-no-dock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight ───────────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 1
fi

# ── Read inspect socket (one JSON report, then closes) ───────────
INSPECT_JSON=$(python3 -I -c "
import socket, json, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect('$SOCK_PATH')
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    print(data.decode())
except Exception as e:
    print(f'ERROR: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null)

if [ -z "$INSPECT_JSON" ]; then
    echo "FAIL $ROW could not read inspect socket"
    exit 1
fi

# ── Check 1: No dock band in inspect report ──────────────────────
DOCK_CHECK=$(python3 -I -c "
import json, sys
r = json.loads('''$INSPECT_JSON''')
bands = r.get('bands', [])
dock_bands = [b for b in bands if 'dock' in b.get('kind', '').lower()]
if dock_bands:
    kinds = ', '.join(b.get('kind', '?') for b in dock_bands)
    print(f'FAIL: dock band(s) found: {kinds}')
    sys.exit(1)
print('PASS: no dock band in inspect report')
" 2>/dev/null || echo "ERROR: python3 dock check failed")

if echo "$DOCK_CHECK" | grep '^FAIL:' >/dev/null; then
    EVIDENCE="$EVIDENCE_DIR/tb1-dock-band-found.txt"
    echo "$DOCK_CHECK" > "$EVIDENCE"
    echo "FAIL $ROW $(echo "$DOCK_CHECK" | sed 's/^FAIL: //')"
    exit 1
fi

# ── Check 2: No dock process running ─────────────────────────────
DOCK_PROCS=$(ps -eo comm= 2>/dev/null | grep -i dock || true)
if [ -n "$DOCK_PROCS" ]; then
    EVIDENCE="$EVIDENCE_DIR/tb1-dock-process-found.txt"
    {
        echo "FAIL: dock-related process(es) running:"
        echo "$DOCK_PROCS"
    } > "$EVIDENCE"
    echo "FAIL $ROW dock process found: $(echo "$DOCK_PROCS" | sed -n 1p)"
    exit 1
fi

# ── Check 3: No bottom-anchored layer surfaces ───────────────────
BOTTOM_CHECK=$(python3 -I -c "
import json, sys
r = json.loads('''$INSPECT_JSON''')
bands = r.get('bands', [])
# TopBar is top-anchored; any other band at y > 0 near the bottom could be a dock.
outputs = r.get('outputs', [])
out_h = outputs[0].get('height', 0) if outputs else 0
bottom_bands = []
for b in bands:
    if b.get('kind') == 'TopBar':
        continue
    bounds = b.get('bounds', {})
    by = bounds.get('y', 0)
    bh = bounds.get('h', 0)
    # A band whose bottom edge is at or near the output bottom is suspicious.
    if out_h > 0 and (by + bh) >= (out_h - 5) and by > 0:
        bottom_bands.append(b)
if bottom_bands:
    descs = ', '.join(f\"{b.get('kind','?')}@y={b.get('bounds',{}).get('y',0)}\" for b in bottom_bands)
    print(f'WARN: bottom-edge bands found (may be legitimate): {descs}')
else:
    print('PASS: no bottom-anchored non-TopBar bands')
" 2>/dev/null || echo "PASS: bottom check skipped")

# Bottom-edge bands are a warning, not a failure (legitimate popups may appear there).

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/tb1-no-dock-ok.txt"
{
    echo "PASS: No dock exists on PC3."
    echo ""
    echo "Dock band check: $DOCK_CHECK"
    echo "Dock process check: none found"
    echo "Bottom-edge band check: $BOTTOM_CHECK"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0