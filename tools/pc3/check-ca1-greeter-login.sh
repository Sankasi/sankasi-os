#!/bin/bash
# CA1: log out, the greeter appears, log in with a password, a new session starts. ENDS THE GRAPHICAL SESSION
# (and logs back in), so it only runs with CA1_GREETER=1. Needs PC3_PASS (the test user's password) in the
# environment; never hard-coded. Run on the test machine as user sankasi (over ssh: the ssh session survives the logout).
# the test machine autologins, so the check first switches greetd to the greeter (tools/pc3/greeter-mode.sh: [initial_session]
# removed, original config backed up) and a trap puts the autologin config back however the check ends.
# Outputs exactly: PASS ca1-greeter-login <evidence> or FAIL ca1-greeter-login <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
if [ "${CA1_GREETER:-}" != "1" ]; then
    echo "FAIL ca1-greeter-login CA1_GREETER=1 is not set (this check logs the graphical session out)"
    exit 0
fi
if [ -z "${PC3_PASS:-}" ]; then
    echo "FAIL ca1-greeter-login PC3_PASS is not set"
    exit 0
fi
. "${SCRIPT_DIR}/greeter-mode.sh"
trap greeter_mode_restore EXIT
if ! greeter_mode_on; then
    echo "FAIL ca1-greeter-login could not switch greetd to the greeter (sudo -n or /etc/greetd/config.toml)"
    exit 0
fi
python3 -I "${SCRIPT_DIR}/check-ca1-greeter-login.py"
exit 0
