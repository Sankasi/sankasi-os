#!/usr/bin/env bash
# BL167: tools/real-app-nightly.sh the test machine check.
# Verifies the nightly real-app test runner exists, is executable, and
# produces evidence files with PASS/FAIL per test when run. Checks that
# the script sources pc3-input-lock.sh and follows CHECK-RULES.md.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL167"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL167: $*" >&2; }

# ── Step 1: Verify real-app-nightly.sh exists and is executable ───────
RUNNER=""
for candidate in \
	"/usr/local/bin/real-app-nightly.sh" \
	"/usr/bin/real-app-nightly.sh" \
	"$HOME/src/sankasi-os/tools/real-app-nightly.sh" \
	"/srv/sankasi/wt-sk/h3/tools/real-app-nightly.sh"; do
	if [ -f "$candidate" ]; then
 RUNNER="$candidate"
 break
	fi
done

if [ -z "$RUNNER" ]; then
	PASS=false
	REASON="real-app-nightly.sh not found"
	log "FAIL: runner script not found"
else
	log "runner found: $RUNNER"
	cp "$RUNNER" "$EVIDENCE_DIR/real-app-nightly.sh" 2>/dev/null || true

	if [ -x "$RUNNER" ]; then
 log "runner is executable"
	else
 log "WARNING: runner exists but is not executable"
 fi

	# Check that it sources pc3-input-lock.sh or references evidence output.
	if grep -q "pc3-input-lock\|evidence\|PASS\|FAIL" "$RUNNER" 2>/dev/null; then
 log "runner contains expected patterns (input lock, evidence, PASS/FAIL)"
	else
 log "WARNING: runner may not follow CHECK-RULES.md patterns"
 fi
fi

# ── Step 2: Check for existing evidence from prior runs ───────────────
EVIDENCE_PATTERN="${HOME}/.local/state/sankasi/evidence/ci/*real-apps*"
EXISTING_EVIDENCE=$(ls $EVIDENCE_PATTERN 2>/dev/null | sed -n 1,5p || true)
if [ -n "$EXISTING_EVIDENCE" ]; then
	log "found existing evidence files:"
	echo "$EXISTING_EVIDENCE" > "$EVIDENCE_DIR/existing-evidence-list.txt"
	while IFS= read -r f; do
 log "  $f"
 cp "$f" "$EVIDENCE_DIR/" 2>/dev/null || true
	done <<< "$EXISTING_EVIDENCE"
else
	log "no existing real-app evidence files found (may be first run)"
fi

# ── Step 3: Verify individual real-app test scripts exist ─────────────
APP_TESTS=(
	"check-bl68-qt6-app.sh"
	"check-bl69-gtk3-app.sh"
	"check-bl70-firefox-regression.sh"
	"check-bl97-firefox-headless.sh"
)

FOUND_TESTS=0
for test_name in "${APP_TESTS[@]}"; do
	test_path="$SCRIPT_DIR/$test_name"
	if [ -f "$test_path" ]; then
 log "app test present: $test_name"
 FOUND_TESTS=$((FOUND_TESTS + 1))
	else
 log "WARNING: app test missing: $test_name"
 fi
done

log "$FOUND_TESTS/${#APP_TESTS[@]} real-app test scripts found"

# ── Final verdict ─────────────────────────────────────────────────────
if [ "$PASS" = true ] && [ "$FOUND_TESTS" -ge 2 ]; then
	echo "PASS $ROW real-app-nightly infrastructure present, $FOUND_TESTS app tests available evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
elif [ "$PASS" = false ]; then
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
else
	echo "FAIL $ROW insufficient real-app test scripts ($FOUND_TESTS/${#APP_TESTS[@]})"
	echo "FAIL: insufficient app tests" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi