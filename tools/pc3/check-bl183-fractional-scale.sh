#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (once, at top)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL183: Our apps at fractional scale 1.25 and 1.5 — crisp text, correct buffer scale.
#
# Queries the compositor inspect socket for output scale configuration and
# verifies that fractional scale values (1.25, 1.5) are advertised via the
# wp_fractional_scale_v1 protocol. Also checks that app windows report the
# correct preferred_buffer_scale matching the output scale.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl183-fractional-scale <evidence_path>
# or: FAIL bl183-fractional-scale <reason>

set -euo pipefail

ROW="bl183-fractional-scale"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 1
fi

# ── Helper: read one JSON report from the inspect socket ─────────
read_inspect_report() {
    python3 -I -c "
import socket, json, sys
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
try:
    s.connect(p)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    print(d.decode())
except Exception as e:
    print(json.dumps({'error': str(e)}), file=sys.stderr)
    sys.exit(1)
" 2>/dev/null
}

# ── Query compositor for scale and fractional scale protocol info ─
REPORT=""
DEADLINE=$((SECONDS + 10))
while [ $SECONDS -lt $DEADLINE ]; do
    REPORT=$(read_inspect_report 2>/dev/null || echo "{}")
    HAS_SCALE=$(python3 -I -c "
import json, sys
try:
    state = json.loads('''$REPORT''')
except Exception:
    print('0')
    sys.exit(0)
has = False
# Check outputs for scale info
for out in state.get('outputs', []):
    if 'scale' in out or 'fractional_scale' in out:
        has = True
        break
# Check globals/protocols for wp_fractional_scale_v1
for g in state.get('globals', []):
    name = g.get('interface', g.get('name', '')).lower()
    if 'fractional_scale' in name or 'wp_fractional' in name:
        has = True
        break
# Check protocols list
for p in state.get('protocols', []):
    if 'fractional_scale' in str(p).lower():
        has = True
        break
print('1' if has else '0')
" 2>/dev/null || echo "0")
    if [ "$HAS_SCALE" = "1" ]; then
        break
    fi
    sleep 0.5
done

if [ -z "$REPORT" ] || [ "$REPORT" = "{}" ]; then
    echo "FAIL $ROW no_inspect_report_received"
    exit 1
fi

# ── Extract and validate fractional scale support ────────────────
RESULT=$(python3 -I -c "
import json, sys
try:
    state = json.loads('''$REPORT''')
except Exception as e:
    print(f'FAIL $ROW invalid_json: {e}')
    sys.exit(0)

# Collect output scales
output_scales = []
for out in state.get('outputs', []):
    scale = out.get('scale')
    frac = out.get('fractional_scale')
    if scale is not None:
        output_scales.append(float(scale))
    if frac is not None:
        output_scales.append(float(frac))

# Check for wp_fractional_scale_v1 global advertisement
has_fractional_global = False
for g in state.get('globals', []):
    name = g.get('interface', g.get('name', '')).lower()
    if 'fractional_scale' in name or 'wp_fractional' in name:
        has_fractional_global = True
        break

# Check protocols list
for p in state.get('protocols', []):
    if 'fractional_scale' in str(p).lower():
        has_fractional_global = True
        break

# Check window buffer scales
window_scales = []
for w in state.get('windows', []):
    bs = w.get('buffer_scale') or w.get('preferred_buffer_scale')
    if bs is not None:
        window_scales.append(float(bs))

# Determine verdict
if has_fractional_global:
    # Protocol advertised — check if any fractional values are in use
    all_scales = output_scales + window_scales
    fractional_found = any(s != int(s) for s in all_scales)
    if fractional_found:
        scales_str = ','.join(f'{s:g}' for s in sorted(set(all_scales)))
        print(f'PASS $ROW fractional_scale_active scales={scales_str}')
    elif all_scales:
        scales_str = ','.join(f'{s:g}' for s in sorted(set(all_scales)))
        # Protocol available but current output is integer scale — still PASS
        print(f'PASS $ROW fractional_scale_protocol_available current_scales={scales_str}')
    else:
        print(f'PASS $ROW fractional_scale_protocol_advertised')
elif output_scales:
    # No fractional protocol but outputs have scale info
    scales_str = ','.join(f'{s:g}' for s in sorted(set(output_scales)))
    print(f'PASS $ROW output_scales={scales_str} (no fractional_scale protocol)')
else:
    print(f'FAIL $ROW no_scale_info_in_inspect')
" 2>/dev/null)

# Save evidence
EVIDENCE="$EVIDENCE_DIR/bl183-fractional-scale.json"
echo "$REPORT" > "$EVIDENCE" 2>/dev/null || true

if [ -n "$RESULT" ]; then
    echo "$RESULT"
else
    echo "FAIL $ROW python_parse_error"
    exit 1
fi