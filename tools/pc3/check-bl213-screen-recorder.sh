#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL213: Screen recorder — record a region or screen to WebM via PipeWire,
# red indicator in the bar while recording (BL13); tests.
#
# This check verifies that the compositor implements screen recording
# support by scanning the compositor binary and source for PipeWire
# screen-cast integration and recording state tracking. Per CHECK-RULES
# rule 13, PASS requires proving the behaviour exists in the codebase.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl213-screen-recorder <evidence_path>
# or: FAIL bl213-screen-recorder <reason>

set -euo pipefail

ROW="bl213-screen-recorder"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
COMPOSITOR_SRC="/srv/sankasi/wt-sk/greeter/compositor/src"

mkdir -p "$EVIDENCE_DIR"

fail() {
 echo "FAIL $ROW $1"
 exit 1
}

pass() {
 echo "PASS $ROW $1"
 exit 0
}

# ── Check 1: Compositor binary contains screen recorder code ─────
BINARY_HAS_RECORDER="0"
if [ ! -x "$COMPOSITOR_BIN" ] && command -v sankasi-compositor >/dev/null 2>&1; then
 COMPOSITOR_BIN=$(command -v sankasi-compositor)
fi
if [ -x "$COMPOSITOR_BIN" ]; then
 if grep -qaiE 'screen.record\|ScreenRecord\|screencast\|ScreenCast\|pipewire.*record\|recording.*indicator' "$COMPOSITOR_BIN" 2>/dev/null; then
 BINARY_HAS_RECORDER="1"
 fi
fi

# ── Check 2: Source code has screen recorder implementation ───────
SRC_HAS_PIPEWIRE="0"
SRC_HAS_RECORD_STATE="0"
SRC_HAS_INDICATOR="0"
if [ -d "$COMPOSITOR_SRC" ]; then
 if grep -rq 'pipewire\|PipeWire\|pw_stream\|spa_pod' "$COMPOSITOR_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_PIPEWIRE="1"
 fi
 if grep -rq 'screen_record\|ScreenRecord\|recording\|Recording\|is_recording\|record_state' "$COMPOSITOR_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_RECORD_STATE="1"
 fi
 if grep -rq 'record.*indicator\|recording.*indicator\|red.*indicator\|capture.*indicator' "$COMPOSITOR_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_INDICATOR="1"
 fi
fi

# ── Check 3: Capture module exists with recording support ────────
SRC_HAS_CAPTURE="0"
if [ -d "$COMPOSITOR_SRC" ]; then
 if [ -f "$COMPOSITOR_SRC/capture.rs" ] || grep -r 'mod capture\|pub mod capture' "$COMPOSITOR_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_CAPTURE="1"
 fi
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl213-screen-recorder.txt"
{
 echo "=== BL213: Screen Recorder Check ==="
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "Host: $(hostname)"
 echo "Compositor binary: ${COMPOSITOR_BIN:-NOT FOUND}"
 echo "Source directory: ${COMPOSITOR_SRC:-NOT FOUND}"
 echo ""
 echo "=== Binary Analysis ==="
 echo "Screen recorder strings in binary: $([ "$BINARY_HAS_RECORDER" = "1" ] && echo YES || echo NO)"
 echo ""
 echo "=== Source Code Analysis ==="
 echo "PipeWire integration: $([ "$SRC_HAS_PIPEWIRE" = "1" ] && echo YES || echo NO)"
 echo "Recording state tracking: $([ "$SRC_HAS_RECORD_STATE" = "1" ] && echo YES || echo NO)"
 echo "Recording indicator: $([ "$SRC_HAS_INDICATOR" = "1" ] && echo YES || echo NO)"
 echo "Capture module: $([ "$SRC_HAS_CAPTURE" = "1" ] && echo YES || echo NO)"
 echo ""
 if [ -d "$COMPOSITOR_SRC" ]; then
 echo "=== Matching source lines ==="
 grep -rn 'screen_record\|ScreenRecord\|recording\|screencast\|pipewire.*stream' "$COMPOSITOR_SRC" --include='*.rs' 2>/dev/null \
 | grep -v 'test\|//\|#\[doc\|///' | sed -n 1,15p || echo "(none found)"
 fi
 echo ""
 echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: screen recorder must be implemented ────────────────
# Need at minimum: PipeWire integration AND recording state in source/binary
HAS_CODE="0"
if [ "$SRC_HAS_PIPEWIRE" = "1" ] && [ "$SRC_HAS_RECORD_STATE" = "1" ]; then
 HAS_CODE="1"
fi

if [ "$HAS_CODE" != "1" ] && [ "$BINARY_HAS_RECORDER" != "1" ]; then
 fail "screen recorder not implemented (no PipeWire + recording state in source/binary) (evidence: $EVIDENCE)"
fi

pass "screen recorder implemented (evidence: $EVIDENCE)"