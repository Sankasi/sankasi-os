#!/usr/bin/env bash
# BL522: verify sankasi-set-autologin helper and polkit action exist in the
# image with correct structure. This test runs in a chroot or on the built
# image filesystem; it does NOT require a running session or the test machine access.
set -euo pipefail

HELPER="/usr/bin/sankasi-set-autologin"
POLICY="/usr/share/polkit-1/actions/com.sankasi.autologin.policy"
NATIVE="/usr/libexec/sankasi/sankasi-autologin-helper"
MISSING=""

# ── Helper script checks ──
if [ ! -f "$HELPER" ]; then
    MISSING="${MISSING} helper-missing"
else
    if [ ! -x "$HELPER" ]; then
        MISSING="${MISSING} helper-not-executable"
    fi
    # Must validate username to prevent TOML injection.
    if ! grep -q 'invalid username' "$HELPER"; then
        MISSING="${MISSING} no-username-validation"
    fi
    # Must check user exists via getent.
    if ! grep -q 'getent passwd' "$HELPER"; then
        MISSING="${MISSING} no-user-existence-check"
    fi
    # Must write /etc/sankasi/autologin flag file.
    if ! grep -q '/etc/sankasi/autologin' "$HELPER"; then
        MISSING="${MISSING} no-autologin-flag"
    fi
    # Must edit /etc/greetd/config.toml.
    if ! grep -q '/etc/greetd/config.toml' "$HELPER"; then
        MISSING="${MISSING} no-greetd-config-edit"
    fi
    # Must handle disable (no argument) by removing initial_session.
    if ! grep -q 'initial_session' "$HELPER"; then
        MISSING="${MISSING} no-initial-session-handling"
    fi
fi

# The entry point delegates to the native, TOML-aware writer; the wrapper
# alone must never satisfy the image check.
if [ ! -x "$NATIVE" ]; then
    MISSING="${MISSING} native-helper-missing-or-not-executable"
fi
if [ -f "$HELPER" ] && ! grep -q 'exec /usr/libexec/sankasi/sankasi-autologin-helper' "$HELPER"; then
    MISSING="${MISSING} no-fixed-native-delegation"
fi

# ── Polkit action checks ──
if [ ! -f "$POLICY" ]; then
    MISSING="${MISSING} policy-missing"
else
    # Must define com.sankasi.autologin.set action.
    if ! grep -q 'com.sankasi.autologin.set' "$POLICY"; then
        MISSING="${MISSING} no-action-id"
    fi
    # Must reference the helper script path.
    if ! grep -q '/usr/bin/sankasi-set-autologin' "$POLICY"; then
        MISSING="${MISSING} no-exec-path"
    fi
    # Every invocation requires admin authentication; no retained authorization.
    if ! grep -q '<allow_active>auth_admin</allow_active>' "$POLICY" || grep -q 'auth_admin_keep\|>yes<' "$POLICY"; then
        MISSING="${MISSING} authorization-not-required-every-time"
    fi
    # Must require admin authentication.
    if ! grep -q 'auth_admin' "$POLICY"; then
        MISSING="${MISSING} no-auth-required"
    fi
fi

if [ -n "$MISSING" ]; then
    echo "FAIL BL522 missing:${MISSING}"
    exit 1
fi

echo "PASS BL522 autologin helper and polkit action present with correct structure"