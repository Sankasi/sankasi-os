#!/usr/bin/env bash
# BL9955 step 1: run this ON the test machine (test user, never PC5), from the checkout's tools/pc3 directory.
# Captures every app screen (tour-apps.sh) in Light and then Dark; tour-theme.py prefixes each pair.
# It never asserts PASS: it collects captures. Rows come from diffing light-X.png vs dark-X.png.
#
# Usage: bash capture-sweep.sh [OUT_DIR]   (default ~/bl9955-sweep)
set -euo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
OUT=${1:-$HOME/bl9955-sweep}
TT="$HERE/tour-theme.py"
TA="$HERE/tour-apps.sh"
ST="$HERE/screen-tour.sh"
[ -f "$TT" ] && [ -f "$TA" ] && [ -f "$ST" ] || { echo "FAIL: run from tools/pc3 (tour-theme.py / tour-apps.sh / screen-tour.sh)" >&2; exit 1; }
command -v grim >/dev/null || { echo "FAIL: grim not on PATH" >&2; exit 1; }
mkdir -p "$OUT"
trap 'python3 "$TT" restore >/dev/null 2>&1 || true' EXIT

for theme in light dark; do
  before=$(python3 "$TT" get)
  python3 "$TT" set "$theme" >/dev/null
  sleep 2
  after=$(python3 "$TT" get)
  [ "$after" = "$theme" ] || { echo "FAIL: compositor reports '$after' after set $theme (was '$before')" >&2; exit 1; }
  dir="$OUT/$theme"; mkdir -p "$dir"
  TOUR_APPS_DIR="$dir" bash "$TA"
  TOUR_HOME="$dir/shell-home" bash "$ST"   # screen-tour writes $TOUR_HOME/tour/NN-name.png (shell surfaces)
  mv "$dir/shell-home/tour" "$dir/shell" 2>/dev/null || true
  n=$(find "$dir" -name '*.png' | wc -l)
  python3 "$TT" prefix "$theme" "$dir" >/dev/null
  python3 "$TT" check "$dir"
  echo "$theme: $n captures in $dir (compositor theme: $after)"
done

echo "theme-ignoring surfaces (identical Light vs Dark):"
(cd "$OUT" && find light dark -name '*.png' | sed 's|^light/||; s|^dark/||' | sort -u) | while read -r rel; do
  l="$OUT/light/$rel"; d="$OUT/dark/$rel"
  [ -f "$l" ] && [ -f "$d" ] || { echo "  MISSING pair: $rel"; continue; }
  cmp -s "$l" "$d" && echo "  IDENTICAL $rel"
done
