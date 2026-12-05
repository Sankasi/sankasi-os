#!/usr/bin/env bash
# BL1630: GPU composition budget gate (docs/design/fluid.md section 19).
#
# Runs the gpu_budget bench: 4K with 20 opaque surfaces (budget 2 ms GPU), 4K with 8 glass surfaces (3 ms) and one half-resolution
# downsample blur (0.4 ms), GPU timer queries through the live render path, median of 200 frames, fail when over budget by more than
# 10 %. On a host without a real GPU the cases print NOT MEASURED and the gate passes; set SANKASI_GPU_BENCH_STRICT=1 on the build host
# that has one, so a missing GPU is a failure there.
#
# Usage: tools/ci/check-gpu-budget.sh
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/../.."
echo "=== BL1630 GPU composition budget gate ==="
exec cargo bench -p sankasi-compositor --bench gpu_budget
