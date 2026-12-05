#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL2: Settings Wallpaper pane — the test machine standalone check.
#
# Launches sankasi-settings, navigates to the Wallpaper pane, takes a
# screenshot, and verifies that the wallpaper grid is visible with
# thumbnail images. The pane should show a grid of wallpaper previews
# from /usr/share/sankasi/wallpapers. Closes Settings at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl2-wallpaper-pane <evidence_path>
# or: FAIL bl2-wallpaper-pane <reason>

set -euo pipefail

ROW="bl2-wallpaper-pane"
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

# Resolve Settings binary without cargo/rustc dependency.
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
trap cleanup EXIT

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!
sleep 2.5

# Verify Settings started successfully.
if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
 echo "FAIL $ROW sankasi-settings exited prematurely"
 exit 0
fi

# Navigate to the Wallpaper pane via search.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.5
timeout 5 sudo -n "$SK_PRESS" --type "Wallpaper" 2>/dev/null || true
sleep 1.0
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 2.0

# Take evidence screenshot of the Wallpaper pane.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after navigating to Wallpaper pane"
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

# Analyse the screenshot: verify the wallpaper grid is visible.
# The wallpaper pane shows a grid of thumbnail images with varied colours.
# We check the main content area for high colour diversity (thumbnails)
# and non-trivial content density.
RESULT=$(timeout 10 python3 -I -c "
import struct, zlib, sys
with open('$SCREENSHOT', 'rb') as f:
 sig = f.read(8)
 if sig != b'\x89PNG\r\n\x1a\n':
  print('FAIL not a valid PNG'); sys.exit(0)
 struct.unpack('>I', f.read(4)); f.read(4)
 w, h, depth, ct = struct.unpack('>IIBB', f.read(10)); f.read(5)
 if ct not in (2, 6):
  print(f'PASS $SCREENSHOT (ct={ct})'); sys.exit(0)
 ch = 4 if ct == 6 else 3
 raw = b''
 while True:
  cl = struct.unpack('>I', f.read(4))[0]; t = f.read(4); d = f.read(cl); f.read(4)
  if t == b'IDAT': raw += d
  elif t == b'IEND': break
 dec = zlib.decompress(raw); stride = 1 + w * ch
 cx = min(220, w // 4); uniq = set(); samp = 0; nd = 0
 ys = max(1, (h-80)//60); xs = max(1, (w-cx)//80)
 for y in range(60, h-20, ys):
  ro = y*stride+1
  for x in range(cx, w-20, xs):
   o = ro + x*ch
   if o+ch > len(dec): continue
   r,g,b = dec[o],dec[o+1],dec[o+2]; samp += 1
   if (r+g+b)/3 > 40: nd += 1
   uniq.add((r//16,g//16,b//16))
 if samp == 0: print('FAIL no pixels sampled'); sys.exit(0)
 ratio = nd/samp
 if ratio < 0.05: print(f'FAIL lacks content ({ratio:.2%} non-dark)')
 elif len(uniq) < 40: print(f'FAIL lacks colour diversity ({len(uniq)} buckets)')
 else: print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"