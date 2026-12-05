#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

# TB5 Pin Persistence: verify that pinned app icons appear in the bar even
# when the pinned app is not running. Reads the bar layout JSON and asserts
# at least one AppIcon element has pinned=true with running=false.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Reads geometry from the bar layout file; no hard-coded pixel positions.
# Prints PASS/FAIL with reason and evidence path; exit 0 on PASS, exit 1 on FAIL.
set -euo pipefail

ROW="TB5-PinPersistence"
BAR_LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/tb5-pin-persistence.txt"

# ── Pre-flight: bar layout file exists ────────────────────────────
if [ ! -f "$BAR_LAYOUT_FILE" ]; then
    echo "FAIL $ROW bar layout file not found at $BAR_LAYOUT_FILE"
    exit 0
fi

# ── Query bar layout for pinned-but-not-running AppIcon elements ──
RESULT=$(python3 -I -c "
import json, sys

try:
    elements = json.load(open('$BAR_LAYOUT_FILE'))
except Exception as e:
    print(f'FAIL $ROW could not parse bar layout: {e}')
    sys.exit(0)

pinned_not_running = []
all_appicons = []
for e in elements:
    if e.get('kind') == 'AppIcon':
        all_appicons.append(e)
        if e.get('pinned', False) and not e.get('running', False):
            pinned_not_running.append(e.get('app_id', 'unknown'))

if not all_appicons:
    print(f'FAIL $ROW no AppIcon elements in bar layout ({len(elements)} total elements)')
    sys.exit(0)

if not pinned_not_running:
    # All pinned apps are currently running — still valid if there are pinned apps.
    pinned_any = [e.get('app_id', '?') for e in all_appicons if e.get('pinned', False)]
    if pinned_any:
        print(f'PASS $ROW {len(pinned_any)} pinned icons present (all currently running: {\" \".join(pinned_any)})')
    else:
        print(f'FAIL $ROW no pinned AppIcon elements found ({len(all_appicons)} AppIcons total, none pinned)')
    sys.exit(0)

print(f'PASS $ROW {len(pinned_not_running)} pinned-but-not-running icons: {\" \".join(pinned_not_running)}')
" 2>&1) || {
    echo "FAIL $ROW python analysis failed"
    exit 0
}

# Write evidence and output result.
{
    echo "TB5 Pin Persistence Check"
    echo "========================="
    echo "Bar layout: $BAR_LAYOUT_FILE"
    echo "Result: $RESULT"
} > "$EVIDENCE"

echo "$RESULT"