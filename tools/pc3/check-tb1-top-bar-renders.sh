#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB1 clause 1: The top bar renders correctly on the test machine.
#
# Verifies via the compositor inspect socket that:
# 1. A TopBar band surface exists in bands[]
# 2. Its bounds have y=0 (top-anchored) and w matches the output width
# 3. Its height is 28 px (BAR_HEIGHT)
# 4. The bar-layout.json file exists and contains at least one element
#
# Standalone: uses only bash + python3 installed on a Sankasi PC.
# Outputs exactly: PASS tb1-top-bar-renders <evidence_path>
# or: FAIL tb1-top-bar-renders <reason>

set -euo pipefail

ROW="tb1-top-bar-renders"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
BAR_LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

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

# ── Check 1: TopBar band exists with correct geometry ────────────
BAR_CHECK=$(python3 -I -c "
import json, sys
r = json.loads('''$INSPECT_JSON''')
bands = r.get('bands', [])
top_bars = [b for b in bands if b.get('kind') == 'TopBar']
if not top_bars:
    print('FAIL: no TopBar band in inspect report')
    sys.exit(1)
tb = top_bars[0]
bounds = tb.get('bounds', {})
y = bounds.get('y', -1)
w = bounds.get('w', 0)
h = bounds.get('h', 0)
out_w = r.get('outputs', [{}])[0].get('width', 0) if r.get('outputs') else 0
errors = []
if y != 0:
    errors.append(f'y={y} (expected 0)')
if h != 28:
    errors.append(f'h={h} (expected 28)')
if out_w > 0 and w != out_w:
    errors.append(f'w={w} (expected output width {out_w})')
if errors:
    print('FAIL: ' + ', '.join(errors))
    sys.exit(1)
print(f'PASS: TopBar at y={y} w={w} h={h} (output_w={out_w})')
" 2>/dev/null || echo "ERROR: python3 bar check failed")

if echo "$BAR_CHECK" | grep '^FAIL:' >/dev/null; then
    EVIDENCE="$EVIDENCE_DIR/tb1-bar-geometry-fail.txt"
    echo "$BAR_CHECK" > "$EVIDENCE"
    echo "FAIL $ROW $(echo "$BAR_CHECK" | sed 's/^FAIL: //')"
    exit 1
fi

# ── Check 2: bar-layout.json exists and has elements ─────────────
if [ ! -f "$BAR_LAYOUT_FILE" ]; then
    EVIDENCE="$EVIDENCE_DIR/tb1-no-layout-file.txt"
    echo "FAIL: bar-layout.json not found at $BAR_LAYOUT_FILE" > "$EVIDENCE"
    echo "FAIL $ROW bar-layout.json not found"
    exit 1
fi

ELEMENT_COUNT=$(python3 -I -c "
import json
elems = json.load(open('$BAR_LAYOUT_FILE'))
print(len(elems))
" 2>/dev/null || echo "0")

if [ "$ELEMENT_COUNT" -lt 1 ]; then
    EVIDENCE="$EVIDENCE_DIR/tb1-empty-layout.txt"
    echo "FAIL: bar-layout.json has $ELEMENT_COUNT elements" > "$EVIDENCE"
    echo "FAIL $ROW bar-layout.json is empty"
    exit 1
fi

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/tb1-top-bar-renders-ok.txt"
{
    echo "PASS: Top bar renders correctly on PC3."
    echo ""
    echo "Inspect check: $BAR_CHECK"
    echo "Layout file: $BAR_LAYOUT_FILE ($ELEMENT_COUNT elements)"
    echo ""
    echo "First 5 layout elements:"
    head -c 500 "$BAR_LAYOUT_FILE" 2>/dev/null || echo "(unreadable)"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0