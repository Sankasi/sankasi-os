#!/usr/bin/env bash
# pc3-dnd.sh (BL4240): Do Not Disturb off for the run of a notification check, put back on exit. Source it AFTER the script's EXIT trap is free (it sets one) and
# with EVIDENCE_DIR set. Why: the daemon keeps its own DND state (persisted; screen sharing, which every grim shot of the earlier checks is, switches it on) and
# follows desktop.json only when the value CHANGES and only while it handles a notification; with DND on it files the notification in the bell and shows no toast.
# So: desktop.json do_not_disturb false and its schedule off, flipped true then false with a probe notification after each, then wait (20 s) until the daemon's own
# log line for a probe says dnd=false. Prints what it found. Needs notify-send and python3.
DND_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
DND_DAEMON_LOG="$HOME/.local/state/sankasi/notifications.log"
DND_BACKUP="${EVIDENCE_DIR:-/tmp}/desktop.json.before"
_dnd_restore() {
    if [ -f "$DND_BACKUP" ]; then cp "$DND_BACKUP" "$DND_JSON"; elif [ -f "$DND_BACKUP.absent" ]; then rm -f "$DND_JSON"; fi
}
_dnd_set() {  # _dnd_set true|false
    python3 -I - "$DND_JSON" "$1" <<'EOFPYD'
import json, os, sys
p, v = sys.argv[1], sys.argv[2] == "true"
try:
    d = json.load(open(p))
except Exception:
    d = {}
d["do_not_disturb"] = v
sch = d.get("dnd_schedule") if isinstance(d.get("dnd_schedule"), dict) else {}
sch["enabled"] = False
d["dnd_schedule"] = sch
os.makedirs(os.path.dirname(p), exist_ok=True)
json.dump(d, open(p, "w"))
EOFPYD
}
pc3_dnd_off() {
    mkdir -p "$(dirname "$DND_BACKUP")"
    if [ -f "$DND_JSON" ]; then cp "$DND_JSON" "$DND_BACKUP"; else : > "$DND_BACKUP.absent"; fi
    trap _dnd_restore EXIT
    _dnd_set true;  notify-send -u low "BL360 probe" "dnd on"  >/dev/null 2>&1; sleep 1
    _dnd_set false; notify-send -u low "BL360 probe" "dnd off" >/dev/null 2>&1; sleep 1
    local i
    for i in $(seq 1 10); do
        tail -1 "$DND_DAEMON_LOG" 2>/dev/null | grep -q 'dnd=false' && break
        notify-send -u low "BL360 probe" "waiting for dnd=false" >/dev/null 2>&1
        sleep 2
    done
    echo "pc3-dnd: daemon DND before the test: $(tail -1 "$DND_DAEMON_LOG" 2>/dev/null | grep -o 'dnd=[a-z]*')"
}
