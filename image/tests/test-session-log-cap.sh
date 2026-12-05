#!/usr/bin/env bash
# The session log is capped: start-session.sh moves a log over SESSION_LOG_MAX_MB to session.log.1 at start. Runs the start-up part
# of the script's log block against a temporary HOME with a 1 MB cap.
set -euo pipefail
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
export HOME="$D" SESSION_LOG_MAX_MB=1
mkdir -p "$HOME/.local/state/sankasi"
L="$HOME/.local/state/sankasi/session.log"
head -c 3000000 /dev/zero | tr '\0' 'x' > "$L"
# the block between the markers, without the exec redirect and the watcher
awk '/^SESSION_LOG_MAX_MB=/,/^fi$/' "$(dirname "$0")/../start-session.sh" > "$D/block.sh"
SESSION_LOG="$L"; . "$D/block.sh"
[ -f "$L.1" ] && [ ! -e "$L" ] || { echo "FAIL the 3 MB log was not moved to session.log.1"; exit 1; }
[ "$(stat -c %s "$L.1")" -eq 3000000 ] || { echo "FAIL session.log.1 is not the old log"; exit 1; }
# under the cap it stays
echo small > "$L"; rm -f "$L.1"; . "$D/block.sh"
[ -f "$L" ] && [ ! -e "$L.1" ] || { echo "FAIL a small log was rotated"; exit 1; }
echo "PASS session log cap"
