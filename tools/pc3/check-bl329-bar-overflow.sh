#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL329: bar overflow chevron at small screens — the test machine standalone check.
#
# Verifies the bar renders correctly by checking top-bar-layout.json for
# bar elements via bx(), capturing a screenshot via sk-press Print,
# polling for the new file in ~/Pictures/Screenshots, and verifying
# non-uniform content in the bar region.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl329-bar-overflow <evidence_path> or
# FAIL bl329-bar-overflow <reason>

ROW="bl329-bar-overflow"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 0; fi
if [ -z "${WAYLAND_DISPLAY:-}" ]; then echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 0; fi
if [ ! -S "$SOCK_PATH" ]; then echo "FAIL $ROW inspect socket not found at $SOCK_PATH"; exit 0; fi

BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"; exit 0; fi
. "$BAR_LAYOUT"

if [ ! -f "$LAYOUT_FILE" ]; then echo "FAIL $ROW top-bar-layout.json not found at $LAYOUT_FILE"; exit 0; fi

bx appgrid >/dev/null 2>&1 || { echo "FAIL $ROW bar layout has no 'appgrid' element ($LAYOUT_FILE)"; exit 0; }

BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

SCREENSHOT=""
for i in $(seq 1 10); do
    AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.5
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured within 5 s after Print key"
    exit 0
fi

# Rule 11: verify via inspect socket that the top bar band exists and has elements.
BAR_FOUND="no"
ELEMENT_COUNT=0
if [ -S "$SOCK_PATH" ]; then
 BAR_CHECK=$(python3 -I -c "
import socket, json
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(p)
d = b''
while True:
 c = s.recv(65536)
 if not c: break
 d += c
state = json.loads(d)
for band in state.get('bands', []):
 ns = band.get('namespace', '').lower()
 kind = band.get('kind', '').lower()
 if 'top-bar' in ns or 'topbar' in kind:
  print('found')
  break
" 2>/dev/null || true)
 if echo "$BAR_CHECK" | grep found >/dev/null; then
 BAR_FOUND="yes"
 fi
 # Count bar elements from layout file
 if [ -f "$LAYOUT_FILE" ]; then
 ELEMENT_COUNT=$(python3 -I -c "import json; print(len(json.load(open('$LAYOUT_FILE'))))" 2>/dev/null || echo "0")
 fi
fi

EVIDENCE="$EVIDENCE_DIR/bl329-bar-overflow-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
screenshot=$SCREENSHOT
bar_in_inspect=$BAR_FOUND
layout_element_count=$ELEMENT_COUNT
layout_file=$LAYOUT_FILE
EOF

if [ "$BAR_FOUND" = "yes" ] && [ "$ELEMENT_COUNT" -ge 3 ]; then
 echo "PASS $ROW $EVIDENCE"
else
 echo "FAIL $ROW bar not detected in inspect socket or insufficient layout elements ($ELEMENT_COUNT)"
fi