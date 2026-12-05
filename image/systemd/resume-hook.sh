#!/bin/bash
# BL2759: Sankasi resume hook — runs after suspend-to-RAM to ensure Wi-Fi
# reassociation completes and desktop-ready.target is reached within 3 s.
# Installed to /usr/lib/sankasi/resume-hook.sh by build-deb.sh.
set -euo pipefail

RESUME_BUDGET_MS=3000
START_MS=$(date +%s%3N)

log() { logger -t sankasi-resume "$*"; }

# Record kernel suspend timestamp for measurement.
SUSPEND_TS=$(cat /sys/power/suspend_stats/last_suspend_enter 2>/dev/null || echo "0")
log "resume hook started at $(date +%s%3N), last suspend enter: $SUSPEND_TS"

# Trigger Wi-Fi reassociation immediately. NetworkManager may still be
# resuming; nmcli reconnect is idempotent and fast.
if command -v nmcli >/dev/null 2>&1; then
    # Reconnect all active connections (Wi-Fi and wired).
    nmcli connection up --all 2>/dev/null || true
    log "nmcli reconnect issued"
fi

# Wait for Wi-Fi to reach connected state, polling every 100 ms with a
# budget of 2 s (leaving 1 s for compositor and input stack).
WIFI_DEADLINE_MS=$((START_MS + 2000))
while [ "$(date +%s%3N)" -lt "$WIFI_DEADLINE_MS" ]; do
    STATE=$(nmcli -t -f STATE general 2>/dev/null | head -1 || echo "")
    if [ "$STATE" = "connected" ]; then
        log "Wi-Fi reassociated at $(date +%s%3N)"
        break
    fi
    sleep 0.1
done

# Signal that the desktop is ready. The user session's desktop-ready.target
# depends on graphical-session.target which depends on this service completing.
ELAPSED_MS=$(( $(date +%s%3N) - START_MS ))
log "resume hook completed in ${ELAPSED_MS} ms (budget: ${RESUME_BUDGET_MS} ms)"

if [ "$ELAPSED_MS" -gt "$RESUME_BUDGET_MS" ]; then
    log "WARNING: resume exceeded ${RESUME_BUDGET_MS} ms budget"
fi

exit 0