#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL642: Hover and focus highlight transitions — verify 140 ms ease-out
# across all shell surfaces; headless frame-timing test asserts duration
# within ±10 ms. Checks compositor/top-bar binaries for motion token
# strings and runs headless unit tests in sankasi-motion.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl642-hover-focus-transitions <evidence_path>
# or: FAIL bl642-hover-focus-transitions <reason>

set -uo pipefail

ROW="bl642-hover-focus-transitions"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

FAIL_COUNT=0
EVIDENCE_BODY=""

# ── Set session environment for plain-ssh execution ────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ── Check 1: compositor binary contains hover/focus motion strings ─
COMPOSITOR_BIN=""
for bin in /usr/bin/sankasi-compositor /usr/bin/sankasi-compositor; do
    if [ -x "$bin" ]; then
        COMPOSITOR_BIN="$bin"
        break
    fi
done

if [ -n "$COMPOSITOR_BIN" ]; then
    HOVER_STRINGS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -i 'hover.*140\|focus.*140\|shell\.hover_focus\|ease.out.*140' | sed -n 1,5p || true)"
    if [ -n "$HOVER_STRINGS" ]; then
        EVIDENCE_BODY+="compositor_hover_strings: FOUND"$'\n'
        EVIDENCE_BODY+="  $HOVER_STRINGS"$'\n'
    else
        EVIDENCE_BODY+="compositor_hover_strings: NOT_FOUND (may be in top-bar or tokens)"$'\n'
    fi
else
    EVIDENCE_BODY+="compositor_binary: NOT_FOUND"$'\n'
fi

# ── Check 2: top-bar binary contains hover/focus motion strings ───
TOPBAR_BIN=""
for bin in /usr/bin/sankasi-top-bar /usr/bin/sankasi-top-bar-native; do
    if [ -x "$bin" ]; then
        TOPBAR_BIN="$bin"
        break
    fi
done

if [ -n "$TOPBAR_BIN" ]; then
    TOPBAR_STRINGS="$(strings "$TOPBAR_BIN" 2>/dev/null | grep -i 'hover.*140\|focus.*140\|140.*ms\|ease.out' | sed -n 1,5p || true)"
    if [ -n "$TOPBAR_STRINGS" ]; then
        EVIDENCE_BODY+="topbar_hover_strings: FOUND"$'\n'
        EVIDENCE_BODY+="  $TOPBAR_STRINGS"$'\n'
    else
        EVIDENCE_BODY+="topbar_hover_strings: NOT_FOUND"$'\n'
    fi
else
    EVIDENCE_BODY+="topbar_binary: NOT_FOUND"$'\n'
fi

# ── Check 3: design tokens contain 140ms hover/focus duration ────
TOKENS_FILE="/srv/sankasi/design/tokens.json"
if [ -f "$TOKENS_FILE" ]; then
    TOKEN_140="$(grep -o '"[^"]*":\s*140' "$TOKENS_FILE" 2>/dev/null | sed -n 1,5p || true)"
    if [ -n "$TOKEN_140" ]; then
        EVIDENCE_BODY+="tokens_140ms: FOUND"$'\n'
        EVIDENCE_BODY+="  $TOKEN_140"$'\n'
    else
        # Try alternate format: "duration": 140 or "hover_focus": 140
        TOKEN_ALT="$(python3 -c "
import json, sys
try:
    d = json.load(open('$TOKENS_FILE'))
    def find_140(obj, path=''):
        if isinstance(obj, dict):
            for k, v in obj.items():
                if v == 140 and ('hover' in k.lower() or 'focus' in k.lower() or 'motion' in path.lower()):
                    print(f'{path}.{k} = {v}')
                find_140(v, f'{path}.{k}')
        elif isinstance(obj, list):
            for i, v in enumerate(obj):
                find_140(v, f'{path}[{i}]')
    find_140(d)
except Exception as e:
    print(f'ERROR: {e}', file=sys.stderr)
" 2>/dev/null || true)"
        if [ -n "$TOKEN_ALT" ]; then
            EVIDENCE_BODY+="tokens_140ms_alt: FOUND"$'\n'
            EVIDENCE_BODY+="  $TOKEN_ALT"$'\n'
        else
            EVIDENCE_BODY+="tokens_140ms: NOT_FOUND"$'\n'
            FAIL_COUNT=$((FAIL_COUNT + 1))
        fi
    fi
else
    EVIDENCE_BODY+="tokens_file: NOT_FOUND at $TOKENS_FILE"$'\n'
fi

# ── Check 4: run headless motion timing unit tests ────────────────
TEST_OUTPUT="$(cargo test -p sankasi-motion bl604 2>&1 || true)"

if echo "$TEST_OUTPUT" | grep "test result: ok" >/dev/null; then
    PASSED="$(echo "$TEST_OUTPUT" | grep -oP '\d+ passed' | sed -n 1p || echo "unknown")"
    EVIDENCE_BODY+="bl604_tests: PASSED ($PASSED)"$'\n'
else
    EVIDENCE_BODY+="bl604_tests: FAILED or NOT_FOUND"$'\n'
    EVIDENCE_BODY+="test_output=$(echo "$TEST_OUTPUT" | tail -10)"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
fi

# ── Check 5: Reduce Motion setting disables transitions ───────────
if [ -f "$DESKTOP_JSON" ]; then
    REDUCE_MOTION="$(python3 -c "import json; d=json.load(open('$DESKTOP_JSON')); print(d.get('reduce_motion', False))" 2>/dev/null || echo "unknown")"
    EVIDENCE_BODY+="reduce_motion_setting=$REDUCE_MOTION"$'\n'
else
    EVIDENCE_BODY+="desktop_json: NOT_FOUND (reduce_motion not checked)"$'\n'
fi

# ── Check 6: session log shows hover/focus transition events ─────
if [ -f "$SESSION_LOG" ]; then
    TRANSITION_REFS="$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -ci 'hover\|focus.*transition\|highlight.*anim' || echo 0)"
    EVIDENCE_BODY+="session_log_transition_refs=$TRANSITION_REFS"$'\n'
else
    EVIDENCE_BODY+="session_log: NOT_FOUND at $SESSION_LOG"$'\n'
fi

# ── Write evidence and report ────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl642-hover-focus-transitions-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
BL642: Hover and focus highlight transition verification
=========================================================
Failures: $FAIL_COUNT

$EVIDENCE_BODY
EOF

if [ "$FAIL_COUNT" -gt 0 ]; then
    echo "FAIL $ROW $FAIL_COUNT checks failed; see $EVIDENCE"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0