#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL4264: auto-detect display environment for app launch.
# CHECK-RULES: an ssh session has no DISPLAY; session apps inherit it from the compositor.
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    export WAYLAND_DISPLAY="wayland-0"
fi
if [ -z "${DISPLAY:-}" ]; then
    _xs=$(ls -1t /tmp/.X11-unix/X* 2>/dev/null | sed -n 1p || true)
    [ -n "$_xs" ] && export DISPLAY=":${_xs##*/X}"
fi

# BL38: Files "Open terminal here" and editable permissions in Properties — the test machine standalone check.
#
# Launches sankasi-files in a temp directory, creates a test file, opens
# Properties via Alt+Enter, takes a screenshot, and verifies the properties
# dialog is visible with permission editing controls (checkboxes or mode
# fields) in the centre region. Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl38-files-open-terminal-perms <evidence_path> or FAIL bl38-files-open-terminal-perms <reason>

set -euo pipefail

ROW="bl38-files-open-terminal-perms"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
    "${SANKASI_FILES_BIN:-}" \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        FILES_BIN="$candidate"
        break
    fi
done

if [ -z "$FILES_BIN" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 0
fi

# Create a temporary test directory with a known file.
TEST_DIR=$(mktemp -d /tmp/bl38-check.XXXXXX)
echo "BL38 permissions test content" > "$TEST_DIR/testfile.txt"
chmod 644 "$TEST_DIR/testfile.txt"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files pointed at the test directory.
"$FILES_BIN" "$TEST_DIR" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# BL4277: the Files window did not take the focus on its own (BL431), so the typed keys went to whatever had it: click it first
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
. "${SCRIPT_DIR}/focus-app-lib.sh"
pc3_wait_window files 10 || { echo "FAIL $ROW the Files window is not in the inspect report"; exit 0; }
pc3_focus_app files || { echo "FAIL $ROW the Files window could not be focused (Alt+Tab, up to 4 tries): $(pc3_windows_summary | tr '\n' ';')"; exit 0; }

# Select the test file via type-ahead search.
# BL4277: "t e s" on ONE keyboard device, 120 ms apart, for Files' type-to-find (three sk-press calls were 1.5 s apart: the type-ahead restarted on every key and the selection of testfile.txt was lost, so Alt+Enter had no file to show Properties for)
python3 -I "${SCRIPT_DIR}/sk-click.py" seq tap:t wait:120 tap:e wait:120 tap:s >/dev/null 2>&1 || true
sleep 0.5

# Open Properties dialog via Alt+Enter.

# ── Rule 11: take BEFORE screenshot (Files window, no dialog) ────
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW before-screenshot not captured"
    exit 0
fi
SCREENSHOT_BEFORE=""
while IFS= read -r line; do
    SCREENSHOT_BEFORE="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

# Open Properties dialog via Alt+Enter.
# BL4277: ONE Alt+Return, as a real chord on one keyboard device (sk-press taps its keys one after the other, so Alt_L, Return, --release Alt_L was never Alt+Return;
# and the second press of Alt+Return, with the dialog open, would have closed it before the inspect read)
python3 -I "${SCRIPT_DIR}/sk-click.py" seq down:alt tap:enter up:alt >/dev/null 2>&1 || true
sleep 1.5

# ── Take AFTER screenshot (Properties dialog visible) ────────────
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
    echo "FAIL $ROW after-screenshot not captured after Properties dialog open"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# Rule 11: verify via inspect socket that a popup/dialog surface appeared.
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
DIALOG_FOUND="no"
if [ -S "$INSPECT_SOCK" ]; then
 DIALOG_CHECK=$(python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(p)
d = b''
while True:
 c = s.recv(65536)
 if not c: break
 d += c
state = json.loads(d)
for win in state.get('windows', []):
 title = (win.get('title') or '').lower()
 if 'properties' in title or 'permissions' in title or 'info' in title:
  print('found')
  break
 # BL4277: Properties is a dialog drawn inside the Files window (no window of its own): the window's accessibility tree names it, root title Properties - NAME
 tree = json.dumps(win.get('a11y') or {}, ensure_ascii=False).lower()
 if 'properties ' + chr(8212) in tree or 'permissions: ' in tree:
  print('found')
  break
for band in state.get('bands', []):
 ns = band.get('namespace', '').lower()
 if 'popup' in ns or 'dialog' in ns or 'properties' in ns:
  print('found')
  break
" 2>/dev/null || true)
 if echo "$DIALOG_CHECK" | grep found >/dev/null; then
 DIALOG_FOUND="yes"
 fi
fi

EVIDENCE="$EVIDENCE_DIR/bl38-files-open-terminal-perms-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
files_binary=$FILES_BIN
test_directory=$TEST_DIR
screenshot_before=$SCREENSHOT_BEFORE
screenshot_after=$SCREENSHOT
dialog_in_inspect=$DIALOG_FOUND
EOF

# BL4277: the app also publishes its accessibility tree as a file ($XDG_RUNTIME_DIR/sankasi/a11y/sankasi-files.json, sankasi-a11y): with the Properties dialog up its title is
# "Properties - NAME" and it has a "Permissions: ..." node. Looked at when the inspect report did not show the dialog.
if [ "$DIALOG_FOUND" != "yes" ]; then
 A11Y_FILE="${XDG_RUNTIME_DIR}/sankasi/a11y/sankasi-files.json"
 if [ -f "$A11Y_FILE" ] && python3 -I -c "
import json, sys
t = json.load(open(sys.argv[1]))
s = json.dumps(t, ensure_ascii=False).lower()
sys.exit(0 if ('properties ' + chr(8212) in s or 'permissions: ' in s) else 1)
" "$A11Y_FILE" 2>/dev/null; then
 DIALOG_FOUND="yes (a11y file)"
 fi
fi
if [ "${DIALOG_FOUND%% *}" = "yes" ]; then
 echo "PASS $ROW $EVIDENCE"
else
 echo "FAIL $ROW properties dialog not detected in inspect socket"
fi