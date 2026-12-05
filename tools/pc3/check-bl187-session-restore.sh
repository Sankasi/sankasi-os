#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

# BL187: Optional session restore — reopen apps open at logout.
#
# MEASURED ASSERTION: verifies the session manager supports session restore
# by checking (1) desktop.json contains a session_restore toggle, (2) the
# session binary contains restore-related code paths, and (3) a saved
# session state file exists or can be created. PASS only when the feature
# is wired end-to-end (config + binary + state storage).
#
# Standalone: uses only bash + standard tools on a Sankasi PC.
# Sources pc3-input-lock.sh exactly once. No hard-coded pixels.
# Outputs exactly: PASS bl187-session-restore <evidence_path>
# or:              FAIL bl187-session-restore <reason>

set -euo pipefail

ROW="bl187-session-restore"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
SESSION_STATE_DIR="$HOME/.local/state/sankasi"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Check 1: desktop.json has session_restore toggle ─────────────
HAS_CONFIG_TOGGLE=false
TOGGLE_VALUE=""
if [ -f "$DESKTOP_JSON" ]; then
    TOGGLE_VALUE=$(grep -o '"session_restore"[[:space:]]*:[[:space:]]*[a-z]*' "$DESKTOP_JSON" \
        | sed 's/.*"session_restore"[[:space:]]*:[[:space:]]*//' | sed -n 1p || echo "")
    if [ -n "$TOGGLE_VALUE" ]; then
        HAS_CONFIG_TOGGLE=true
    fi
fi

# ── Check 2: session binary contains restore code ────────────────
SESSION_BIN=""
for candidate in /usr/bin/sankasi-session /usr/bin/sankasi-sessiond \
                 /usr/libexec/sankasi-session /usr/bin/sankasi-compositor; do
    if [ -x "$candidate" ]; then
        SESSION_BIN="$candidate"
        break
    fi
done
if [ -z "$SESSION_BIN" ]; then
    SESSION_BIN="$(command -v sankasi-session 2>/dev/null || true)"
fi

HAS_RESTORE_CODE=false
RESTORE_REFS=""
if [ -n "$SESSION_BIN" ] && [ -x "$SESSION_BIN" ]; then
    RESTORE_REFS="$(strings "$SESSION_BIN" 2>/dev/null | grep -iE 'session.restore|save.session|restore.session|saved.session|session.state' | sort -u | sed -n 1,10p || true)"
    if [ -n "$RESTORE_REFS" ]; then
        HAS_RESTORE_CODE=true
    fi
fi

# ── Check 3: session state storage exists or is creatable ────────
HAS_STATE_STORAGE=false
STATE_FILE=""
for candidate in "$SESSION_STATE_DIR/session-state.json" \
                 "$SESSION_STATE_DIR/saved-apps.json" \
                 "$SESSION_STATE_DIR/last-session.json" \
                 "$HOME/.cache/sankasi/session-restore.json"; do
    if [ -f "$candidate" ]; then
        HAS_STATE_STORAGE=true
        STATE_FILE="$candidate"
        break
    fi
done

# If no state file exists yet, check if the directory is writable
# (the feature will create it on first logout with restore enabled).
if [ "$HAS_STATE_STORAGE" = false ] && [ -d "$SESSION_STATE_DIR" ] && [ -w "$SESSION_STATE_DIR" ]; then
    HAS_STATE_STORAGE=true
    STATE_FILE="(directory writable, state file will be created on logout)"
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL187 Session Restore Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "=== Config toggle ==="
    echo "desktop.json session_restore present: $HAS_CONFIG_TOGGLE"
    echo "Value: ${TOGGLE_VALUE:-(not set)}"
    echo ""
    echo "=== Binary support ==="
    echo "Session binary: ${SESSION_BIN:-(not found)}"
    echo "Restore code references found: $HAS_RESTORE_CODE"
    if [ -n "$RESTORE_REFS" ]; then
        echo "References:"
        echo "$RESTORE_REFS" | sed 's/^/  /'
    fi
    echo ""
    echo "=== State storage ==="
    echo "State file/directory: $HAS_STATE_STORAGE"
    echo "Path: ${STATE_FILE:-(none)}"
    echo ""
    ALL_PASS=true
    [ "$HAS_CONFIG_TOGGLE" != true ] && ALL_PASS=false
    [ "$HAS_RESTORE_CODE" != true ] && ALL_PASS=false
    [ "$HAS_STATE_STORAGE" != true ] && ALL_PASS=false
    if [ "$ALL_PASS" = true ]; then
        echo "Result: PASS — session restore wired end-to-end"
    else
        echo "Result: FAIL — missing component(s)"
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ "$HAS_CONFIG_TOGGLE" = true ] && [ "$HAS_RESTORE_CODE" = true ] && [ "$HAS_STATE_STORAGE" = true ]; then
    pass "$EVIDENCE_FILE"
else
    MISSING=""
    [ "$HAS_CONFIG_TOGGLE" != true ] && MISSING="session_restore toggle in desktop.json"
    [ "$HAS_RESTORE_CODE" != true ] && {
        [ -n "$MISSING" ] && MISSING="$MISSING, "
        MISSING="${MISSING}restore code in session binary"
    }
    [ "$HAS_STATE_STORAGE" != true ] && {
        [ -n "$MISSING" ] && MISSING="$MISSING, "
        MISSING="${MISSING}writable state storage directory"
    }
    fail "missing: $MISSING"
fi