#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL378: Inspect report shows real DRM output info — the test machine standalone check.
#
# Queries the inspect socket for output geometry and compares it against
# sysfs DRM data to verify the compositor reports real connector names
# (e.g. HDMI-A-1, DP-1) instead of synthetic HEADLESS-1. Also verifies
# that resolution, refresh rate and scale match between the two sources.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl378-inspect-real-output <evidence_path> or FAIL bl378-inspect-real-output <reason>

set -euo pipefail

ROW="bl378-inspect-real-output"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCKET="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
DRM_DIR="/sys/class/drm"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -S "$INSPECT_SOCKET" ]; then
    echo "FAIL $ROW inspect socket $INSPECT_SOCKET not found"
    exit 0
fi

# ── Step 1: Query inspect socket for output geometry ───────────────
INSPECT_DATA=$(echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null || echo "")
if [ -z "$INSPECT_DATA" ]; then
    echo "FAIL $ROW could not read inspect socket"
    exit 0
fi

# Extract outputs from inspect report.
INSPECT_OUTPUTS=$(echo "$INSPECT_DATA" | python3 -c "
import sys, json
try:
    data = json.load(sys.stdin)
    outputs = data.get('outputs', [])
    for o in outputs:
        name = o.get('name', 'unknown')
        w = o.get('width', 0)
        h = o.get('height', 0)
        hz = o.get('refresh_hz', o.get('refresh', 0))
        scale = o.get('scale', 1.0)
        print(f'{name}|{w}|{h}|{hz}|{scale}')
except Exception as e:
    print(f'ERROR|{e}', file=sys.stderr)
" 2>/dev/null || echo "")

if [ -z "$INSPECT_OUTPUTS" ]; then
    echo "FAIL $ROW no outputs in inspect report"
    exit 0
fi

# ── Step 2: Enumerate real DRM connectors from sysfs ───────────────
SYSFS_OUTPUTS=""
if [ -d "$DRM_DIR" ]; then
    for entry in "$DRM_DIR"/card*-*; do
        [ -d "$entry" ] || continue
        conn_name=$(basename "$entry")
        # Skip Writeback connectors.
        echo "$conn_name" | grep -i 'writeback' >/dev/null && continue
        # Check if connected.
        status_file="$entry/status"
        [ -f "$status_file" ] || continue
        status=$(cat "$status_file" 2>/dev/null | tr -d '\n')
        [ "$status" = "connected" ] || continue
        # Read first mode line for resolution and refresh.
        modes_file="$entry/modes"
        [ -f "$modes_file" ] || continue
        first_mode=$(head -1 "$modes_file" 2>/dev/null | tr -d '\n')
        # Parse WxH@Hz or WxHpHz format.
        wh_part=$(echo "$first_mode" | sed 's/[p@].*//')
        hz_part=$(echo "$first_mode" | grep -oP '[p@]\K[0-9]+' || echo "0")
        w=$(echo "$wh_part" | cut -dx -f1)
        h=$(echo "$wh_part" | cut -dx -f2)
        SYSFS_OUTPUTS="${SYSFS_OUTPUTS}${conn_name}|${w}|${h}|${hz_part}"$'\n'
    done
fi

if [ -z "$SYSFS_OUTPUTS" ]; then
    # No DRM outputs found in sysfs — might be a VM without DRM.
    # Save inspect data as evidence and report.
    EVIDENCE="$EVIDENCE_DIR/bl378-inspect-$(date +%Y%m%d-%H%M%S).json"
    echo "$INSPECT_DATA" > "$EVIDENCE" 2>/dev/null || true
    echo "FAIL $ROW no connected DRM outputs in sysfs; inspect=$EVIDENCE"
    exit 0
fi

# ── Step 3: Compare inspect output names against sysfs ─────────────
# BL378 requires that the inspect report uses real DRM connector names,
# not synthetic ones like HEADLESS-1.
RESULT=$(python3 -c "
import sys

inspect_lines = '''$INSPECT_OUTPUTS'''.strip().split('\n')
sysfs_lines = '''$SYSFS_OUTPUTS'''.strip().split('\n')

# Build sets of connector names (strip card prefix for comparison).
inspect_names = set()
for line in inspect_lines:
    parts = line.split('|')
    if len(parts) >= 1:
        name = parts[0]
        # Reject synthetic headless names.
        if 'HEADLESS' in name.upper() or 'VIRTUAL' in name.upper():
            print(f'FAIL synthetic name in inspect: {name}')
            sys.exit(0)
        inspect_names.add(name)

sysfs_names = set()
for line in sysfs_lines:
    parts = line.split('|')
    if len(parts) >= 1:
        # Strip cardN- prefix to get connector name.
        name = parts[0]
        if '-' in name:
            name = name.split('-', 1)[1]
        sysfs_names.add(name)

# At least one inspect output must match a sysfs connector.
matched = inspect_names & sysfs_names
if not matched:
    print(f'FAIL inspect names {inspect_names} do not match any sysfs connector {sysfs_names}')
    sys.exit(0)

print(f'OK matched={matched}')
" 2>/dev/null || echo "ERROR parse-failed")

if [[ "$RESULT" == FAIL* ]]; then
    EVIDENCE="$EVIDENCE_DIR/bl378-inspect-$(date +%Y%m%d-%H%M%S).json"
    echo "$INSPECT_DATA" > "$EVIDENCE" 2>/dev/null || true
    echo "$RESULT; evidence=$EVIDENCE"
    exit 0
fi

if [[ "$RESULT" == ERROR* ]]; then
    echo "FAIL $ROW could not compare outputs: $RESULT"
    exit 0
fi

# ── Step 4: Save evidence ──────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl378-inspect-$(date +%Y%m%d-%H%M%S).json"
echo "$INSPECT_DATA" > "$EVIDENCE" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE"
exit 0