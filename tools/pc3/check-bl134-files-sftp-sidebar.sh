#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL134: Files SFTP locations (sshfs) in sidebar — the test machine standalone check.
#
# Launches sankasi-files, takes a screenshot, and verifies the sidebar
# contains an SFTP/Network location entry by checking for non-background
# content in the sidebar region below the local places section. The actual
# sshfs connect/browse/unmount functionality is tested via headless tests
# with a local sshd; this check confirms the sidebar UI element exists.
# Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl134-files-sftp-sidebar <evidence_path> or FAIL bl134-files-sftp-sidebar <reason>

set -euo pipefail

ROW="bl134-files-sftp-sidebar"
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

cleanup() {
 kill "$FILES_PID" 2>/dev/null || true
 wait "$FILES_PID" 2>/dev/null || true
}

# Launch Files.
"$FILES_BIN" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
 echo "FAIL $ROW Files did not start"
 exit 0
fi

# Take screenshot of the Files window showing the sidebar.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured"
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

# Analyse the screenshot: verify the sidebar contains a network/SFTP section.
# The sidebar has local places (Home, Desktop, etc.) at top, then a Network
# or Remote section below with SFTP entries. We check the lower portion of
# the sidebar strip for non-background content indicating additional entries
# beyond the standard local places.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

titlebar_h = 28
sidebar_w = 200
statusbar_h = 28

# Sidebar region: left strip below titlebar, above status bar.
sidebar_pixels = []
for y in range(titlebar_h, h - statusbar_h):
 for x in range(0, min(sidebar_w, w)):
  idx = y * w + x
  if idx < len(pixels):
   sidebar_pixels.append(pixels[idx])

if not sidebar_pixels:
 print('FAIL no sidebar pixels to analyse')
 sys.exit(0)

# Split sidebar into upper half (local places) and lower half (network/SFTP).
mid_y = (h - titlebar_h - statusbar_h) // 2
lower_sidebar = []
for y in range(titlebar_h + mid_y, h - statusbar_h):
 for x in range(0, min(sidebar_w, w)):
  idx = y * w + x
  if idx < len(pixels):
   lower_sidebar.append(pixels[idx])

upper_sidebar = []
for y in range(titlebar_h, titlebar_h + mid_y):
 for x in range(0, min(sidebar_w, w)):
  idx = y * w + x
  if idx < len(pixels):
   upper_sidebar.append(pixels[idx])

def non_dark_ratio(px_list, threshold=40):
 if not px_list:
  return 0
  count = sum(1 for r, g, b, *_a in px_list if (r + g + b) / 3 > threshold)
  return count / len(px_list)

upper_ratio = non_dark_ratio(upper_sidebar)
lower_ratio = non_dark_ratio(lower_sidebar)

# Both halves should have content. The lower half having content indicates
# network/SFTP entries exist below the standard local places.
if upper_ratio < 0.03:
 print(f'FAIL sidebar upper section empty ({upper_ratio:.2%} non-dark)')
elif lower_ratio < 0.02:
 print(f'FAIL sidebar lower section empty — no SFTP/network entries visible ({lower_ratio:.2%} non-dark)')
else:
 # Check for distinct colour buckets in lower section indicating icons/text.
 unique_lower = len(set(
 (r // 32, g // 32, b // 32)
 for r, g, b, *_a in lower_sidebar
 if (r + g + b) / 3 > 30
 ))
 if unique_lower < 3:
  print(f'FAIL sidebar lower section lacks visual complexity ({unique_lower} colour buckets)')
 else:
  print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"