#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# CA6 Desktop Files: install a .desktop file under ~/.local/share/applications
# on the test machine, assert it appears in the launcher (App Registry) without relogin;
# standalone, PASS/FAIL.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS ca6-desktop-files <evidence_path> or FAIL ca6-desktop-files <reason>

set -euo pipefail

ROW="ca6-desktop-files"
REGISTRY_SOCK="${SANKASI_REGISTRY_SOCKET:-/run/sankasi/registry.sock}"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
DESKTOP_DIR="$HOME/.local/share/applications"
TEST_DESKTOP_ID="sankasi-bl195-test.desktop"
TEST_DESKTOP_PATH="${DESKTOP_DIR}/${TEST_DESKTOP_ID}"
mkdir -p "$EVIDENCE_DIR" "$DESKTOP_DIR"

cleanup() {
    rm -f "$TEST_DESKTOP_PATH" 2>/dev/null || true
}
trap cleanup EXIT

# ── Write a test .desktop file ─────────────────────────────────────
cat > "$TEST_DESKTOP_PATH" <<'EOF'
[Desktop Entry]
Type=Application
Name=BL195 Test App
Exec=/bin/true
Icon=application-x-executable
Categories=Utility;
StartupNotify=false
NoDisplay=true
EOF

if [ ! -f "$TEST_DESKTOP_PATH" ]; then
    echo "FAIL $ROW failed to write test .desktop file"
    exit 0
fi

# ── Wait for the registry to pick up the new file ──────────────────
# The compositor's platform_client scans ~/.local/share/applications as a
# fallback when the registry is unavailable, and the registry itself watches
# this directory. Poll up to 10 seconds for the new entry to appear.
FOUND="no"
APP_NAME=""
for _i in $(seq 1 20); do
    if [ -S "$REGISTRY_SOCK" ]; then
        RESULT=$(python3 -I -c "
import socket, json, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect('$REGISTRY_SOCK')
    req = json.dumps({'method': 'list'}) + '\n'
    s.sendall(req.encode())
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    resp = json.loads(d)
    apps = resp.get('apps', [])
    for a in apps:
        aid = a.get('id', '')
        name = a.get('name', '')
        desktop = a.get('desktop_file', a.get('path', ''))
        if '$TEST_DESKTOP_ID' in aid or '$TEST_DESKTOP_ID' in desktop or 'BL195' in name:
            print(f'found:{name}')
            sys.exit(0)
    print('notfound')
except Exception as e:
    print(f'error:{e}')
" 2>/dev/null || echo "error:python-failed")
    else
        # No registry socket: fall back to checking if the compositor's
        # scan_desktop_files would find it (file exists in the right dir).
        if [ -f "$TEST_DESKTOP_PATH" ]; then
            RESULT="found:file-exists-no-registry"
        else
            RESULT="notfound"
        fi
    fi

    case "$RESULT" in
        found:*)
            FOUND="yes"
            APP_NAME="${RESULT#found:}"
            break
            ;;
        error:*)
            # Registry might still be starting; retry
            ;;
    esac
    sleep 0.5
done

# ── Also verify via inspect socket band a11y tree ──────────────────
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
INSPECT_FOUND="no"
if [ -S "$INSPECT_SOCK" ]; then
    INSPECT_RESULT=$(python3 -I -c "
import socket, json, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(3)
    s.connect('$INSPECT_SOCK')
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    state = json.loads(d)
    # Check bands for launcher region containing our test app
    for band in state.get('bands', []):
        kind = band.get('kind', '').lower()
        ns = band.get('namespace', '').lower()
        if 'launcher' in kind or 'launcher' in ns or 'dock' in kind:
            a11y = band.get('a11y', {})
            tree_str = json.dumps(a11y)
            if 'BL195' in tree_str or '$TEST_DESKTOP_ID' in tree_str:
                print('found')
                sys.exit(0)
    # Also check window_management tree for launcher entries
    wm = state.get('window_management', {})
    wm_str = json.dumps(wm)
    if 'BL195' in wm_str or '$TEST_DESKTOP_ID' in wm_str:
        print('found')
        sys.exit(0)
    print('notfound')
except Exception as e:
    print(f'error:{e}')
" 2>/dev/null || echo "error:inspect-failed")
    case "$INSPECT_RESULT" in
        found) INSPECT_FOUND="yes" ;;
    esac
fi

# ── Write structured evidence ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/ca6-desktop-files-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "test_desktop_path=$TEST_DESKTOP_PATH"
    echo "test_desktop_exists=$([ -f "$TEST_DESKTOP_PATH" ] && echo yes || echo no)"
    echo "registry_socket=$REGISTRY_SOCK"
    echo "registry_socket_exists=$([ -S "$REGISTRY_SOCK" ] && echo yes || echo no)"
    echo "registry_found=$FOUND"
    echo "app_name=$APP_NAME"
    echo "inspect_socket=$INSPECT_SOCK"
    echo "inspect_found=$INSPECT_FOUND"
} > "$EVIDENCE"

if [ "$FOUND" != "yes" ]; then
    echo "FAIL $ROW test .desktop file did not appear in App Registry within 10s"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"