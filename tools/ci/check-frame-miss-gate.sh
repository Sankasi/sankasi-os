#!/usr/bin/env bash
# BL1632: sustained frame misses are a build failure (docs/design/fluid.md section 19).
#
# Builds the release frame-miss-gate and runs the 60 s scripted headless session (open the launcher, drag a window, switch workspace)
# at 60 Hz and at 144 Hz, each with the frame budget derived from its own refresh rate (16.67 ms and 6.94 ms). Fails (exit 1) when
# FrameMissed exceeds 1 % of the presented frames at either rate.
#
# Usage: tools/ci/check-frame-miss-gate.sh [SECONDS]      (default 60)
# Intended to be called from the PR check pipeline.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
SECONDS_RUN="${1:-60}"

cd "$REPO_ROOT"
echo "=== BL1632 frame-miss gate (${SECONDS_RUN} s per rate) ==="
cargo build -q -p sankasi-compositor --release --bin frame-miss-gate

status=0
for hz in 60 144; do
    echo "--- ${hz} Hz ---"
    ./target/release/frame-miss-gate --hz "$hz" --seconds "$SECONDS_RUN" || status=1
done
exit $status
