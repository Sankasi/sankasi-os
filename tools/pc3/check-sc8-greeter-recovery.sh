#!/usr/bin/env bash
# SC8: if the compositor crashes repeatedly, the session recovers to the GREETER, not a black screen.
# Sends SIGABRT to the user's compositor three times (image/start-session.sh respawns it up to MAX_CRASHES=3 within 60 s and
# then exits so greetd starts the greeter), asserts the respawn log lines, the end of the session, the greeter (process,
# greetd state, screenshot that is not a black screen) and then LOGS BACK IN through the greeter with PC3_PASS so the test machine is left in
# a working session: greetd is restarted (`sudo -n systemctl restart greetd`), which runs the autologin [initial_session] again;
# without an [initial_session] the password PC3_PASS is typed into the greeter instead. The greetd config is never changed.
# ENDS THE GRAPHICAL SESSION, so it only runs with SC8_GREETER=1 (PC3_PASS only if the test machine has no autologin; never printed).
# Run on the test machine as user sankasi over ssh (the ssh session survives), through the input lock, NOT in the first 10 minutes after a deploy reboot.
# Outputs exactly: PASS sc8-greeter-recovery <evidence> or FAIL sc8-greeter-recovery <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
if [ "${SC8_GREETER:-}" != "1" ]; then
    echo "FAIL sc8-greeter-recovery SC8_GREETER=1 is not set (this check crashes the compositor and ends the graphical session)"
    exit 0
fi
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
exec python3 -I "${SCRIPT_DIR}/check-sc8-greeter-recovery.py"
