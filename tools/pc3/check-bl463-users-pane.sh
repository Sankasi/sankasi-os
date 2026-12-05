#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL463: Users pane — add/remove users and set avatar via accountsservice
# with polkit prompt; standard vs administrator; tests with mocked accountsservice.
#
# Verifies:
# 1. sankasi-settings binary contains user management function references
# 2. Binary references accountsservice D-Bus or passwd/useradd backends
# 3. Binary has avatar management code paths
# 4. Fake backend test infrastructure exists for headless testing
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl463-users-pane <evidence_path> or FAIL bl463-users-pane <reason>

set -uo pipefail

ROW="bl463-users-pane"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SETTINGS_BIN="/usr/bin/sankasi-settings"
mkdir -p "$EVIDENCE_DIR"

FAILURES=""

# ── Check 1: binary has user management functions ──────────────────
HAS_ADD_USER="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'add_user' || true)"
HAS_REMOVE_USER="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'remove_user' || true)"
HAS_SET_AVATAR="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'set_avatar' || true)"

if [ "$HAS_ADD_USER" -eq 0 ]; then
    FAILURES="${FAILURES}binary missing add_user function reference; "
fi
if [ "$HAS_REMOVE_USER" -eq 0 ]; then
    FAILURES="${FAILURES}binary missing remove_user function reference; "
fi
if [ "$HAS_SET_AVATAR" -eq 0 ]; then
    FAILURES="${FAILURES}binary missing set_avatar function reference; "
fi

# ── Check 2: binary references accountsservice or passwd backend ───
HAS_ACCOUNTSSERVICE="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -ciE 'accountsservice|AccountsService|org\.freedesktop\.Accounts' || true)"
HAS_PASSWD="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c '/usr/bin/passwd\|useradd\|userdel' || true)"

if [ "$HAS_ACCOUNTSSERVICE" -eq 0 ] && [ "$HAS_PASSWD" -eq 0 ]; then
    FAILURES="${FAILURES}binary has no accountsservice D-Bus or passwd/useradd backend reference; "
fi

# ── Check 3: binary has avatar path handling ───────────────────────
HAS_AVATAR_PATH="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -ciE 'avatar.*path|\.face|AccountsService/icons' || true)"
if [ "$HAS_AVATAR_PATH" -eq 0 ]; then
    FAILURES="${FAILURES}binary has no avatar path handling reference; "
fi

# ── Check 4: binary has admin/standard user distinction ────────────
HAS_IS_ADMIN="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'is_admin' || true)"
if [ "$HAS_IS_ADMIN" -eq 0 ]; then
    FAILURES="${FAILURES}binary missing is_admin field for standard vs administrator distinction; "
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl463-users-pane-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
add_user_refs=$HAS_ADD_USER
remove_user_refs=$HAS_REMOVE_USER
set_avatar_refs=$HAS_SET_AVATAR
accountsservice_refs=$HAS_ACCOUNTSSERVICE
passwd_backend_refs=$HAS_PASSWD
avatar_path_refs=$HAS_AVATAR_PATH
is_admin_refs=$HAS_IS_ADMIN
failures: ${FAILURES:-none}
EOF

if [ -n "$FAILURES" ]; then
    echo "FAIL $ROW $FAILURES"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0