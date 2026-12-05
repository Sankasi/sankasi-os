#!/usr/bin/env bash
# BL449: standalone real-process first-content check, no desktop or CI required.
# Build apps + app-startup-bench beforehand; this command never invokes Cargo.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
BIN_DIR="${SANKASI_BIN_DIR:-$REPO_ROOT/target/release}"
BENCH="${SANKASI_STARTUP_BENCH:-$BIN_DIR/app-startup-bench}"
EVIDENCE="${BL449_EVIDENCE:-${XDG_STATE_HOME:-$HOME/.local/state}/sankasi/evidence/bl449-$(date +%Y%m%d-%H%M%S)-$$}"
if [ ! -x "$BENCH" ]; then
    echo "FAIL BL449 benchmark binary not executable: $BENCH" >&2
    exit 1
fi
exec "$BENCH" "$BIN_DIR" "$EVIDENCE" "${BL449_ITERATIONS:-5}"
