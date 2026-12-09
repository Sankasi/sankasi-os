#!/bin/bash
# BL4941 (P0, the test laptop flicker): after a greetd login, EXACTLY ONE sankasi-compositor must be
# running on the seat. The greeter session wrapper (sankasi-greeter-session) used to leave
# its compositor behind as an orphan (PPID 1) when greetd tore the wrapper down; two
# compositors fight over DRM master and the display flickers. Also asserts the one
# compositor is the user's (not _greetd's) and stays alone.
#
# ENDS THE GRAPHICAL SESSION (it logs out and back in through the greeter, like ca1), so it
# only runs with BL4941_GREETER=1. Needs PC3_PASS (the test user's password; never printed).
# Run on the test machine as user sankasi over ssh (the ssh session survives the logout). Reuses the CA1
# login machinery (check-ca1-greeter-login.py drives the greeter keyboard) to get through
# the greeter, then counts compositors for a settle window.
# Outputs exactly: PASS bl4941-compositor-count <evidence> or FAIL bl4941-compositor-count <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
if [ "${BL4941_GREETER:-}" != "1" ]; then
    echo "FAIL bl4941-compositor-count BL4941_GREETER=1 is not set (this check logs the graphical session out)"
    exit 0
fi
if [ -z "${PC3_PASS:-}" ]; then
    echo "FAIL bl4941-compositor-count PC3_PASS is not set"
    exit 0
fi
. "${SCRIPT_DIR}/greeter-mode.sh"
trap greeter_mode_restore EXIT
if ! greeter_mode_on; then
    echo "FAIL bl4941-compositor-count could not switch greetd to the greeter (sudo -n or /etc/greetd/config.toml)"
    exit 0
fi
python3 -I "${SCRIPT_DIR}/check-bl4941-compositor-count.py"
exit 0
