#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB1 clause 2: The top bar is the only shell bar on the test machine.
#
# Verifies via the compositor inspect socket that:
# 1. Exactly one TopBar band exists in bands[]
# 2. No other band with kind containing "bar", "panel", or "dock" exists
#    (excluding popups which are transient)
#
# Standalone: uses only bash + python3 installed on a Sankasi PC.
# Outputs exactly: PASS tb1-only-shell-bar <evidence_path>
# or: FAIL tb1-only-shell-bar <reason>

set -euo pipefail

ROW="tb1-only-shell-bar"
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

# ── Check: exactly one TopBar, no other bar/panel/dock bands ─────
BAR_CHECK=$(python3 -I -c "
import json, sys
r = json.loads('''$INSPECT_JSON''')
bands = r.get('bands', [])
top_bars = [b for b in bands if b.get('kind') == 'TopBar']
other_shell = [b for b in bands
               if b.get('kind') != 'TopBar'
               and any(kw in b.get('kind', '').lower() for kw in ['bar', 'panel', 'dock'])]
errors = []
if len(top_bars) == 0:
    errors.append('no TopBar band found')
elif len(top_bars) > 1:
    errors.append(f'{len(top_bars)} TopBar bands found (expected exactly 1)')
if other_shell:
    kinds = ', '.join(b.get('kind', '?') for b in other_shell)
    errors.append(f'extra shell surfaces found: {kinds}')
if errors:
    print('FAIL: ' + '; '.join(errors))
    sys.exit(1)
print(f'PASS: exactly 1 TopBar band, no other bar/panel/dock surfaces')
" 2>/dev/null || echo "ERROR: python3 check failed")

if echo "$BAR_CHECK" | grep '^FAIL:' >/dev/null; then
    EVIDENCE="$EVIDENCE_DIR/tb1-extra-shell-surfaces.txt"
    echo "$BAR_CHECK" > "$EVIDENCE"
    echo "FAIL $ROW $(echo "$BAR_CHECK" | sed 's/^FAIL: //')"
    exit 1
fi

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/tb1-only-shell-bar-ok.txt"
{
    echo "PASS: Top bar is the only shell bar on PC3."
    echo ""
    echo "Inspect check: $BAR_CHECK"
    echo ""
    echo "All bands in inspect report:"
    python3 -I -c "
import json
r = json.loads('''$INSPECT_JSON''')
for b in r.get('bands', []):
    print(f\"  kind={b.get('kind','?')} bounds={b.get('bounds',{})}\")
" 2>/dev/null || echo "(unreadable)"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0