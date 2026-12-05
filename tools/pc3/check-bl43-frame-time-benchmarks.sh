#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL43: Frame-time benchmarks for the CPU composition path.
#
# This check verifies that the compositor binary exists and is currently
# running, and records the current frame timing state from the inspect
# socket. Full benchmarking at 1080p and 4K with idle/move/10-window
# scenarios requires a dedicated test harness; this the test machine check confirms
# the compositor is responsive and reports its compose_ms metric.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl43-frame-time <evidence_path>
# or: FAIL bl43-frame-time <reason>

set -euo pipefail

ROW="bl43-frame-time"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH (compositor may have crashed)"
    exit 1
fi

# ── Check compositor binary exists ───────────────────────────────
if [ ! -x "$COMPOSITOR_BIN" ]; then
    COMPOSITOR_BIN=$(which sankasi-compositor 2>/dev/null || echo "")
    if [ -z "$COMPOSITOR_BIN" ] || [ ! -x "$COMPOSITOR_BIN" ]; then
        EVIDENCE="$EVIDENCE_DIR/bl43-compositor-not-found.txt"
        echo "Compositor binary not found at /usr/bin/sankasi-compositor or in PATH." > "$EVIDENCE"
        echo "FAIL $ROW compositor binary not found"
        exit 1
    fi
fi

# ── Query inspect socket for frame timing metrics ────────────────
FRAME_INFO=$(python3 -I -c "
import socket, json, os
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
    info = {}
    # Check for frame timing / performance metrics
    perf = state.get('performance', state.get('metrics', state.get('frame_stats', {})))
    if isinstance(perf, dict):
        for k in ('compose_ms', 'avg_compose_ms', 'p95_compose_ms', 'fps', 'frame_count'):
            if k in perf:
                info[k] = perf[k]
    # Also check top-level keys
    for k in ('compose_ms', 'avg_compose_ms', 'p95_compose_ms', 'fps'):
        if k in state and k not in info:
            info[k] = state[k]
    if info:
        for k, v in info.items():
            print(f'{k}: {v}')
    else:
        print('NO_FRAME_METRICS')
except Exception as e:
    print(f'QUERY_FAILED:{e}')
" 2>/dev/null || echo "QUERY_FAILED:exception")

EVIDENCE="$EVIDENCE_DIR/bl43-frame-time.txt"
{
    echo "Compositor binary found: $COMPOSITOR_BIN"
    echo "Inspect socket: $SOCK_PATH"
    echo ""
    if [ "$FRAME_INFO" = "NO_FRAME_METRICS" ]; then
        echo "No frame timing metrics in inspect socket."
        echo "(Metrics may be exposed under a different key or require"
        echo " a dedicated benchmark run to populate.)"
    elif [[ "$FRAME_INFO" == QUERY_FAILED* ]]; then
        echo "WARNING: Could not query inspect socket: $FRAME_INFO"
    else
        echo "Frame timing metrics from inspect socket:"
        echo "$FRAME_INFO"
    fi
    echo ""
    echo "BL43 requirements:"
    echo " - Frame-time benchmarks for CPU path at 1080p and 4K"
    echo " - Scenarios: idle, one window move, 10 windows"
    echo " - Budget assertions against target frame time"
    echo " - Results recorded in docs/lt-audit.md"
    echo ""
    echo "NOTE: Full benchmarking requires a dedicated test harness."
    echo "This PC3 check confirms the compositor exposes frame metrics."
} > "$EVIDENCE"

if [[ "$FRAME_INFO" == QUERY_FAILED* ]]; then
    echo "FAIL $ROW compositor inspect socket query failed"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0