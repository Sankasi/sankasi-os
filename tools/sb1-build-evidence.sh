#!/usr/bin/env bash
# tools/sb1-build-evidence.sh — SB1 + SB7 supply-chain evidence.
#
# Does a clean cargo build --release of the workspace, saves the log under
# evidence/, then runs cargo tree and fails if any forbidden crate appears:
#   sankasi-engine, code-*, ai-control, or any .cpkg/registry crate.
#
# Usage: tools/sb1-build-evidence.sh
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

EVIDENCE_DIR="$REPO_ROOT/evidence"
mkdir -p "$EVIDENCE_DIR"

TIMESTAMP="$(date -u +%Y%m%dT%H%M%SZ)"
LOG_FILE="$EVIDENCE_DIR/sb1-build-${TIMESTAMP}.log"

echo "==> SB1: clean release build of workspace"
echo "    Log: $LOG_FILE"

export PATH="$HOME/.cargo/bin:$PATH"

# Clean build to ensure reproducibility.
cargo clean 2>&1 | tee "$LOG_FILE"

# Release build; capture all output.
if ! cargo build --release --workspace 2>&1 | tee -a "$LOG_FILE"; then
    echo "FAIL: cargo build --release failed (see $LOG_FILE)" >&2
    exit 1
fi

echo "    Build succeeded."

echo ""
echo "==> SB7: checking cargo tree for forbidden crates..."

FORBIDDEN_PATTERNS=(
    "sankasi-engine"
    "code-"
    "ai-control"
    ".cpkg/registry"
)

TREE_OUTPUT="$(cargo tree --workspace 2>&1)"
FOUND=""

for pattern in "${FORBIDDEN_PATTERNS[@]}"; do
    matches="$(echo "$TREE_OUTPUT" | grep -i "$pattern" || true)"
    if [ -n "$matches" ]; then
        echo "FAIL: forbidden crate pattern '$pattern' found in cargo tree:" >&2
        echo "$matches" >&2
        FOUND="yes"
    fi
done

if [ -n "$FOUND" ]; then
    echo "" >&2
    echo "FAIL: SB7 supply-chain check failed — forbidden crates detected." >&2
    echo "      See cargo tree output above and build log at $LOG_FILE" >&2
    exit 1
fi

echo "    No forbidden crates found in cargo tree."
echo ""
echo "PASS: SB1 + SB7 evidence collected successfully."
echo "      Build log: $LOG_FILE"
exit 0