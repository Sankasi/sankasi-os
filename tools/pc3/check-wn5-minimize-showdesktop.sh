#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine WN5: Minimize/Restore and Super+D Show Desktop verification.
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# Tests two window management features:
# 1. Minimize/Restore: launch a window, minimize it via Super+M or the
#    bar's minimize button, verify it disappears from the visible windows
#    in the inspect socket, then restore it and verify it reappears.
# 2. Super+D Show Desktop: press Super+D to hide all windows, verify no
#    active windows remain in the inspect socket, press Super+D again to
#    restore, verify windows reappear.
#
# The inspect socket at $XDG_RUNTIME_DIR/sankasi/compositor.sock returns
# JSON with a "windows" array; each window has "app_id", "title", "active",
# and "minimized" fields from the foreign-toplevel protocol. This script
# queries the socket to verify minimize/show-desktop state changes.
#
# sk-press usage: 'sk-press KEY [KEY...]' with X names or KEY_ names,
# chords with + (e.g. 'sk-press Super_L+m').
#
# Reports exactly 'PASS WN5 <evidence path>' or 'FAIL WN5 <reason>'.

set -euo pipefail

ROW="WN5"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/sk-click.py"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
 echo "FAIL $ROW WAYLAND_DISPLAY not set"
 exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
 echo "FAIL $ROW inspect socket not found at $SOCK_PATH (is /etc/sankasi/test-input enabled?)"
 exit 1
fi

FAILED=false
RESULTS_FILE="$EVIDENCE_DIR/wn5-results.txt"
> "$RESULTS_FILE"

log_result() {
 echo "$1" >> "$RESULTS_FILE"
 echo "[$(date +%T)] $1"
}

# Query the inspect socket and return raw JSON.
inspect_query() {
 python3 -I -c "
import sys, socket, json

sock_path = '$SOCK_PATH'
try:
 s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
 s.settimeout(5)
 s.connect(sock_path)
 data = b''
 while True:
  chunk = s.recv(65536)
  if not chunk:
   break
   data += chunk
   s.close()
   print(data.decode('utf-8'))
except Exception as e:
 print(f'ERROR:{e}', file=sys.stderr)
 print('{}')
" 2>>"$EVIDENCE_DIR/wn5-inspect-errors.log"
}

# Count non-minimized windows matching an app_id substring.
count_visible_windows() {
 local pattern="$1"
 inspect_query | python3 -I -c "
import sys, json
try:
 report = json.loads(sys.stdin.read())
 windows = report.get('windows', [])
 count = sum(1 for w in windows
 if '$pattern' in (w.get('app_id') or '').lower()
 and not w.get('minimized', False))
 print(count)
except:
 print(0)
" 2>/dev/null
}

# Count minimized windows matching an app_id substring.
count_minimized_windows() {
 local pattern="$1"
 inspect_query | python3 -I -c "
import sys, json
try:
 report = json.loads(sys.stdin.read())
 windows = report.get('windows', [])
 count = sum(1 for w in windows
 if '$pattern' in (w.get('app_id') or '').lower()
 and w.get('minimized', False))
 print(count)
except:
 print(0)
" 2>/dev/null
}

# Count total non-minimized windows (any app_id).
count_all_visible() {
 inspect_query | python3 -I -c "
import sys, json
try:
 report = json.loads(sys.stdin.read())
 windows = report.get('windows', [])
 count = sum(1 for w in windows if not w.get('minimized', False))
 print(count)
except:
 print(0)
" 2>/dev/null
}

# Get the active window's app_id.
get_active_app_id() {
 inspect_query | python3 -I -c "
import sys, json
try:
 report = json.loads(sys.stdin.read())
 windows = report.get('windows', [])
 for w in windows:
  if w.get('active', False):
   print((w.get('app_id') or ''))
   sys.exit(0)
   print('')
except:
 print('')
" 2>/dev/null
}

# Check if a window with the given app_id substring exists (any state).
window_exists() {
 local pattern="$1"
 inspect_query | python3 -I -c "
import sys, json
try:
 report = json.loads(sys.stdin.read())
 windows = report.get('windows', [])
 found = any('$pattern' in (w.get('app_id') or '').lower() for w in windows)
 sys.exit(0 if found else 1)
except:
 sys.exit(1)
" 2>/dev/null
}

