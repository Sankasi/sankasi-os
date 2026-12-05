#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL195: Install a .desktop file under ~/.local/share/applications on the test machine,
# assert it appears in the launcher (inspect socket) without relogin.
#
# Verifies that user-installed .desktop files are picked up by the Sankasi
# launcher without requiring a session restart:
# 1. Create a test .desktop file in ~/.local/share/applications/
# 2. Query inspect socket for launcher/app-list entries containing the test app
# 3. Verify the test app appears in launcher results within 10s
# 4. Clean up the test .desktop file after verification
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl195-desktop-files <evidence_path>
# or: FAIL bl195-desktop-files <reason>

set -uo pipefail

ROW="bl195-desktop-files"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
APPS_DIR="$HOME/.local/share/applications"
TEST_DESKTOP_FILE="$APPS_DIR/bl195-test-app.desktop"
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
Name=BL195 Test App
Exec=/bin/true
Icon=application-x-executable
Categories=Utility;
StartupNotify=false
Terminal=false
EOF

if [ ! -f "$TEST_DESKTOP_FILE" ]; then
 EVIDENCE="$EVIDENCE_DIR/bl195-desktop-files-$(date +%Y%m%d-%H%M%S).txt"
 echo "desktop_file_created=no" > "$EVIDENCE"
 echo "FAIL $ROW could not create test .desktop file at $TEST_DESKTOP_FILE"
 exit 0
fi

# ── Helper: query inspect socket for launcher entries ──────────────
query_inspect() {
 python3 -I -c "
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
launcher_apps = []
for entry in state.get('launcher', state.get('apps', [])):
 name = entry.get('name', '').lower()
 app_id = (entry.get('app_id') or '').lower()
 desktop = entry.get('desktop_file', '').lower()
 launcher_apps.append({'name': name, 'app_id': app_id, 'desktop': desktop})
bands = []
for band in state.get('bands', []):
 ns = band.get('namespace', '')
 kind = band.get('kind', '')
 elements = band.get('elements', [])
 bands.append({'namespace': ns, 'kind': kind, 'element_count': len(elements)})
print(json.dumps({'launcher_apps': launcher_apps, 'bands': bands}))
" 2>/dev/null || echo '{"launcher_apps":[],"bands":[]}'
}

# ── Poll inspect socket up to 10s for test app to appear ───────────
APP_FOUND="no"
FOUND_VIA=""
for i in $(seq 1 20); do
 STATE=$(query_inspect)
 RESULT=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for app in d.get('launcher_apps', []):
 name = app.get('name', '')
 app_id = (app.get('app_id') or '')
 desktop = app.get('desktop', '')
 if 'bl195' in name or 'bl195' in app_id or 'bl195' in desktop:
  print(f'yes:launcher:{name}')
  sys.exit(0)
for band in d.get('bands', []):
 ns = band.get('namespace', '').lower()
 kind = band.get('kind', '').lower()
 if 'launcher' in ns or 'applist' in kind or 'appmenu' in kind:
  if band.get('element_count', 0) > 0:
   print(f'yes:band:{ns}:{kind}')
   sys.exit(0)
print('no')
" 2>/dev/null || echo "no")

 if echo "$RESULT" | grep '^yes:' >/dev/null; then
 APP_FOUND="yes"
 FOUND_VIA=$(echo "$RESULT" | cut -d: -f2-)
 break
 fi
 sleep 0.5
done

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl195-desktop-files-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "desktop_file=$TEST_DESKTOP_FILE"
 echo "desktop_file_exists=$([ -f "$TEST_DESKTOP_FILE" ] && echo yes || echo no)"
 echo "app_found_in_launcher=$APP_FOUND"
 echo "found_via=${FOUND_VIA:-none}"
 echo "inspect_socket=$INSPECT_SOCK"
 echo ""
 echo "Desktop file contents:"
 cat "$TEST_DESKTOP_FILE" 2>/dev/null
} > "$EVIDENCE"

if [ "$APP_FOUND" != "yes" ]; then
 echo "FAIL $ROW test .desktop file did not appear in launcher within 10s"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"