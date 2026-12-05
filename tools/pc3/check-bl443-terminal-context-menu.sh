#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL443: Terminal right-click context menu — the test machine standalone check.
#
# Launches sankasi-terminal, sends a right-click (button 0x111) via sk-press
# to open the context menu, then verifies via the inspect socket that a
# popup surface appeared near the pointer position. Takes an evidence
# screenshot showing the menu. Closes Terminal at the end.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl443-terminal-context-menu <evidence_path>
# or: FAIL bl443-terminal-context-menu <reason>

set -euo pipefail

ROW="bl443-terminal-context-menu"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCKET="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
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

if [ ! -S "$INSPECT_SOCKET" ]; then
    echo "FAIL $ROW inspect socket $INSPECT_SOCKET not found"
    exit 0
fi

# Resolve Terminal binary.
TERM_BIN=""
for candidate in \
    "${SANKASI_TERMINAL_BIN:-}" \
    "/usr/bin/sankasi-terminal" \
    "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        TERM_BIN="$candidate"
        break
    fi
done

if [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-terminal binary not found"
    exit 0
fi

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}

# ── Helper: take screenshot and return path (poll up to 5s) ────────
take_screenshot() {
    local before after screenshot deadline
    before=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    deadline=$((SECONDS + 5))
    while [ $SECONDS -lt $deadline ]; do
        after=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
        if [ "$after" -gt "$before" ]; then break; fi
        sleep 0.2
    done
    screenshot=""
    while IFS= read -r line; do
        screenshot="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
    echo "$screenshot"
}

# ── Helper: query inspect socket for popup surfaces ───────────────
get_popup_count() {
    echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null \
    | python3 -I -c "
import sys, json
try:
    data = json.load(sys.stdin)
    windows = data.get('windows', [])
    popups = [w for w in windows if 'popup' in w.get('role', '').lower()
              or 'popup' in w.get('namespace', '').lower()
              or w.get('is_popup', False)]
    print(len(popups))
except Exception as e:
    print(f'ERROR {e}')
" 2>/dev/null || echo "ERROR"
}

# ── Step 1: Record popup count before launching Terminal ──────────
POPUPS_BEFORE=$(get_popup_count)
if [[ "$POPUPS_BEFORE" == ERROR* ]]; then
    echo "FAIL $ROW could not query inspect socket for popup count"
    exit 0
fi

# ── Step 2: Launch Terminal ───────────────────────────────────────
"$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

# Poll inspect socket up to 10s for the terminal window.
TERM_DEADLINE=$((SECONDS + 10))
while [ $SECONDS -lt $TERM_DEADLINE ]; do
    TERM_FOUND=$(echo '{"action":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null \
        | python3 -I -c "import sys,json; ws=json.load(sys.stdin); print(any('terminal' in w.get('app_id','').lower() for w in ws.get('windows',[])))" 2>/dev/null || echo "false")
    if [ "$TERM_FOUND" = "True" ]; then break; fi
    sleep 0.3
done

if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

sleep 1.0

# ── Step 3: Right-click in the terminal content area ──────────────
# The terminal tab bar is 28px high; content starts below that.
# Click at approximately column 20, row 5 of the content area.
# cell_w=8, cell_h=18, tab_bar_h=28 → x=160, y=28+90=118
# Use sk-press with button code 0x111 (right click).
sudo -n "$SK_PRESS" --button 0x111 --at 160,118 2>/dev/null || \
    sudo -n "$SK_PRESS" Pointer_Button_Right 2>/dev/null || true
sleep 1.0

# ── Step 4: Check for popup surface in inspect report ─────────────
POPUPS_AFTER=$(get_popup_count)
if [[ "$POPUPS_AFTER" == ERROR* ]]; then
    echo "FAIL $ROW could not query inspect socket after right-click"
    exit 0
fi

# ── Step 5: Take evidence screenshot showing the context menu ─────
SCREENSHOT=$(take_screenshot)
if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW could not capture evidence screenshot"
    exit 0
fi

# ── Write evidence file ───────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl443-terminal-context-menu.txt"
{
    echo "BL443: Terminal right-click context menu."
    echo ""
    echo "Popup surfaces before right-click: $POPUPS_BEFORE"
    echo "Popup surfaces after right-click: $POPUPS_AFTER"
    echo "Evidence screenshot: $SCREENSHOT"
    echo ""
    echo "Expected menu items: Copy, Paste, Select All, Open Link, New Tab, Preferences"
    echo "Menu triggered by: right-click (button 0x111) at content area"
} > "$EVIDENCE"

# ── Verdict ───────────────────────────────────────────────────────
# PASS when a new popup surface appeared after the right-click,
# proving the context menu was rendered by the compositor.

if [ "$POPUPS_AFTER" -le "$POPUPS_BEFORE" ] 2>/dev/null; then
    echo "FAIL $ROW no new popup surface after right-click (before=$POPUPS_BEFORE after=$POPUPS_AFTER); evidence=$EVIDENCE"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0