#!/usr/bin/env bash
# SB1: The compositor builds on its own in this repo, with no `engine` or
# `platform/*` crate. Evidence needed: `cargo build --release` log.
#
# Clauses verified:
# 1. No `engine` crate exists in the workspace (no Cargo.toml under crates/engine/)
# 2. No `platform/*` crate exists in the workspace (no Cargo.toml under crates/platform/)
# 3. `cargo build --release -p sankasi-compositor` succeeds and produces a binary
#
# Per CHECK-RULES.md:
# - Input lock taken exactly once via pc3-input-lock.sh
# - No Ctrl+C presses
# - PASS only on observed behaviour (file exists, command exit code), not command sent
# - This is a build check, not a UI check; no inspect socket or screenshots needed

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

set -euo pipefail

ROW="SB1"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
BUILD_LOG="/tmp/sb1-cargo-build-release.log"

# ── Clause 1: no `engine` crate ──────────────────────────────────────────────
CLAUSE1_PASS=0
if [ ! -d "$REPO_ROOT/crates/engine" ] && [ ! -f "$REPO_ROOT/crates/engine/Cargo.toml" ]; then
    CLAUSE1_PASS=1
fi

# ── Clause 2: no `platform/*` crate ─────────────────────────────────────────
CLAUSE2_PASS=0
PLATFORM_COUNT=$(find "$REPO_ROOT/crates" -maxdepth 2 -path '*/platform/*/Cargo.toml' 2>/dev/null | wc -l)
if [ "$PLATFORM_COUNT" -eq 0 ]; then
    CLAUSE2_PASS=1
fi

# ── Clause 3: cargo build --release succeeds ─────────────────────────────────
CLAUSE3_PASS=0
EVIDENCE_LOG=""

# Only run the build if clauses 1 and 2 passed (no point building if arch is wrong)
if [ "$CLAUSE1_PASS" -eq 1 ] && [ "$CLAUSE2_PASS" -eq 1 ]; then
    # Run cargo build --release for the compositor package only
    cd "$REPO_ROOT"
    if timeout 600 cargo build --release -p sankasi-compositor >"$BUILD_LOG" 2>&1; then
        # Verify the binary was actually produced
        BINARY="$REPO_ROOT/target/release/sankasi-compositor"
        if [ -x "$BINARY" ]; then
            CLAUSE3_PASS=1
            EVIDENCE_LOG="$BUILD_LOG"
        fi
    fi
fi

# ── Result ────────────────────────────────────────────────────────────────────
if [ "$CLAUSE1_PASS" -eq 1 ] && [ "$CLAUSE2_PASS" -eq 1 ] && [ "$CLAUSE3_PASS" -eq 1 ]; then
    echo "PASS $ROW $EVIDENCE_LOG"
else
    REASONS=""
    [ "$CLAUSE1_PASS" -eq 0 ] && REASONS="engine crate still exists"
    [ "$CLAUSE2_PASS" -eq 0 ] && REASONS="${REASONS:+$REASONS; }platform/* crate(s) found ($PLATFORM_COUNT)"
    [ "$CLAUSE3_PASS" -eq 0 ] && REASONS="${REASONS:+$REASONS; }cargo build --release failed (log: $BUILD_LOG; tail: $(tail -3 "$BUILD_LOG" 2>/dev/null | tr '\n' ' '))"
    echo "FAIL $ROW $REASONS"
fi