#!/bin/bash
# tools/pc5-soak.sh - BL9814: the owner reliability soak, one invocation per machine.
#
# Runs tools/pc5-soak.py against the session on THIS machine (PC5/the test laptop or the coordinator's box) and writes
# the result to design-review/<loop>-soak.txt (default loop name: pc5). Every line of the python harness is
# copied through; the last line says PASS / FAIL. Exit 0 only on a full pass.
#
# As a LOOP STAGE (after every PC5/the test laptop install): the install loop sources or calls this script as
#   tools/pc5-soak.sh [LOOP_NAME]
# and a FAIL or a SKIP of the checks the maintainers asked for files a P0 row in docs/backlog.md automatically
# (--file-p0, default on; set SOAK_NO_P0=1 to only report).
#
# Usage:
#   tools/pc5-soak.sh                 # soak pc5, results to design-review/pc5-soak.txt
#   tools/pc5-soak.sh pc4             # loop name pc4 -> design-review/pc4-soak.txt
#   SOAK_REPS=5 tools/pc5-soak.sh     # fewer repetitions (smoke)
set -euo pipefail

LOOP="${1:-pc5}"
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HARNESS="$REPO_ROOT/tools/pc5-soak.py"
REPS="${SOAK_REPS:-20}"
OUT="${SOAK_OUT:-$REPO_ROOT/design-review/$LOOP-soak.txt}"
JSON="${SOAK_JSON:-}"

if [ ! -f "$HARNESS" ]; then
    echo "FAIL soak: $HARNESS not found" | tee "$OUT"
    exit 1
fi

mkdir -p "$(dirname "$OUT")"
{
    echo "# BL9814 reliability soak - loop '$LOOP', $(date -u '+%Y-%m-%d %H:%M UTC'), host $(hostname)"
    echo "# build: $(dpkg-query -W -f='${Version}' sankasi-compositor 2>/dev/null || echo 'unknown (not a deb install)')"
} > "$OUT"

rc=0
python3 "$HARNESS" --reps "$REPS" ${JSON:+--json "$JSON"} --out "$REPO_ROOT/design-review/$LOOP-soak-logs" \
    2>&1 | tee -a "$OUT" || rc=${PIPESTATUS[0]}

# The file-a-P0-row hook: a FAIL, or a SKIP of a check the maintainers asked for (the clock, the 1 s window rule).
if [ "${SOAK_NO_P0:-0}" != 1 ] && [ "$LOOP" != "-" ]; then
    if grep -q "^FAIL\|SKIP.*bar clock\|SKIP.*not mapped within" "$OUT"; then
        "$REPO_ROOT/tools/file-soak-p0.sh" "$LOOP" "$OUT" || true
    fi
fi

if [ "$rc" -ne 0 ]; then
    echo "soak: FAIL (see $OUT)"
else
    echo "soak: PASS (see $OUT)"
fi
exit "$rc"
