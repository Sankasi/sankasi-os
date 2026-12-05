#!/bin/sh
# BL2095: QEMU fixture only — collects faillock session test results.
# Waits for the session driver to finish, then prints the verdict and
# supporting evidence for the coordinator to read.
set -eu

export SYSTEMD_PAGER=cat SYSTEMD_COLORS=0 TERM=dumb
RESULT="/home/bl2095/bl2095-results.txt"
LOG="/home/bl2095/.local/state/sankasi/session.log"

echo "BL2095_REPORT_BEGIN"

# Wait for the session driver to write its results (up to 5 minutes).
n=0
while [ ! -f "$RESULT" ]; do
    n=$((n + 1))
    [ "$n" -lt 3000 ] || { echo "FAIL: session driver never wrote results"; break; }
    sleep 0.1
done

if [ -f "$RESULT" ]; then
    cat "$RESULT"
fi

# Also dump relevant PAM/faillock state for debugging.
echo ""
echo "=== PAM faillock config ==="
cat /etc/security/faillock.conf 2>/dev/null || echo "(no faillock.conf)"
echo ""
echo "=== pam_faillock in common-auth ==="
grep -n 'pam_faillock' /etc/pam.d/common-auth 2>/dev/null || echo "(not found)"
echo ""
echo "=== faillock tally for bl2095 ==="
faillock --user bl2095 2>/dev/null || echo "(faillock command not available or no tally)"
echo ""
echo "=== greetd service status ==="
systemctl show greetd.service -p LoadState -p ActiveState -p SubState --value 2>/dev/null | tr '\n' ' ' || true
echo ""
echo "=== session log tail ==="
tail -50 "$LOG" 2>/dev/null || echo "(no session log)"

echo "BL2095_REPORT_END"
exec sleep infinity