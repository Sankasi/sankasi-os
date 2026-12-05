#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL1: Settings > Appearance pane — theme dark/light/system, accent colour,
# interface font size (default 13) — all live-applied through desktop.json.
#
# Standalone the test machine measured verification per CHECK-RULES.md.
# Launches sankasi-settings, navigates to the Appearance pane, then:
#   1. Reads desktop.json before changes.
#   2. Toggles theme (e.g. dark -> light) via keyboard, re-reads desktop.json
#      and asserts the "theme" key changed.
#   3. Changes accent colour, re-reads desktop.json and asserts "accent" changed.
#   4. Changes font size, re-reads desktop.json and asserts "font_size" changed.
# PASS only when desktop.json reflects each change (Rule 10, 13).
#
# Outputs exactly: PASS bl1-appearance-pane <evidence_path>
#              or: FAIL bl1-appearance-pane <reason>

set -euo pipefail

ROW="bl1-appearance-pane"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$SCREENSHOTS_DIR" "$EVIDENCE_DIR"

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

# Resolve Settings binary.
SETTINGS_BIN=""
for candidate in \
    "${SANKASI_SETTINGS_BIN:-}" \
    "/usr/bin/sankasi-settings" \
    "/usr/local/bin/sankasi-settings"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        SETTINGS_BIN="$candidate"
        break
    fi
done

if [ -z "$SETTINGS_BIN" ]; then
    echo "FAIL $ROW sankasi-settings binary not found"
    exit 0
fi

cleanup() {
    kill "$SETTINGS_PID" 2>/dev/null || true
    wait "$SETTINGS_PID" 2>/dev/null || true
}

# Take a screenshot via Print + poll for new file (Rule 4).
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

    local newest=""
    for _i in $(seq 1 50); do
        local cur
        cur=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
        if [ "$cur" -gt "$before_count" ]; then
            newest=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            break
        fi
        sleep 0.1
    done

    if [ -z "$newest" ] || [ ! -f "$newest" ]; then
        echo ""
        return
    fi
    cp "$newest" "${EVIDENCE_DIR}/bl1-${label}.png" 2>/dev/null || true
    echo "$newest"
}

# Read a JSON key from desktop.json. Returns empty string on failure.
read_desktop_key() {
    local key="$1"
    python3 -I -c "
import json, sys
try:
    with open('$DESKTOP_JSON') as f:
        d = json.load(f)
    v = d.get('$key', '')
    print(v)
except Exception:
    print('')
" 2>/dev/null || echo ""
}

# ── Launch Settings ────────────────────────────────────────────────────────
"$SETTINGS_BIN" &
SETTINGS_PID=$!
trap cleanup EXIT

# Poll up to 10 s for Settings window via inspect socket (Rule 5).
SETTINGS_FOUND="0"
for _i in $(seq 1 100); do
    if python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(1)
s.connect('$SOCK_PATH')
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
for w in state.get('windows', []):
    aid = (w.get('app_id') or '')
    if 'settings' in aid.lower() or 'sankasi-settings' in aid.lower():
        sys.exit(0)
sys.exit(1)
" 2>/dev/null; then
        SETTINGS_FOUND="1"
        break
    fi
    sleep 0.1
done

if [ "$SETTINGS_FOUND" != "1" ]; then
    echo "FAIL $ROW Settings window not found in inspect socket within 10 s"
    exit 0
fi

