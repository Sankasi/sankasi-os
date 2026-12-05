#!/usr/bin/env bash
# Headless GUI replay only: no device/network/disk changes. Run by coordinator.
set -euo pipefail
SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then . "$SCRIPT_DIR/pc3-input-lock.sh"; fi
EVIDENCE_ROOT=${XDG_STATE_HOME:-$HOME/.local/state}/sankasi/evidence
mkdir -p "$EVIDENCE_ROOT"
EVIDENCE=$(mktemp -d "$EVIDENCE_ROOT/BL1217-network.XXXXXX")
trap 'echo "FAIL BL1217 headless-network-replay $EVIDENCE"' ERR
command -v sankasi-installer >/dev/null
# --tour paints demo data directly, opens no window, and invokes no nmcli.
timeout 60 sankasi-installer --tour "$EVIDENCE" 1280x800 >"$EVIDENCE/tour.log" 2>&1
python3 "$SCRIPT_DIR/installer-network.py" "$EVIDENCE"
echo "PASS BL1217 $EVIDENCE (headless preview; physical network confirmation covered by backend tests)"
