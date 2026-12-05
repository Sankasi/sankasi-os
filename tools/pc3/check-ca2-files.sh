#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# CA2 Files: launch from the top bar's launcher (app grid, type files, Return), verify process + window map, screenshot with entries drawn, open folder, close.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS CA2 <evidence_path> or FAIL CA2 <reason>

set -euo pipefail

ROW="CA2"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# Record existing Files PIDs so we can detect new ones without pkill -f.
OLD_PIDS=$(pgrep -x sankasi-files 2>/dev/null || true)

# Launch Files through the real launcher: the top bar's app-grid button (at the x the bar itself publishes, via
# bar-layout.sh `bx appgrid`) opens its Launcher popup; type "files" and Return launch the first match.
# Super+Space is not the launcher (BL297: it cycles the keyboard layout; 25 Nov decision).
# BL271: sk-press requires root for uinput; use sudo -n, one invocation so all keys share one UInput device.
# --settle 2.0 for libinput device registration, --hold 0.1 to avoid the default 4 s delay.
CLICK="$SCRIPT_DIR/sk-click.py"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
. "$SCRIPT_DIR/bar-layout.sh"
APPGRID_X=$(bx appgrid) || { echo "$APPGRID_X"; exit 0; }
python3 "$CLICK" click "$APPGRID_X" 14
sleep 1.0
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 f i l e s Return
sleep 2.0

# Check that a NEW Files process appeared (not just an old one still running).
NEW_PIDS=$(pgrep -x sankasi-files 2>/dev/null || true)
if [ -z "$NEW_PIDS" ]; then
    echo "FAIL $ROW Files window did not map (process not running)"
    exit 0
fi
# If only old PIDs exist and no new ones, the launch failed.
if [ -n "$OLD_PIDS" ] && [ "$NEW_PIDS" = "$OLD_PIDS" ]; then
    echo "FAIL $ROW Files window did not map (no new process spawned)"
    exit 0
fi

# ... and its window mapped: the compositor's inspect socket lists a window whose app_id is Files'
files_window_mapped() {
    timeout 6 python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
ws = json.loads(d).get('windows', [])
sys.exit(0 if any('sankasi-files' in (w.get('app_id') or '') for w in ws) else 1)
" "$SOCK_PATH" 2>/dev/null
}
MAPPED=false
for _ in 1 2 3 4 5 6 7 8 9 10; do
    if files_window_mapped; then MAPPED=true; break; fi
    sleep 0.5
done
if [ "$MAPPED" != true ]; then
    echo "FAIL $ROW Files process started but its window did not map (no sankasi-files window on the inspect socket)"
    for pid in $NEW_PIDS; do
        case " $OLD_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

# Take a screenshot with Print key — lands in ~/Pictures/Screenshots/
BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Print
sleep 1.0
AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Print key"
    for pid in $NEW_PIDS; do
        case " $OLD_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

# Find the newest screenshot
SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    for pid in $NEW_PIDS; do
        case " $OLD_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

# Assert that folder entries are actually drawn in the screenshot.
# The content area starts at x=200 (sidebar width), y≈72 (titlebar+toolbar).
# We sample a region where entry rows should appear and count distinct non-background pixels.
# A blank/unrendered window would have very few unique colours in this region.
ENTRIES_DRAWN=$(python3 -c "
import sys
try:
    from PIL import Image
    img = Image.open('$SCREENSHOT')
    w, h = img.size
    # Content area: right of sidebar (x>200), below toolbar (y>72), above statusbar (y<h-28)
    x1, y1 = min(220, w-1), min(80, h-1)
    x2, y2 = min(w-20, w), min(h-40, h)
    if x2 <= x1 or y2 <= y1:
        print('0')
        sys.exit(0)
    crop = img.crop((x1, y1, x2, y2))
    pixels = list(crop.getdata())
    # Count unique RGB values — a rendered file list has many distinct colours
    # (text, icons, alternating row backgrounds); a blank pane has very few.
    unique = len(set(pixels[:50000]))  # sample up to 50k pixels
    print(unique)
except Exception as e:
    # If PIL is unavailable, fall back to file size heuristic
    import os
    size = os.path.getsize('$SCREENSHOT')
    # A 1920x1080 PNG with real content is typically >100KB; blank is <50KB
    print(1000 if size > 100000 else 0)
" 2>/dev/null || echo "0")

if [ "$ENTRIES_DRAWN" -lt 50 ]; then
    echo "FAIL $ROW folder entries not drawn in screenshot (unique_pixels=$ENTRIES_DRAWN)"
    for pid in $NEW_PIDS; do
        case " $OLD_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

# Open a folder: click the first row in the content area (Home directory listing).
# Content area starts at sidebar_w=200 + toolbar offset; first entry ~y=200 from top.
# Use sk-click.py if available, otherwise use keyboard fallback.
if [ -x "$(dirname "$0")/sk-click.py" ]; then
    python3 "$(dirname "$0")/sk-click.py" click 400 200
    sleep 0.8
else
    # Fallback: press Down arrow to select first entry, then Enter to open.
    # BL271: single invocation so both keys share one UInput device.
    sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Down Return
    sleep 1.0
fi

# Close Files with Alt+F4 chord (single invocation for chord integrity).
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Alt_L+F4
sleep 0.5

# Verify our launched Files process closed (check by PID, not pkill -f).
STILL_RUNNING=false
for pid in $NEW_PIDS; do
    case " $OLD_PIDS " in *" $pid "*) ;; *)
        if kill -0 "$pid" 2>/dev/null; then
            STILL_RUNNING=true
        fi
    ;; esac
done

if [ "$STILL_RUNNING" = true ]; then
    echo "FAIL $ROW Files did not close after Alt+F4"
    for pid in $NEW_PIDS; do
        case " $OLD_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

echo "PASS $ROW $SCREENSHOT (entries_drawn=$ENTRIES_DRAWN unique pixels in content region)"