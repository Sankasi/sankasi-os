#!/usr/bin/env bash
export PC3_KEEP_LOCK=1
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Lock screen error shake: lock the session, type a wrong password and press Enter; the compositor logs
# `lock: field shake started` (the field's shake begins on the controller's failure feedback) and the inspect report's
# session_lock.message shows the PAM error. Always unlocks again. Outputs PASS/FAIL ROW.
ROW="lock-shake"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LOG="$HOME/.local/state/sankasi/session.log"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
SK_PRESS=/usr/local/bin/sk-press
SID=$(loginctl list-sessions --no-legend | awk -v u="$(id -un)" '$3==u {print $1; exit}')
unlock() { loginctl unlock-session "${SID:-}" 2>/dev/null || true; }
trap unlock EXIT
[ -S "$SOCK" ] && [ -f "$LOG" ] || { echo "FAIL $ROW inspect socket or session log missing"; exit 0; }
BEFORE=$(tail -c 5000000 "$LOG" | grep -c "lock: field shake started")
loginctl lock-session "${SID:-}"; sleep 2
sudo -n $SK_PRESS --settle 0.1 w r o n g p w Return
MSG=""
for i in $(seq 1 25); do
  MSG=$(python3 -I - "$SOCK" <<'PY'
import socket, json, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
l = json.loads(d).get("session_lock", {})
print(l.get("message", "") if l.get("locked") else "NOT_LOCKED")
PY
  ) || true
  [ -n "$MSG" ] && break
  sleep 0.4
done
sleep 0.5
AFTER=$(tail -c 5000000 "$LOG" | grep -c "lock: field shake started")
echo "message=$MSG shake_log_before=$BEFORE after=$AFTER" > "$EV/$ROW-$T.txt"
[ "$MSG" = "NOT_LOCKED" ] && { echo "FAIL $ROW the session was not locked"; exit 0; }
[ -n "$MSG" ] || { echo "FAIL $ROW no error message after a wrong password"; exit 0; }
[ "$AFTER" -gt "$BEFORE" ] && echo "PASS $ROW $EV/$ROW-$T.txt (message: $MSG)" || echo "FAIL $ROW error shown ($MSG) but no 'lock: field shake started' in the session log"
