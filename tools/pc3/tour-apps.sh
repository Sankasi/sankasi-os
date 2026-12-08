#!/bin/bash
# BL4414: screenshots of EVERY first-party app for the 5/5 screen loop (the core tour, screen-tour.sh, covers only the desktop's own screens).
# Run on the test machine (sankasi session), also over ssh: XDG_RUNTIME_DIR / WAYLAND_DISPLAY / DBUS_SESSION_BUS_ADDRESS set below.
# Writes ~/tour-apps/<NN>-<app>.png, one full-screen grab per app (grim). --dry-run lists the apps it found (no machine touched).
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/1001}
export WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-wayland-0}
export DBUS_SESSION_BUS_ADDRESS=${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}
HERE=$(cd "$(dirname "$0")" && pwd)
T=${TOUR_APPS_DIR:-$HOME/tour-apps}

# Skipped: a crash dialog needs a crash; the installer would start an install session; notifications is a session service. Welcome runs once per machine (its done markers stay untouched), so its steps come from its own `--tour` renderer below. Camera is kept: with no device it shows its no-camera state.
skip() { case "$1" in sankasi-crash-dialog|sankasi-installer|sankasi-notifications|sankasi-welcome) return 0 ;; esac; return 1; }

# BL4456: the screens come from the fixed manifest (tools/pc3/tour-manifest.tsv): every run captures the same screens, so design scores each
# against its own history (tools/pc3/review-history.py). A state is "label=chord chord ..." (a chord is an sk-press key); entries ';'.
MANIFEST=${TOUR_MANIFEST:-$HERE/tour-manifest.tsv}
in_manifest() { awk -F'\t' -v a="$1" '!/^#/ && $2 == a { f = 1 } END { exit !f }' "$MANIFEST"; }
states() { awk -F'\t' -v a="$1" '!/^#/ && $2 == a && $3 != "-" && $4 != "" { printf "%s%s=%s", (n++ ? ";" : ""), $3, $4 }' "$MANIFEST"; }
SK_PRESS=${SK_PRESS:-/usr/local/bin/sk-press}
# Hash of the picture below the top bar (its clock ticks), so "unchanged" ignores it.
body_hash() { python3 -I -c 'import sys,hashlib
from PIL import Image
im=Image.open(sys.argv[1]).convert("RGB"); w,h=im.size
print(hashlib.md5(im.crop((0,40,w,h)).tobytes()).hexdigest())' "$1" 2>/dev/null || md5sum "$1" | cut -d' ' -f1; }
grab() { local o=$1 t; for t in 1 2 3 4 5; do timeout 10 grim "$o" 2>/dev/null && [ -s "$o" ] && return 0; sleep 0.5; done; return 1; }

# Every sankasi-*.desktop, in a stable order: installed first (what the machine actually ships), then the checkout's.
roster() {
  local d f
  for d in /usr/share/applications "$HOME/.local/share/applications" "$HERE"/../../apps/*; do
    [ -d "$d" ] || continue
    for f in "$d"/sankasi-*.desktop; do
      [ -f "$f" ] || continue
      local id exec_line
      id=$(basename "$f" .desktop)
      skip "$id" && continue
      # BL4456: only the manifest's apps (an app missing from it is reported, so adding it is a deliberate choice)
      if [ -f "$MANIFEST" ] && ! in_manifest "$id"; then echo "tour-apps: $id is not in $MANIFEST (add it to have it reviewed)" >&2; continue; fi
      exec_line=$(grep -m1 '^Exec=' "$f" | sed 's/^Exec=//; s/ %[fFuUdDnNikm]//g')
      [ -n "$exec_line" ] || continue
      printf '%s\t%s\n' "$id" "$exec_line"
    done
  done | awk -F'\t' '!seen[$1]++'
}

# BL4790: the shipped state-coverage verdict lives in bl4790-state-coverage-lib.sh.
. "$HERE/bl4790-state-coverage-lib.sh"

# BL4456: the fixed screen list of the apps tour
if [ "${1:-}" = "--dry-run" ]; then
  n=0
  while IFS=$'\t' read -r id exec_line; do n=$((n+1)); printf '%02d\t%s\t%s\n' "$n" "$id" "$exec_line"; done < <(roster)
  echo "$n apps"
  exit 0
fi

settle=${TOUR_APPS_SETTLE:-3}
. "$HERE/pc3-lib.sh" 2>/dev/null || true
. "$HERE/pc3-input-lock.sh" 2>/dev/null || true
mkdir -p "$T"

close_pid() { kill "$(cat /tmp/tour-apps.pid 2>/dev/null)" 2>/dev/null; rm -f /tmp/tour-apps.pid; }

i=0; fail=0
# BL4790: a state capture whose pixels below the top bar equal the default screen is kept as evidence
# but fails the tour, so a state that never established is a loud finding, not a second default frame.
unchanged=()
while IFS=$'\t' read -r id exec_line; do
  i=$((i+1))
  [ "$i" -gt "${TOUR_APPS_MAX:-999}" ] && break
  out="$T/$(printf '%02d' "$i")-$id.png"
  echo "[$i] $id ($exec_line)"
  env $exec_line >/dev/null 2>&1 & echo $! > /tmp/tour-apps.pid
  if command -v pc3_inspect_json >/dev/null 2>&1; then
    pc3_wait_until 20 pc3_inspect_json 2>/dev/null | grep -qi "$id" || true
  fi
  case "$id" in sankasi-welcome|sankasi-maps|sankasi-weather) sleep $((settle+5)) ;; *) sleep "$settle" ;; esac
  grab "$out"
  [ -s "$out" ] || { echo "tour-apps: no capture for $id" >&2; fail=1; }
  base=$(body_hash "$out")
  IFS=';' read -ra sts <<< "$(states "$id")"
  for st in "${sts[@]}"; do
    [ -n "$st" ] || continue
    label=${st%%=*}; keys=${st#*=}
    for k in $keys; do "$SK_PRESS" "$k" >/dev/null 2>&1; sleep 0.4; done
    sleep 1.5
    so="${out%.png}-$label.png"
    # BL4456: an unchanged state is kept (the list is fixed; a state that does nothing is a finding for the review, not a missing screen)
    if grab "$so"; then
      if [ "$(body_hash "$so")" != "$base" ]; then echo "    state $label"; else echo "    state $label: unchanged from the default screen (kept as evidence, failing the tour)"; unchanged+=("$id $label"); fi
    else
      echo "    state $label: no capture" >&2; unchanged+=("$id $label (no capture)")
    fi
    "$SK_PRESS" Escape >/dev/null 2>&1; sleep 0.5
  done
  close_pid
  case "$id" in sankasi-*) pkill -x "${id#sankasi-}" 2>/dev/null ;; esac
  sleep 1
done < <(roster)

# BL4790: list every state that never established; the next tour must recapture them for real.
if ! bl4790_state_fail "${unchanged[@]}"; then fail=1; fi

# Welcome: one picture per step from its headless --tour renderer (it never touches the done markers).
if command -v sankasi-welcome >/dev/null 2>&1; then
  w=$(mktemp -d); sankasi-welcome --tour "$w" 1920x1080 >/dev/null 2>&1
  for f in "$w"/*.png; do [ -f "$f" ] && cp "$f" "$T/$(printf '%02d' $((i+1)))-sankasi-welcome-$(basename "$f")"; done
  rm -rf "$w"
fi

# BL4456: which manifest screens this run has (the review history reports the others as not scored)
if [ -f "$MANIFEST" ]; then
  : > "$T/manifest-coverage.txt"
  awk -F'\t' '!/^#/ && NF >= 2 { print $1 }' "$MANIFEST" | while read -r key; do
    if ls "$T"/[0-9][0-9]-"$key".png >/dev/null 2>&1; then echo "ok	$key" >> "$T/manifest-coverage.txt"; else echo "missing	$key" >> "$T/manifest-coverage.txt"; echo "tour-apps: manifest screen $key not captured" >&2; fi
  done
fi
n=$(ls "$T"/*.png 2>/dev/null | wc -l)
echo "tour-apps: $n pngs in $T"
[ "$n" -ge 20 ] || { echo "tour-apps: only $n captures (need >= 20)" >&2; fail=1; }
[ "$fail" = 0 ] || exit 1