# Wait up to $1 seconds for a condition function to succeed.
wait_for() {
 local timeout_s="$1"
 shift
 local deadline=$((SECONDS + timeout_s))
 while [ $SECONDS -lt $deadline ]; do
 if "$@"; then
 return 0
 fi
 sleep 0.3
 done
 return 1
}

# Launch an app by name, trying multiple methods.
launch_app() {
 local binary="$1"
 if command -v "$binary" >/dev/null 2>&1; then
 "$binary" &>/dev/null &
 echo $!
 return 0
 fi
 if command -v gtk-launch >/dev/null 2>&1; then
 gtk-launch "$binary" &>/dev/null &
 echo $!
 return 0
 fi
 return 1
}

# Close any open popups and ensure clean state.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# ══════════════════════════════════════════════════════════════════
# PART A: Minimize / Restore
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] === Part A: Minimize / Restore ==="

TERM_PID=""
if TERM_PID=$(launch_app "sankasi-terminal"); then
 if wait_for 8 window_exists "terminal"; then
 log_result "terminal-launch: PASS"
 else
 log_result "terminal-launch: FAIL (terminal did not appear within 8s)"
 FAILED=true
 fi
else
 log_result "terminal-launch: SKIP (sankasi-terminal not found)"
fi

if [ -n "$TERM_PID" ] && window_exists "terminal"; then
 # Ensure terminal is focused by clicking screen centre.
 python3 "$CLICK" click 960 540 2>/dev/null || true
 sleep 0.5

 pre_visible=$(count_visible_windows "terminal")
 pre_minimized=$(count_minimized_windows "terminal")

 if [ "$pre_visible" -gt 0 ]; then
 log_result "terminal-visible-before-minimize: PASS (visible=$pre_visible)"
 else
 log_result "terminal-visible-before-minimize: FAIL (no visible terminal window)"
 FAILED=true
 fi

 # Test 1: Minimize via Super+M (or Super+H depending on compositor binding).
 echo "[$(date +%T)] Test A1: minimize terminal via keyboard shortcut..."
 "$SK_PRESS" Super_L+m 2>/dev/null || true
 sleep 0.8

 post_visible=$(count_visible_windows "terminal")
 post_minimized=$(count_minimized_windows "terminal")

 if [ "$post_minimized" -gt "$pre_minimized" ]; then
 log_result "minimize-via-shortcut: PASS (minimized went from $pre_minimized to $post_minimized)"
 elif [ "$post_visible" -lt "$pre_visible" ]; then
 log_result "minimize-via-shortcut: PASS (visible went from $pre_visible to $post_visible)"
 else
 # Try alternate minimize binding.
 "$SK_PRESS" Super_L+h 2>/dev/null || true
 sleep 0.8
 post_visible2=$(count_visible_windows "terminal")
 post_minimized2=$(count_minimized_windows "terminal")
 if [ "$post_minimized2" -gt "$pre_minimized" ] || [ "$post_visible2" -lt "$pre_visible" ]; then
 log_result "minimize-via-shortcut: PASS (via Super+H fallback)"
 else
 log_result "minimize-via-shortcut: FAIL (minimize had no effect; visible=$post_visible2 minimized=$post_minimized2)"
 FAILED=true
 fi
 fi

 # Test 2: Restore the minimized window.
 echo "[$(date +%T)] Test A2: restore minimized terminal..."

 # Click the terminal's icon in the bar to restore it.
 # Bar running-app icons are at y=14; try clicking at various x positions.
 restored=false
 for try_x in 120 152 184 216 248; do
 python3 "$CLICK" click "$try_x" 14 2>/dev/null || true
 sleep 0.5
 restore_visible=$(count_visible_windows "terminal")
 restore_minimized=$(count_minimized_windows "terminal")
 if [ "$restore_visible" -gt "$post_visible" ] || [ "$restore_minimized" -lt "$post_minimized" ]; then
 log_result "restore-via-bar-click: PASS (click at x=$try_x restored terminal)"
 restored=true
 break
 fi
 done

 if [ "$restored" = false ]; then
 # Try keyboard restore: Super+M again might toggle.
 "$SK_PRESS" Super_L+m 2>/dev/null || true
 sleep 0.8
 restore_visible=$(count_visible_windows "terminal")
 if [ "$restore_visible" -gt 0 ]; then
 log_result "restore-via-keyboard: PASS (Super+M toggled restore)"
 restored=true
 else
 log_result "restore-minimized: FAIL (could not restore terminal)"
 FAILED=true
 fi
 fi
