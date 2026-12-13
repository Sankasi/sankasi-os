#!/bin/bash
# BL9106: verify autologin PAM service and postinst configuration
# Run from repo root: bash image/guest/bl9106_tests.sh
set -euo pipefail
FAIL=0

# Test 1: sankasi-autologin PAM service file exists
if [ ! -f "image/guest/sankasi-autologin" ]; then
    echo "FAIL: image/guest/sankasi-autologin does not exist"
    FAIL=1
else
    echo "PASS: sankasi-autologin PAM service file exists"
fi

# Test 2: PAM service uses pam_permit for auth (not password auth)
if grep -q 'auth.*required.*pam_permit\.so' image/guest/sankasi-autologin; then
    echo "PASS: auth stack uses pam_permit.so"
else
    echo "FAIL: auth stack does not use pam_permit.so"
    FAIL=1
fi

# Test 3: PAM service does NOT include greetd (which requires password auth)
if grep -q '@include greetd' image/guest/sankasi-autologin; then
    echo "FAIL: sankasi-autologin includes greetd (would require password)"
    FAIL=1
else
    echo "PASS: sankasi-autologin does not include greetd"
fi

# Test 4: PAM service includes common-session for normal session setup
if grep -q 'session.*include.*common-session' image/guest/sankasi-autologin; then
    echo "PASS: session stack includes common-session"
else
    echo "FAIL: session stack missing common-session"
    FAIL=1
fi

# Test 5: build-deb.sh installs sankasi-autologin to /etc/pam.d/
if grep -q 'sankasi-autologin.*etc/pam.d/sankasi-autologin' image/build-deb.sh; then
    echo "PASS: build-deb.sh installs sankasi-autologin PAM service"
else
    echo "FAIL: build-deb.sh does not install sankasi-autologin"
    FAIL=1
fi

# Test 6: postinst initial_session block uses service = "sankasi-autologin"
if grep -A3 '\[initial_session\]' image/build-deb.sh | grep -q 'service = "sankasi-autologin"'; then
    echo "PASS: postinst initial_session uses sankasi-autologin service"
else
    echo "FAIL: postinst initial_session does not specify sankasi-autologin service"
    FAIL=1
fi

# Test 7: default_session still uses sankasi-login (greeter needs real auth)
if grep -B5 '\[default_session\]' image/build-deb.sh | grep -q 'service = "sankasi-login"' || \
   grep -q '^service = "sankasi-login"' image/build-deb.sh; then
    echo "PASS: global/default service remains sankasi-login for greeter"
else
    echo "FAIL: global service changed from sankasi-login (greeter would break)"
    FAIL=1
fi

if [ "$FAIL" -eq 0 ]; then
    echo ""
    echo "All 7 BL9106 tests passed."
    exit 0
else
    echo ""
    echo "Some BL9106 tests FAILED."
    exit 1
fi