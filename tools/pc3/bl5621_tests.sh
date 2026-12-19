#!/bin/bash
# BL5621 (defect/40-motion-window-open-caption, review 2026-12-18-0247, screen 40 item 26 1/5: "This provides no
# product transition to assess. It establishes a failed launch attempt in the test record, without establishing its
# cause."). The tour's open step shipped a strip that only said the launch failed. It now records what the launched
# process said (its output, its exit status and how long it lived) and what the compositor's report says about the
# windows up now, and names the cause on the strip.
#
# 1. the step in screen-tour.sh records the launch and names the cause on every failure it ships;
# 2. the report reader (tour-open-probe.py windows) against a fake inspect socket;
# 3. the cause sentence itself, end to end: the step's own function, against fake logs and fake reports.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TOUR="$HERE/screen-tour.sh"
PROBE="$HERE/tour-open-probe.py"
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }
has() { grep -qF -- "$2" <<< "$1"; }

op=$(awk '/^        open\)$/{p=1} p{print} p&&/kill .*cat .*tmp\/t1. 2>\/dev\/null ;;/{exit}' "$TOUR")
[ -n "$op" ] || { nope "the open branch of the motion-window step could not be read from screen-tour.sh"; exit 1; }

# 1. the step
if has "$op" '>"$T/.bl5621-ref.log" 2>&1' && has "$op" "printf 'exit=%s at %s ms" && has "$op" '>"$T/.bl5621-open.log" 2>&1'; then
  ok "both launches record what the process says, with its exit status and how long it lived"
else
  nope "the launch leaves no record: a failure cannot say why"
fi
if has "$op" 'bl5621_cause' && has "$op" 'tour-open-probe.py" windows' && has "$op" 'Cause: $cause'; then
  ok "a failure names its cause, read from the process and the compositor's report"
else
  nope "a failure still states the fact without the cause"
fi
n_cause=$(grep -c 'Cause: \$cause' <<< "$op")
if [ "$n_cause" -ge 3 ]; then
  ok "every failure the step ships carries the cause ($n_cause of them)"
else
  nope "only $n_cause failure captions carry a cause"
fi
if has "$op" '$T/.bl5621-ref.log" "$T/.bl5621-open.log'; then
  ok "the launch records are scratch: they are removed with the step's other frames"
else
  nope "the step leaves its launch records beside the captures"
fi

# the cause builder, as it stands in the tour
fn=$(awk '/^          bl5621_cause\(\) \{$/{p=1} p{print} p&&/^          \}$/{exit}' "$TOUR")
[ -n "$fn" ] || { nope "the cause builder could not be read from screen-tour.sh"; exit 1; }

# 2 + 3. a fake compositor serving one report at a time, on the runtime dir the probe reads
D=$(mktemp -d "${TMPDIR:-/tmp}/bl5621.XXXXXX")
mkdir -p "$D/run/sankasi"
cat > "$D/fake-sock.py" <<'FAKE'
import json, socket, sys
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); srv.bind(sys.argv[1]); srv.listen(8)
while True:
    c, _ = srv.accept()
    try:
        c.recv(65536)
        c.sendall(json.dumps(json.load(open(sys.argv[2]))).encode())
    except OSError:
        pass
    c.close()
FAKE
python3 -I - "$D" <<'FIX' || { nope "the fake reports could not be written"; exit 1; }
import json, sys
d = sys.argv[1]
def win(i, app, title, kind="window"):
    return {"id": i, "app_id": app, "title": title, "kind": kind, "bounds": {"x": 0, "y": 0, "w": 1280, "h": 720}}
json.dump({"windows": [win(41, "sankasi-files", "Files"), win(7, "sankasi-launcher", "Launcher"),
                       win(9, "sankasi-launcher", "grid", "popup")], "motion": {}},
          open(d + "/files.json", "w"))
json.dump({"windows": [win(7, "sankasi-launcher", "Launcher")], "motion": {}}, open(d + "/other.json", "w"))
json.dump({"windows": [], "motion": {}}, open(d + "/none.json", "w"))
FIX
SOCK="$D/run/sankasi/compositor.sock"
FAKE_PID=
serve() { # serve <report>: the fake compositor on the socket the probe reads
  kill $FAKE_PID 2>/dev/null; wait $FAKE_PID 2>/dev/null; rm -f "$SOCK"
  python3 -I "$D/fake-sock.py" "$SOCK" "$1" >/dev/null 2>&1 & FAKE_PID=$!
  sleep 0.4
}
stop_fake() { kill $FAKE_PID 2>/dev/null; wait $FAKE_PID 2>/dev/null; FAKE_PID=; rm -f "$SOCK"; }
trap 'stop_fake; rm -rf "$D"' EXIT

