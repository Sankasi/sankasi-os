#!/usr/bin/env bash
# TM2/TM10: the bottom status strip shows context, shell, size and the last command's exit status and duration
# (shell integration, OSC 133). Real keys: `false` then `true`, the debug log must record exit=1 then exit=0, and
# the strip's bottom rows must change between a screenshot before and after (the exit text is drawn there).
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm2-status-strip"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
tm_launch
# stage 1: the shell started with the integration script; stage 2: the typed keys arrived; stage 3: OSC 133 came
# back from the shell; stage 4: the exit status was recorded. Each failing stage has its own message.
tm_wait_log "shell start: .*terminal-integration.bash" 5 || tm_fail "the shell was not started with the integration script (rcfile)"
tm_run "false"
tm_wait_log "key code=28 pressed=true" 5 || tm_fail "the Return key never reached the terminal"
tm_wait_log "osc133 .*C" 8 || tm_fail "the shell sent no OSC 133 command-start mark (integration not active in bash)"
tm_wait_log "command done exit=1" 8 || tm_fail "no 'command done exit=1' in $TM_LOG after running false"
S1=$(tm_screenshot); [ -n "$S1" ] || tm_fail "no screenshot"
tm_run "true"
tm_wait_log "command done exit=0" 8 || tm_fail "no 'command done exit=0' after running true"
S2=$(tm_screenshot); [ -n "$S2" ] || tm_fail "no second screenshot"
# the strip is the bottom 22 logical px of the terminal window; its text colour changes from danger to ok
RES=$(python3 -I - "$S1" "$S2" <<'PY'
import sys
from PIL import Image
a, b = Image.open(sys.argv[1]).convert("RGB"), Image.open(sys.argv[2]).convert("RGB")
w, h = a.size
# the terminal window is maximized under the 28 px bar: its strip is just above the bottom of the output
box = (w // 2, h - 80, w, h)
ca, cb = a.crop(box), b.crop(box)
diff = sum(1 for p, q in zip(ca.getdata(), cb.getdata()) if sum(abs(x - y) for x, y in zip(p, q)) > 60)
print(diff)
PY
)
[ "${RES:-0}" -gt 20 ] || tm_fail "status strip region did not change between exit 1 and exit 0 ($RES pixels)"
echo "PASS $ROW $S2"
