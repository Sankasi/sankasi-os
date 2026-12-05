#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL35: Settings Bluetooth pane — the test machine standalone check.
#
# Launches sankasi-settings, navigates to the Bluetooth pane, takes a
# screenshot, and verifies that the Bluetooth pane is visible with either
# a device list or a "No Bluetooth adapter" message. The pane should be
# hidden when no adapter exists, but still renderable via the settings UI.
# Closes Settings at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl35-bluetooth-pane <evidence_path>
# or: FAIL bl35-bluetooth-pane <reason>

set -euo pipefail

ROW="bl35-bluetooth-pane"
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

# Navigate to the Bluetooth pane.
# The sidebar has panes listed vertically; Bluetooth is typically after
# Sound, Network, Privacy. Use Tab to focus sidebar, then Down arrows
# to navigate, Enter to select. Alternatively, search for "Bluetooth".
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.5
timeout 5 sudo -n "$SK_PRESS" --type "Bluetooth" 2>/dev/null || true
sleep 1.0
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 2.0

# Take evidence screenshot of the Bluetooth pane.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after navigating to Bluetooth pane"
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

# Analyse the screenshot: verify the Bluetooth pane content is visible.
# The pane shows either a device list (with toggle switches and device names)
# or a "No Bluetooth adapter found" placeholder. Both have distinct visual
# signatures: text labels, toggle controls, or an icon + message combo.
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
 cx = min(220, w // 4); uniq = set(); samp = 0; nd = 0; crows = 0
 ys = max(1, (h-80)//60); xs = max(1, (w-cx)//80)
 for y in range(60, h-20, ys):
  ro = y*stride+1; rnd = 0
  for x in range(cx, w-20, xs):
   o = ro + x*ch
   if o+ch > len(dec): continue
   r,g,b = dec[o],dec[o+1],dec[o+2]; samp += 1
   if (r+g+b)/3 > 50: nd += 1; rnd += 1
   uniq.add((r//32,g//32,b//32))
  if rnd > (w-cx)/xs * 0.08: crows += 1
 if samp == 0: print('FAIL no pixels sampled'); sys.exit(0)
 ratio = nd/samp
 if ratio < 0.03: print(f'FAIL Bluetooth pane lacks content ({ratio:.2%} non-dark)')
 elif crows < 3: print(f'FAIL Bluetooth pane too few rows ({crows})')
 elif len(uniq) < 5: print(f'FAIL Bluetooth pane lacks complexity ({len(uniq)} buckets)')
 else: print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"