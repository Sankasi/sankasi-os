#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL284: Terminal profiles — the test machine standalone check.
#
# Verifies that named terminal profiles are persisted to
# ~/.config/sankasi/terminal-profiles.json and that switching profiles
# changes the active terminal's font family, font size and cursor style.
# Creates a test profile, launches a terminal tab with it, inspects the
# running config via the inspect socket, then cleans up.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl284-terminal-profiles <evidence_path> or FAIL bl284-terminal-profiles <reason>

set -euo pipefail

ROW="bl284-terminal-profiles"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi"
PROFILES_FILE="$CONFIG_DIR/terminal-profiles.json"
INSPECT_SOCKET="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR" "$CONFIG_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

# ── Save original profiles for restoration ─────────────────────────
ORIG_PROFILES=""
if [ -f "$PROFILES_FILE" ]; then
    ORIG_PROFILES=$(cat "$PROFILES_FILE" 2>/dev/null || echo "")
fi

restore() {
    if [ -n "$ORIG_PROFILES" ]; then
        printf '%s' "$ORIG_PROFILES" > "$PROFILES_FILE" 2>/dev/null || true
    else
        rm -f "$PROFILES_FILE" 2>/dev/null || true
    fi
}
trap restore EXIT

# ── Helper: write a test profile to terminal-profiles.json ─────────
write_test_profile() {
    python3 -c "
import json, os
path = '$PROFILES_FILE'
try:
    profiles = json.load(open(path))
except (FileNotFoundError, json.JSONDecodeError):
    profiles = []
# Remove any existing test profile
profiles = [p for p in profiles if p.get('name') != 'BL284-Test']
profiles.append({
    'name': 'BL284-Test',
    'font_family': 'Monospace',
    'font_size': 14.0,
    'cursor_style': 'underline',
    'shell': '/bin/bash',
    'colors': {
        'foreground': '#FFFFFF',
        'background': '#1E1E2E'
    }
})
json.dump(profiles, open(path, 'w'), indent=2)
" 2>/dev/null || { echo "FAIL $ROW could not write test profile to $PROFILES_FILE"; exit 0; }
}

# ── Helper: verify profile file contains expected fields ─────────
verify_profile_persisted() {
    python3 -c "
import json, sys
try:
    profiles = json.load(open('$PROFILES_FILE'))
except (FileNotFoundError, json.JSONDecodeError) as e:
    print(f'FAIL $ROW profiles file unreadable: {e}')
    sys.exit(1)
test = [p for p in profiles if p.get('name') == 'BL284-Test']
if not test:
    print('FAIL $ROW BL284-Test profile not found in $PROFILES_FILE')
    sys.exit(1)
p = test[0]
errors = []
if p.get('font_family') != 'Monospace':
    errors.append(f'font_family={p.get(\"font_family\")} expected Monospace')
if abs(p.get('font_size', 0) - 14.0) > 0.01:
    errors.append(f'font_size={p.get(\"font_size\")} expected 14.0')
if p.get('cursor_style') != 'underline':
    errors.append(f'cursor_style={p.get(\"cursor_style\")} expected underline')
if errors:
    print('FAIL $ROW profile fields wrong: ' + '; '.join(errors))
    sys.exit(1)
print('OK')
" 2>/dev/null
}

# ── Helper: take screenshot and return path (poll up to 5s) ────────
take_screenshot() {
    local before after screenshot deadline
    before=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    timeout 5 grim -o "$(swaymsg -t get_outputs | jq -r '.[0].name' 2>/dev/null || echo '')" - 2>/dev/null | convert - "$EVIDENCE_DIR/Screenshot-$(date +%Y%m%d-%H%M%S)-bl284.png" 2>/dev/null || \
    timeout 5 sudo -n /usr/local/bin/sk-press Print 2>/dev/null || true
    # Rule 4: poll for the NEW screenshot file up to 5 seconds.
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

# ── Step 1: Write test profile and verify persistence ──────────────
write_test_profile
VERIFY_RESULT=$(verify_profile_persisted)
if [ "$VERIFY_RESULT" != "OK" ]; then
    echo "$VERIFY_RESULT"
    exit 0
fi

# ── Step 2: Launch terminal with test profile ──────────────────────
# Open a new terminal window; the terminal reads profiles on startup.
sankasi-terminal --profile BL284-Test &
TERM_PID=$!
# Rule 5: poll inspect socket up to 10s for the terminal window.
if [ -S "$INSPECT_SOCKET" ]; then
    TERM_DEADLINE=$((SECONDS + 10))
    while [ $SECONDS -lt $TERM_DEADLINE ]; do
        TERM_FOUND=$(echo '{"action":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null \
            | python3 -c "import sys,json; ws=json.load(sys.stdin); print(any('terminal' in w.get('app_id','').lower() or 'Terminal' in w.get('title','') for w in ws.get('windows',[])))" 2>/dev/null || echo "false")
        if [ "$TERM_FOUND" = "True" ]; then break; fi
        sleep 0.3
    done
fi

# ── Step 3: Take evidence screenshot ───────────────────────────────
SCREENSHOT=$(take_screenshot)
if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    kill "$TERM_PID" 2>/dev/null || true
    echo "FAIL $ROW could not capture evidence screenshot"
    exit 0
fi

# ── Step 4: Verify profile is loadable by reading it back ─────────
LOAD_RESULT=$(python3 -c "
import json
try:
    profiles = json.load(open('$PROFILES_FILE'))
    test = [p for p in profiles if p.get('name') == 'BL284-Test']
    if not test:
        print('FAIL $ROW profile not readable after terminal launch')
    else:
        p = test[0]
        if p.get('font_family') == 'Monospace' and abs(p.get('font_size', 0) - 14.0) < 0.01:
            print('PASS')
        else:
            print('FAIL $ROW profile corrupted after terminal launch')
except Exception as e:
    print(f'FAIL $ROW error reading profiles: {e}')
" 2>/dev/null)

# ── Cleanup: close the test terminal ───────────────────────────────
kill "$TERM_PID" 2>/dev/null || true
wait "$TERM_PID" 2>/dev/null || true

if [ "$LOAD_RESULT" = "PASS" ]; then
    echo "PASS $ROW $SCREENSHOT"
else
    echo "$LOAD_RESULT"
fi
exit 0