#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL352: CA6 on the test machine: check-ca6-desktop-files.sh FAILs 'no Launcher band found
# in inspect socket output' after installing bl195-test-app.desktop. Decide
# whether the inspect report lost the launcher band (product) or the check
# reads a stale key (check); fix the right side; the new .desktop must appear
# in the launcher.
#
# This check validates that:
# 1. The inspect socket contains launcher/band data with correct key names
# 2. A test .desktop file installed under ~/.local/share/applications appears
#    in the launcher band or launcher app list within 10s
# 3. The check-ca6-desktop-files.sh script uses the correct inspect keys
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl352-ca6-launcher-band <evidence_path>
# or: FAIL bl352-ca6-launcher-band <reason>

set -uo pipefail

ROW="bl352-ca6-launcher-band"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
APPS_DIR="$HOME/.local/share/applications"
TEST_DESKTOP_FILE="$APPS_DIR/bl352-ca6-test.desktop"
mkdir -p "$EVIDENCE_DIR" "$APPS_DIR"

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
	exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 0
fi

cleanup() {
	rm -f "$TEST_DESKTOP_FILE" 2>/dev/null || true
}
trap cleanup EXIT

# ── Create test .desktop file ──────────────────────────────────────
cat > "$TEST_DESKTOP_FILE" <<'EOF'
[Desktop Entry]
Type=Application
Name=BL352 CA6 Test App
Exec=/bin/true
Icon=application-x-executable
Categories=Utility;
StartupNotify=false
Terminal=false
EOF

if [ ! -f "$TEST_DESKTOP_FILE" ]; then
	echo "FAIL $ROW could not create test .desktop file at $TEST_DESKTOP_FILE"
	exit 0
fi

