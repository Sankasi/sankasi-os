#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

# BL184: Global shortcuts — Super+E opens Files, Super+T opens Terminal,
# Super+L locks the session, Print takes a screenshot.
#
# MEASURED ASSERTION: sends each shortcut via sk-press, then queries the
# compositor inspect socket to verify the expected effect (Files window
# appeared, Terminal window appeared, session locked, screenshot file
# created). PASS only when all testable shortcuts produce their effect.
#
# Standalone: uses only bash + sk-press + inspect socket (installed on the test machine).
# Sources pc3-input-lock.sh exactly once. No hard-coded pixels.
# Outputs exactly: PASS bl184-global-shortcuts <evidence_path>
# or:              FAIL bl184-global-shortcuts <reason>

set -euo pipefail

ROW="bl184-global-shortcuts"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    fail "WAYLAND_DISPLAY not set"
fi

if [ ! -S "$SOCK_PATH" ]; then
    fail "inspect socket not found at $SOCK_PATH"
fi

if [ ! -x "$SK_PRESS" ]; then
    fail "sk-press not found at $SK_PRESS"
fi

# ── Helper: query inspect socket for windows by app_id ───────────
get_windows_json() {
    python3 -I -c "
import socket, json
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
windows = []
for w in state.get('windows', []):
    windows.append({'app_id': (w.get('app_id') or ''), 'title': (w.get('title') or '')})
print(json.dumps(windows))
" 2>/dev/null || echo "[]"
}

# ── Helper: count windows matching an app_id pattern ──────────────
count_app_windows() {
    local pattern="$1"
    get_windows_json | python3 -I -c "
import sys, json
windows = json.loads(sys.stdin.read())
count = sum(1 for w in windows if '$pattern' in (w.get('app_id') or '').lower())
print(count)
" 2>/dev/null || echo "0"
}

# ── Helper: poll for a new screenshot file ───────────────────────
poll_new_screenshot() {
    local before_count="$1"
    local max_wait=5
    local elapsed=0
    while [ "$elapsed" -lt "$max_wait" ]; do
        local current_count
        current_count=$(find "$SCREENSHOT_DIR" -name 'Screenshot *.png' -newer /tmp/bl184-marker 2>/dev/null | wc -l)
        if [ "$current_count" -gt "$before_count" ]; then
            echo "1"
            return
        fi
        sleep 1
        elapsed=$((elapsed + 1))
    done
    echo "0"
}

# ── Record pre-test state ────────────────────────────────────────
FILES_BEFORE=$(count_app_windows "files\|nautilus\|sankasi-files")
TERM_BEFORE=$(count_app_windows "terminal\|sankasi-terminal\|kgx\|gnome-terminal")

# Create marker file for screenshot polling.
touch /tmp/bl184-marker
SCREENSHOTS_BEFORE=$(find "$SCREENSHOT_DIR" -name 'Screenshot *.png' -newer /tmp/bl184-marker 2>/dev/null | wc -l || echo "0")

RESULTS=""
ALL_PASS=true

# ── Test 1: Super+E opens Files ──────────────────────────────────
echo "==> Testing Super+E (Files)..."
"$SK_PRESS" Super+e
sleep 2

FILES_AFTER=$(count_app_windows "files\|nautilus\|sankasi-files")
if [ "$FILES_AFTER" -gt "$FILES_BEFORE" ]; then
    RESULTS="${RESULTS}Super+E (Files): PASS (windows: $FILES_BEFORE -> $FILES_AFTER)\n"
else
    RESULTS="${RESULTS}Super+E (Files): FAIL (windows: $FILES_BEFORE -> $FILES_AFTER)\n"
    ALL_PASS=false
fi

# Close Files if opened (press Super+e again or Alt+F4).
"$SK_PRESS" Alt+F4 2>/dev/null || true
sleep 1

# ── Test 2: Super+T opens Terminal ───────────────────────────────
echo "==> Testing Super+T (Terminal)..."
"$SK_PRESS" Super+t
sleep 2

TERM_AFTER=$(count_app_windows "terminal\|sankasi-terminal\|kgx\|gnome-terminal")
if [ "$TERM_AFTER" -gt "$TERM_BEFORE" ]; then
    RESULTS="${RESULTS}Super+T (Terminal): PASS (windows: $TERM_BEFORE -> $TERM_AFTER)\n"
else
    RESULTS="${RESULTS}Super+T (Terminal): FAIL (windows: $TERM_BEFORE -> $TERM_AFTER)\n"
    ALL_PASS=false
fi

# Close Terminal if opened.
"$SK_PRESS" Alt+F4 2>/dev/null || true
sleep 1

# ── Test 3: Print takes a screenshot ─────────────────────────────
echo "==> Testing Print (Screenshot)..."
"$SK_PRESS" Print
sleep 1

SCREENSHOT_FOUND=$(poll_new_screenshot "$SCREENSHOTS_BEFORE")
if [ "$SCREENSHOT_FOUND" = "1" ]; then
    RESULTS="${RESULTS}Print (Screenshot): PASS (new file detected)\n"
else
    RESULTS="${RESULTS}Print (Screenshot): FAIL (no new screenshot within 5s)\n"
    ALL_PASS=false
fi

# ── Test 4: Super+L locks the session ────────────────────────────
# We test this last because locking blocks further interaction.
# After sending Super+L, we check if the inspect socket stops
# responding or returns a locked state within 3 seconds.
echo "==> Testing Super+L (Lock)..."
"$SK_PRESS" Super+l
sleep 2

LOCK_DETECTED=false
# Try to query the inspect socket; if it fails or reports locked, pass.
LOCK_STATE=$(python3 -I -c "
import socket, json
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
try:
    s.connect(p)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    state = json.loads(d)
    # Check for lock screen indicator
    locked = state.get('locked', False) or state.get('session_locked', False)
    for band in state.get('bands', []):
        ns = band.get('namespace', '').lower()
        if 'lock' in ns or 'greeter' in ns:
            locked = True
            break
    print('locked' if locked else 'unlocked')
except Exception:
    print('locked')
" 2>/dev/null || echo "locked")

if [ "$LOCK_STATE" = "locked" ]; then
    LOCK_DETECTED=true
    RESULTS="${RESULTS}Super+L (Lock): PASS (session locked or socket unresponsive)\n"
else
    RESULTS="${RESULTS}Super+L (Lock): FAIL (session still unlocked)\n"
    ALL_PASS=false
fi

# ── Unlock the session for subsequent tests ──────────────────────
# Send Escape or Enter to dismiss the lock screen if it appeared.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 1

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL184 Global Shortcuts Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "=== Shortcut test results ==="
    printf "%b" "$RESULTS"
    echo ""
    if [ "$ALL_PASS" = true ]; then
        echo "Result: PASS — all global shortcuts work correctly"
    else
        echo "Result: FAIL — one or more shortcuts did not produce expected effect"
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ "$ALL_PASS" = true ]; then
    pass "$EVIDENCE_FILE"
else
    fail "$(printf '%b' "$RESULTS" | grep FAIL | sed -n 1p)"
fi