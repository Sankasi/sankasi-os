#!/usr/bin/env bash
# BL526: exactly one TopBar layer surface per connected output.
#
# Reads the compositor inspect socket once (it sends one JSON report and
# closes; sending a request makes it reset). Counts bands[] with kind=TopBar
# and outputs[]. Asserts len(top_bars) == len(outputs).
#
# Standalone: uses only bash + python3 installed on a Sankasi PC.
# Outputs exactly: PASS bl526-bar-layer-count <evidence_path>
# or:              FAIL bl526-bar-layer-count <reason>

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="bl526-bar-layer-count"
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
import socket, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect('$SOCK_PATH')
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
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

# ── Count outputs and TopBar bands ───────────────────────────────
RESULT=$(python3 -I -c "
import json, sys
try:
    r = json.loads('''$INSPECT_JSON''')
except Exception as e:
    print(f'ERROR: invalid JSON: {e}')
    sys.exit(1)

outputs = r.get('outputs', [])
bands = r.get('bands', [])
top_bars = [b for b in bands if b.get('kind') == 'TopBar']

n_out = len(outputs)
n_bar = len(top_bars)

if n_out == 0:
    print('ERROR: no outputs in inspect report')
    sys.exit(1)

if n_bar != n_out:
    bar_details = '; '.join(
        f'output={b.get(\"output\",\"?\")} y={b.get(\"bounds\",{}).get(\"y\",\"?\")}'
        for b in top_bars
    )
    print(f'FAIL: {n_bar} TopBar band(s) for {n_out} output(s) [{bar_details}]')
    sys.exit(1)

print(f'PASS: {n_bar} TopBar band(s) for {n_out} output(s)')
" 2>/dev/null || echo "ERROR: python3 check failed")

if echo "$RESULT" | grep '^FAIL:' >/dev/null; then
    EVIDENCE="$EVIDENCE_DIR/bl526-bar-layer-count-fail.txt"
    {
        echo "$RESULT"
        echo ""
        echo "Full inspect report:"
        echo "$INSPECT_JSON"
    } > "$EVIDENCE"
    echo "FAIL $ROW $(echo "$RESULT" | sed 's/^FAIL: //')"
    exit 1
fi

if echo "$RESULT" | grep '^ERROR:' >/dev/null; then
    EVIDENCE="$EVIDENCE_DIR/bl526-bar-layer-count-error.txt"
    echo "$RESULT" > "$EVIDENCE"
    echo "FAIL $ROW $(echo "$RESULT" | sed 's/^ERROR: //')"
    exit 1
fi

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl526-bar-layer-count-ok.txt"
{
    echo "$RESULT"
    echo ""
    echo "Inspect socket: $SOCK_PATH"
    echo "Outputs and TopBar bands matched 1:1."
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0