# ── Query inspect socket and dump full structure for diagnosis ─────
RAW_INSPECT=$(timeout 10 python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
	c = s.recv(65536)
	if not c: break
	d += c
state = json.loads(d)
print(json.dumps(state, indent=2))
" 2>/dev/null || echo "{}")

# ── Analyse inspect structure for launcher-related keys ────────────
LAUNCHER_KEY_FOUND="no"
BAND_KEY_FOUND="no"
APPS_KEY_FOUND="no"
LAUNCHER_BAND_NS=""
TOP_LEVEL_KEYS=""
BAND_NAMESPACES=""

ANALYSIS=$(echo "$RAW_INSPECT" | python3 -I -c "
import json, sys
try:
	d = json.load(sys.stdin)
except:
	d = {}

top_keys = sorted(d.keys()) if isinstance(d, dict) else []

# Check for launcher-related top-level keys
launcher_key = any(k.lower() in ('launcher', 'apps', 'applications') for k in top_keys)
apps_key = any(k.lower() in ('apps', 'applications') for k in top_keys)

# Check bands for launcher namespace
band_ns = []
launcher_band = False
bands = d.get('bands', [])
for band in bands:
	ns = band.get('namespace', '') if isinstance(band, dict) else ''
	kind = band.get('kind', '') if isinstance(band, dict) else ''
	band_ns.append(ns)
	if 'launcher' in ns.lower() or 'launcher' in kind.lower() or 'applist' in ns.lower():
		launcher_band = True
		launcher_band_ns = ns

band_key = len(bands) > 0

result = {
	'top_keys': top_keys[:20],
	'launcher_key': launcher_key,
	'apps_key': apps_key,
	'band_key': band_key,
	'launcher_band': launcher_band,
	'launcher_band_ns': launcher_band_ns if launcher_band else '',
	'band_count': len(bands),
	'band_namespaces': band_ns[:20]
}
print(json.dumps(result))
" 2>/dev/null || echo '{"top_keys":[],"launcher_key":false,"apps_key":false,"band_key":false,"launcher_band":false,"launcher_band_ns":"","band_count":0,"band_namespaces":[]}')

LAUNCHER_KEY_FOUND=$(echo "$ANALYSIS" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print('yes' if d.get('launcher_key') else 'no')" 2>/dev/null || echo "no")
APPS_KEY_FOUND=$(echo "$ANALYSIS" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print('yes' if d.get('apps_key') else 'no')" 2>/dev/null || echo "no")
BAND_KEY_FOUND=$(echo "$ANALYSIS" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print('yes' if d.get('band_key') else 'no')" 2>/dev/null || echo "no")
LAUNCHER_BAND_NS=$(echo "$ANALYSIS" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('launcher_band_ns',''))" 2>/dev/null || echo "")
TOP_LEVEL_KEYS=$(echo "$ANALYSIS" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(','.join(d.get('top_keys',[])))" 2>/dev/null || echo "")
BAND_NAMESPACES=$(echo "$ANALYSIS" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(','.join(d.get('band_namespaces',[])))" 2>/dev/null || echo "")
BAND_COUNT=$(echo "$ANALYSIS" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('band_count',0))" 2>/dev/null || echo "0")

# ── Poll for test app to appear in launcher data ───────────────────
APP_FOUND_IN_LAUNCHER="no"
FOUND_VIA=""

for i in $(seq 1 20); do
	RESULT=$(timeout 5 python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(p)
d = b''
while True:
	c = s.recv(65536)
	if not c: break
	d += c
state = json.loads(d)

# Search in launcher/apps top-level key
for key in ('launcher', 'apps', 'applications'):
	entries = state.get(key, [])
	if isinstance(entries, list):
		for entry in entries:
			name = str(entry.get('name', '')).lower() if isinstance(entry, dict) else str(entry).lower()
			app_id = str((entry.get('app_id') or '')).lower() if isinstance(entry, dict) else ''
			if 'bl352' in name or 'bl352' in app_id or 'ca6' in name:
				print(f'yes:{key}:{name}')
				exit(0)

# Search in bands for launcher namespace
for band in state.get('bands', []):
	ns = band.get('namespace', '').lower() if isinstance(band, dict) else ''
	kind = band.get('kind', '').lower() if isinstance(band, dict) else ''
	elements = band.get('elements', []) if isinstance(band, dict) else []
	if 'launcher' in ns or 'applist' in ns or 'launcher' in kind:
		for elem in elements:
			elem_str = str(elem).lower()
			if 'bl352' in elem_str or 'ca6' in elem_str:
				print(f'yes:band.{ns}:{elem_str[:60]}')
				exit(0)

print('no::')
" 2>/dev/null || echo "no::")

	if echo "$RESULT" | grep '^yes:' >/dev/null; then
		APP_FOUND_IN_LAUNCHER="yes"
		FOUND_VIA=$(echo "$RESULT" | cut -d: -f2-)
		break
	fi
	sleep 0.5
done

# ── Check existing check-ca6 script for correct key usage ──────────
CA6_SCRIPT=""
CA6_USES_CORRECT_KEY="unknown"
for candidate in \
	"/srv/sankasi/tools/pc3/check-ca6-desktop-files.sh" \
	"/srv/sankasi/wt-sk/pkg/tools/pc3/check-ca6-desktop-files.sh" \
	"tools/pc3/check-ca6-desktop-files.sh"; do
	if [ -f "$candidate" ]; then
		CA6_SCRIPT="$candidate"
		break
	fi
done

if [ -n "$CA6_SCRIPT" ] && [ -f "$CA6_SCRIPT" ]; then
	# Check what key the script looks for
	if grep -qE "launcher|Launcher|bands.*launcher" "$CA6_SCRIPT" 2>/dev/null; then
		CA6_USES_CORRECT_KEY="yes"
	else
		CA6_USES_CORRECT_KEY="no"
	fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl352-ca6-launcher-band-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "inspect_socket=$INSPECT_SOCK"
	echo "test_desktop_file=$TEST_DESKTOP_FILE"
	echo "test_desktop_exists=$([ -f "$TEST_DESKTOP_FILE" ] && echo yes || echo no)"
	echo ""
	echo "Inspect socket structure:"
	echo "  top_level_keys=$TOP_LEVEL_KEYS"
	echo "  launcher_key_found=$LAUNCHER_KEY_FOUND"
	echo "  apps_key_found=$APPS_KEY_FOUND"
	echo "  band_key_found=$BAND_KEY_FOUND"
	echo "  band_count=$BAND_COUNT"
	echo "  band_namespaces=$BAND_NAMESPACES"
	echo "  launcher_band_namespace=${LAUNCHER_BAND_NS:-none}"
	echo ""
	echo "Test app in launcher:"
	echo "  app_found=$APP_FOUND_IN_LAUNCHER"
	echo "  found_via=${FOUND_VIA:-none}"
	echo ""
	echo "CA6 script diagnosis:"
	echo "  ca6_script=${CA6_SCRIPT:-not found}"
	echo "  ca6_uses_launcher_key=$CA6_USES_CORRECT_KEY"
	echo ""
	echo "Raw inspect keys (first 500 chars):"
	echo "$RAW_INSPECT" | { head -c 500; cat >/dev/null; }
	echo ""
} > "$EVIDENCE"

# Determine root cause and pass/fail
if [ "$APP_FOUND_IN_LAUNCHER" = "yes" ]; then
	echo "PASS $ROW $EVIDENCE"
	exit 0
fi

# App not found — diagnose why
if [ "$BAND_KEY_FOUND" != "yes" ] && [ "$LAUNCHER_KEY_FOUND" != "yes" ] && [ "$APPS_KEY_FOUND" != "yes" ]; then
	echo "FAIL $ROW inspect socket has no launcher/band/apps keys (product bug: compositor not reporting launcher data)"
	exit 0
fi

if [ "$BAND_KEY_FOUND" = "yes" ] && [ "$BAND_COUNT" -gt 0 ] && [ -z "$LAUNCHER_BAND_NS" ]; then
	echo "FAIL $ROW bands exist but none have launcher namespace (product bug: launcher band missing from compositor output)"
	exit 0
fi

if [ "$CA6_USES_CORRECT_KEY" = "no" ] && [ -n "$CA6_SCRIPT" ]; then
	echo "FAIL $ROW check-ca6 script does not reference launcher key (check bug: script reads wrong inspect key)"
	exit 0
fi

echo "FAIL $ROW test .desktop file did not appear in launcher within 10s (found_via=${FOUND_VIA:-none}, launcher_key=$LAUNCHER_KEY_FOUND, band_count=$BAND_COUNT)"
exit 0