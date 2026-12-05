#!/usr/bin/env bash
# Screenshot every Settings pane (the window, via grim) for the design pass: OUT_DIR/NN-<pane>.png. No input is sent: Settings is
# started on each pane with SANKASI_SETTINGS_PANEL=<sidebar label>. Run it in dark mode and again in light mode (theme_mode in
# desktop.json); a summary line says how many were taken.
# Usage: shot-settings-panes.sh OUT_DIR [pane label ...]    (default: every pane)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
test -f "${SCRIPT_DIR}/pc3-lib.sh" && . "${SCRIPT_DIR}/pc3-lib.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
OUT="${1:?usage: shot-settings-panes.sh OUT_DIR [pane ...]}"; shift
mkdir -p "$OUT"
PANES=("$@")
[ ${#PANES[@]} -gt 0 ] || PANES=("Display" "Network" "Bluetooth" "Sound" "Power" "Users" "Wallpaper" "Keyboard" "Appearance" "Mouse & Touchpad" "Privacy & Security" "Date & Time" "Notifications" "Default Apps" "Apps" "Startup" "Printers" "Accessibility" "About")
n=0; taken=0
for p in "${PANES[@]}"; do
  n=$((n+1)); slug=$(echo "$p" | tr 'A-Z &' 'a-z--' | tr -s '-')
  pkill -f sankasi-settings 2>/dev/null; sleep 0.6
  SANKASI_SETTINGS_PANEL="$p" nohup sankasi-settings >/dev/null 2>&1 &
  b=$(pc3_window_bounds settings 15) || { echo "no window for $p"; continue; }
  read -r bx by bw bh <<<"$b"
  sleep 4   # first draw: thumbnails and system queries
  if grim -g "$bx,$by ${bw}x${bh}" "$OUT/$(printf %02d $n)-$slug.png" 2>/dev/null; then taken=$((taken+1)); else echo "grim failed for $p"; fi
done
pkill -f sankasi-settings 2>/dev/null
echo "shot-settings-panes: $taken of ${#PANES[@]} panes in $OUT"
