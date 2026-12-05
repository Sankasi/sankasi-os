#!/usr/bin/env bash
# Terminal typing after Super+Space switches to DE (a1's bug: the first ~16 keys lost, the rest in the US layout). Holds the the test machine
# input lock. Adds "de" to the keyboard layouts, starts a Terminal, switches layout with Super+Space, presses the Y-position key
# (evdev KEY_Y: "y" in US, "z" in DE) 24 times and Enter, switches back to US, runs `history -a`, and reads ~/.bash_history:
# PASS when a line of exactly 24 `z` is there (none lost, DE characters, not US `y`). Restores desktop.json. One PASS/FAIL line.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SK_PRESS="${SK_PRESS:-/usr/local/bin/sk-press}"
DJ="$HOME/.config/sankasi/desktop.json"
EVID="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EVID"
SHOT="$EVID/terminal-layout-text.png"
BACKUP="$(cat "$DJ" 2>/dev/null)"
restore() { [ -n "$BACKUP" ] && printf '%s\n' "$BACKUP" > "$DJ"; pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null; pkill -f '^/usr/bin/sankasi-terminal' 2>/dev/null; true; }
trap restore EXIT
fail() { echo "FAIL terminal-layout-text $*"; exit 1; }
[ -n "$BACKUP" ] || fail "no desktop.json"
python3 -I - "$DJ" <<'PY'
import json, sys
p = sys.argv[1]
d = json.load(open(p))
ls = d.get("keyboard_layouts") or [d.get("keyboard_layout", "us")]
for l in ("us", "de"):
    if l not in ls:
        ls.append(l)
d["keyboard_layout"] = "us"
d["keyboard_layouts"] = ls
json.dump(d, open(p, "w"), indent=2)
PY
pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null; sleep 2
pkill -f '^/usr/bin/sankasi-terminal' 2>/dev/null; sleep 1
HIST="$HOME/.bash_history"
LOG="$HOME/.local/state/sankasi/terminal-debug.log"; mkdir -p "$(dirname "$LOG")"; : > "$LOG"
SANKASI_TERMINAL_DEBUG=1 nohup /usr/bin/sankasi-terminal >/dev/null 2>&1 &
sleep 5
M=$(wc -l < "$LOG")
sudo -n "$SK_PRESS" --settle 1 --hold 0.1 Super_L+space; sleep 2
M2=$(wc -l < "$LOG")
# 24 presses of the Y-position key in the DE layout, then Enter (the shell runs the line) and Ctrl+D (bash exits and writes its history)
ARGS=""; for i in $(seq 1 24); do ARGS="$ARGS KEY_Y"; done
sudo -n "$SK_PRESS" --settle 0.2 --hold 0.05 $ARGS; sleep 1
timeout 10 grim "$SHOT" 2>/dev/null
sudo -n "$SK_PRESS" --settle 0.5 --hold 0.1 Return; sleep 1.5
sudo -n "$SK_PRESS" --settle 0.5 --hold 0.1 --ctrl d; sleep 3
NEW=$(tail -n +$((M2+1)) "$LOG")
KEYS=$(printf '%s\n' "$NEW" | grep -c 'key code=21 pressed=true')
ZS=$(printf '%s\n' "$NEW" | grep -c 'text "z"')
YS=$(printf '%s\n' "$NEW" | grep -c 'text "y"')
IN_HIST=$(grep -cx 'zzzzzzzzzzzzzzzzzzzzzzzz' "$HIST" 2>/dev/null || echo 0)
[ "$KEYS" = 24 ] || fail "the terminal saw $KEYS of 24 key presses after the switch (keys lost); screenshot $SHOT"
[ "$ZS" = 24 ] && [ "$YS" = 0 ] || fail "layout text wrong: $ZS x z, $YS x y (want 24 z, 0 y) - still the US layout; screenshot $SHOT"
[ "$IN_HIST" -ge 1 ] || fail "24 DE z reached the terminal but the shell never ran a line of 24 z (~/.bash_history has none); screenshot $SHOT"
echo "PASS terminal-layout-text $SHOT (after Super+Space to DE: 24 of 24 presses seen, 24 x z (DE), 0 x y (US), the shell ran the 24-z line)"