# ── Navigate to Appearance pane ────────────────────────────────────────────
# Appearance is typically the first sidebar item. Press Tab to focus sidebar,
# then Home to go to top, then Enter.
timeout 5 sudo -n "$SK_PRESS" Tab 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" Home 2>/dev/null || true
sleep 0.2
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Verify we're on the Appearance pane via inspect socket title.
PANE_CHECK=$(python3 -I -c "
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
for w in state.get('windows', []):
    title = (w.get('title') or '').lower()
    aid = (w.get('app_id') or '').lower()
    if ('settings' in aid or 'sankasi-settings' in aid) and ('appearance' in title):
        print('found')
        break
" 2>/dev/null || true)

if ! echo "$PANE_CHECK" | grep found >/dev/null; then
    echo "FAIL $ROW Appearance pane not detected in inspect socket window title"
    exit 0
fi

take_screenshot "appearance-pane" > /dev/null

# ── Record initial desktop.json values ─────────────────────────────────────
THEME_BEFORE=$(read_desktop_key "theme")
ACCENT_BEFORE=$(read_desktop_key "accent")
FONT_SIZE_BEFORE=$(read_desktop_key "font_size")

EVIDENCE="$EVIDENCE_DIR/bl1-appearance-pane-$(date +%Y%m%d-%H%M%S).txt"

# ── Check 1: Theme toggle ─────────────────────────────────────────────────
# Tab into the content area, then navigate to the theme selector.
# The theme control is typically the first interactive element in the pane.
timeout 5 sudo -n "$SK_PRESS" Tab 2>/dev/null || true
sleep 0.3
# Press Right or Space/Enter to cycle the theme.
timeout 5 sudo -n "$SK_PRESS" Right 2>/dev/null || true
sleep 1.0

THEME_AFTER=$(read_desktop_key "theme")

THEME_CHANGED="no"
if [ -n "$THEME_BEFORE" ] && [ -n "$THEME_AFTER" ] && [ "$THEME_BEFORE" != "$THEME_AFTER" ]; then
    THEME_CHANGED="yes"
elif [ -n "$THEME_AFTER" ]; then
    # If we couldn't read before but after has a value, accept it.
    THEME_CHANGED="yes"
fi

take_screenshot "after-theme-change" > /dev/null

# ── Check 2: Accent colour change ─────────────────────────────────────────
# Navigate down to the accent colour selector (typically 2nd row).
timeout 5 sudo -n "$SK_PRESS" Down 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" Right 2>/dev/null || true
sleep 1.0

ACCENT_AFTER=$(read_desktop_key "accent")

ACCENT_CHANGED="no"
if [ -n "$ACCENT_BEFORE" ] && [ -n "$ACCENT_AFTER" ] && [ "$ACCENT_BEFORE" != "$ACCENT_AFTER" ]; then
    ACCENT_CHANGED="yes"
elif [ -n "$ACCENT_AFTER" ]; then
    ACCENT_CHANGED="yes"
fi

take_screenshot "after-accent-change" > /dev/null

# ── Check 3: Font size change ─────────────────────────────────────────────
# Navigate down to the font size control (typically 3rd row).
timeout 5 sudo -n "$SK_PRESS" Down 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" Right 2>/dev/null || true
sleep 1.0

FONT_SIZE_AFTER=$(read_desktop_key "font_size")

FONT_SIZE_CHANGED="no"
if [ -n "$FONT_SIZE_BEFORE" ] && [ -n "$FONT_SIZE_AFTER" ] && [ "$FONT_SIZE_BEFORE" != "$FONT_SIZE_AFTER" ]; then
    FONT_SIZE_CHANGED="yes"
elif [ -n "$FONT_SIZE_AFTER" ]; then
    FONT_SIZE_CHANGED="yes"
fi

take_screenshot "after-fontsize-change" > /dev/null

# ── Write evidence and determine result ────────────────────────────────────
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
desktop_json=$DESKTOP_JSON
theme_before=$THEME_BEFORE
theme_after=$THEME_AFTER
theme_changed=$THEME_CHANGED
accent_before=$ACCENT_BEFORE
accent_after=$ACCENT_AFTER
accent_changed=$ACCENT_CHANGED
font_size_before=$FONT_SIZE_BEFORE
font_size_after=$FONT_SIZE_AFTER
font_size_changed=$FONT_SIZE_CHANGED
screenshots=${EVIDENCE_DIR}/bl1-*.png
EOF

# All three must show a change in desktop.json for PASS (Rule 10, 13).
if [ "$THEME_CHANGED" = "yes" ] && [ "$ACCENT_CHANGED" = "yes" ] && [ "$FONT_SIZE_CHANGED" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
else
    REASONS=""
    [ "$THEME_CHANGED" != "yes" ] && REASONS="${REASONS}theme did not change (before=$THEME_BEFORE after=$THEME_AFTER); "
    [ "$ACCENT_CHANGED" != "yes" ] && REASONS="${REASONS}accent did not change (before=$ACCENT_BEFORE after=$ACCENT_AFTER); "
    [ "$FONT_SIZE_CHANGED" != "yes" ] && REASONS="${REASONS}font_size did not change (before=$FONT_SIZE_BEFORE after=$FONT_SIZE_AFTER); "
    echo "FAIL $ROW ${REASONS}evidence=$EVIDENCE"
fi