# the report reader, against the fake
serve "$D/files.json"
out=$(XDG_RUNTIME_DIR="$D/run" python3 -I "$PROBE" windows 2>/dev/null)
if [ "${out%%$'\n'*}" = "windows 2 files 1" ] && grep -q '^id=41 app_id=sankasi-files' <<< "$out"; then
  ok "the report reader lists the application windows up now (a popup is not one) and counts the app's own ($out)"
else
  nope "the report reader does not name the windows ($out)"
fi
serve "$D/other.json"
out=$(XDG_RUNTIME_DIR="$D/run" python3 -I "$PROBE" windows 2>/dev/null)
[ "${out%%$'\n'*}" = "windows 1 files 0" ] && ok "a report with another app's window counts no Files window" \
  || nope "a report with another app's window is read as Files ($out)"
serve "$D/none.json"
out=$(XDG_RUNTIME_DIR="$D/run" python3 -I "$PROBE" windows 2>/dev/null)
[ "${out%%$'\n'*}" = "windows 0 files 0" ] && ok "an empty report is 'windows 0 files 0'" \
  || nope "an empty report is not read as empty ($out)"
stop_fake
if out=$(XDG_RUNTIME_DIR="$D/run" python3 -I "$PROBE" windows 2>/dev/null) && [ "${out%% *}" = no-report ]; then
  ok "a host with no inspect socket says so, and does not pass"
else
  [ "${out%% *}" = no-report ] && ok "a host with no inspect socket says so, and does not pass" \
    || nope "a missing report is not named ($out)"
fi

# the cause sentence: the step's own function, against fake logs
HERE="$HERE"
eval "$(printf '%s\n' "$fn" | sed 's/^          //')" || { nope "the cause builder could not be loaded"; exit 1; }
T="$D"
cause_of() { # cause_of <log-body> <report>
  printf '%s\n' "$1" > "$D/log"
  if [ -n "$2" ]; then serve "$D/$2"; else stop_fake; fi
  XDG_RUNTIME_DIR="$D/run" bl5621_cause "$D/log" "$(( $(date +%s%3N) - 400 ))"
}
c=$(cause_of "panicked at src/main.rs:12
cannot open the home directory" "none.json")
if has "$c" 'never mapped one' && has "$c" 'Its own words: panicked at src/main.rs:12'; then
  ok "an app that died without mapping a window: the cause names the mapping and quotes the app"
else
  nope "a launch that never mapped is not explained ($c)"
fi
c=$(cause_of "exit=1 at 380 ms" "none.json")
if has "$c" 'exit status 1' && has "$c" 'ended 380 ms after the launch'; then
  ok "a launch that exited: the cause gives the exit status and how long the process lived"
else
  nope "an exited launch is not explained ($c)"
fi
c=$(cause_of "exit=0 at 120 ms" "other.json")
if has "$c" 'none of them Files' && has "$c" 'exit status 0'; then
  ok "a launch whose window never reached the report, beside other windows, says so"
else
  nope "a launch beside other windows is not explained ($c)"
fi
c=$(cause_of "" "files.json")
if has "$c" 'still running' && has "$c" 'mapped somewhere this grab cannot see'; then
  ok "a process still running whose window is in the report: the grab missed it, the launch did not fail"
else
  nope "a window the report lists is not told apart from a failed launch ($c)"
fi
c=$(cause_of "" "")
if has "$c" 'could not be read' && has "$c" 'still running'; then
  ok "a host with no inspect report: the cause says what could and could not be checked"
else
  nope "a host with no report is not handled ($c)"
fi
# no log at all: the builder must not fail or print nothing
if c=$(XDG_RUNTIME_DIR="$D/run" bl5621_cause "$D/no-such-log" "$(( $(date +%s%3N) - 100 ))" 2>/dev/null) && [ -n "$c" ]; then
  ok "a missing launch record still yields a cause ($c)"
else
  nope "a missing launch record breaks the cause builder"
fi

# the strip: a failure caption carrying the cause renders
D2=$(mktemp -d "${TMPDIR:-/tmp}/bl5621s.XXXXXX")
trap 'stop_fake; rm -rf "$D" "$D2"' EXIT
TEXT="No open capture shipped: launch failed - the Files window never came up (the settled reference showed no window over the desktop). Cause: the Files process ended 380 ms after the launch with exit status 1. The report lists no application window at all: the launch never mapped one. Its own words: panicked at src/main.rs:12."
if python3 -I "$PROBE" strip "$D2/40-motion-window-open.caption.png" "$TEXT" >/dev/null 2>&1 && [ -s "$D2/40-motion-window-open.caption.png" ]; then
  ok "the failure strip with its cause renders beside the capture"
else
  nope "the failure strip with its cause does not render"
fi

echo ""
echo "Results: $pass passed, $fail failed"
[ "$fail" = 0 ] || exit 1