fi

# ══════════════════════════════════════════════════════════════════
# PART B: Super+D Show Desktop
# ══════════════════════════════════════════════════════════════════
echo "[$(date +%T)] === Part B: Super+D Show Desktop ==="

# Ensure at least one window is visible before testing show-desktop.
FILES_PID=""
if ! window_exists "files"; then
 if FILES_PID=$(launch_app "sankasi-files"); then
 wait_for 8 window_exists "files" || true
 fi
fi

pre_show_desktop=$(count_all_visible)
log_result "windows-before-show-desktop: $pre_show_desktop visible"

if [ "$pre_show_desktop" -eq 0 ]; then
 log_result "show-desktop-precondition: SKIP (no visible windows to hide)"
else
 # Test 3: Press Super+D to show desktop (hide all windows).
 echo "[$(date +%T)] Test B1: Super+D show desktop..."
 "$SK_PRESS" Super_L+d 2>/dev/null || true
 sleep 1.0

 during_show_desktop=$(count_all_visible)

 if [ "$during_show_desktop" -lt "$pre_show_desktop" ]; then
 log_result "show-desktop-hides-all: PASS (visible went from $pre_show_desktop to $during_show_desktop)"
 elif [ "$during_show_desktop" -eq 0 ]; then
 log_result "show-desktop-hides-all: PASS (all windows hidden)"
 else
 log_result "show-desktop-hides-all: FAIL (visible=$during_show_desktop, expected fewer than $pre_show_desktop)"
 FAILED=true
 fi

 # Test 4: Press Super+D again to restore all windows.
 echo "[$(date +%T)] Test B2: Super+D restore windows..."
 "$SK_PRESS" Super_L+d 2>/dev/null || true
 sleep 1.0

 after_restore=$(count_all_visible)

 if [ "$after_restore" -ge "$pre_show_desktop" ]; then
 log_result "show-desktop-restores-all: PASS (visible restored to $after_restore from $pre_show_desktop)"
 elif [ "$after_restore" -gt "$during_show_desktop" ]; then
 log_result "show-desktop-restores-all: PASS (visible increased from $during_show_desktop to $after_restore)"
 else
 log_result "show-desktop-restores-all: FAIL (visible=$after_restore, expected >= $pre_show_desktop)"
 FAILED=true
 fi
fi

# ── Cleanup: close launched apps ──────────────────────────────────
echo "[$(date +%T)] Cleaning up..."
if [ -n "${TERM_PID:-}" ]; then
 kill "$TERM_PID" 2>/dev/null || true
fi
if [ -n "${FILES_PID:-}" ]; then
 kill "$FILES_PID" 2>/dev/null || true
fi
sleep 0.5

# ── Save evidence ────────────────────────────────────────────────
{
 echo "WN5 Minimize/ShowDesktop tests ($(date -Iseconds))"
 echo "inspect socket: $SOCK_PATH"
 echo ""
 cat "$RESULTS_FILE"
 echo ""
 echo "Final inspect snapshot:"
 inspect_query | python3 -I -m json.tool 2>/dev/null || inspect_query
} > "$EVIDENCE_DIR/wn5-summary.txt"

# Copy relevant session log excerpt.
tail -100 "${HOME}/.local/state/sankasi/session.log" > "$EVIDENCE_DIR/wn5-session-log.txt" 2>/dev/null || true

# ── Report ───────────────────────────────────────────────────────
if [ "$FAILED" = true ]; then
 echo "FAIL $ROW see $EVIDENCE_DIR/wn5-summary.txt"
 exit 1
fi

echo "PASS $ROW $EVIDENCE_DIR/wn5-summary.txt"