#!/usr/bin/env bash
# BL5292 (defect/11-terminal, P0): the design-review loop read a Terminal
# capture that opened on zsh's zsh-newuser-install questionnaire as an
# unfinished desktop (2026-12-18-1838, 11-terminal.png). BL10085's follow-up
# (22c45f5d67, 0b14a1fd75) seeds the missing user rc from /etc/zsh/zshenv,
# before the newuser module runs, so the questionnaire never meets a login
# shell. This test runs the shipped guard block itself against fake homes -
# the existing check in test-bl10085-zsh-defaults.sh only greps for its
# marker - and follows the fallback chain end to end.
#
# Usage: bash image/tests/test-bl5292-newuser-guard.sh
set -u
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PASS=0
FAIL=0
pass() { echo " PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

BUILD_DEB="$ROOT/image/build-deb.sh"
SKEL_RC="$ROOT/image/skel/etc/skel/.zshrc"

# --- 1. the wiring build-deb.sh ships ---------------------------------------
if sed -n "/<<'ZSHENV'/,/^ZSHENV$/p" "$BUILD_DEB" | grep -q 'newuser guard'; then
    pass "the postinst appends the newuser guard to /etc/zsh/zshenv"
else
    fail "build-deb.sh does not append the newuser guard"
fi
if grep -q "! grep -q 'Sankasi BL10085 newuser guard' /etc/zsh/zshenv" "$BUILD_DEB"; then
    pass "the append is idempotent across upgrades"
else
    fail "the guard append can run twice on an upgrade"
fi
if grep -q 'cp "$IMAGE_DIR/skel/etc/skel/.zshrc" "$STG/etc/zsh/zshrc.d/90-sankasi.zsh"' "$BUILD_DEB"; then
    pass "the curated rc ships as the system-wide zshrc.d fragment"
else
    fail "the curated rc does not ship as the system-wide fragment"
fi

# --- 2. the gate itself ------------------------------------------------------
# The guard's first condition is zsh's -o interactive; bash rejects that
# option name, so the literal gate is asserted here and the run in section 3
# swaps the gate for an environment hook (every other shipped line runs as is).
if sed -n "/<<'ZSHENV'/,/^ZSHENV$/p" "$BUILD_DEB" | grep -c '\[\[ -o interactive \]\]' | grep -q '^2$'; then
    pass "both guard branches gate on the shell being interactive"
else
    fail "the guard branches do not both gate on an interactive shell"
fi

# --- 3. the guard block, run against fake homes -----------------------------
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
# The block text exactly as the postinst appends it, with the two absolute
# mount points moved under the fixture so the test can run the shipped logic
# without touching /etc or /home, and the zsh-only interactive gate swapped
# for SANKASI_TEST_INTERACTIVE (set = interactive, unset = not).
sed -n "/<<'ZSHENV'/,/^ZSHENV$/p" "$BUILD_DEB" | sed '1d;$d' \
    | sed -e "s#/etc/skel/#$TMP/skel/#g" -e "s#/etc/zsh/zshrc.d/#$TMP/zshrc.d/#g" \
    | sed -e 's/\[\[ -o interactive \]\]/[[ -n "${SANKASI_TEST_INTERACTIVE:-}" ]]/g' \
    > "$TMP/guard.sh"
mkdir -p "$TMP/skel" "$TMP/zshrc.d" "$TMP/h1" "$TMP/h2" "$TMP/h3" "$TMP/h4"
# The fragment as staged: the curated rc itself. The skel stays EMPTY for the
# first case, which is the one that needs it unreadable.
cp "$SKEL_RC" "$TMP/zshrc.d/90-sankasi.zsh"

# c. with no readable skel rc the stub points at the system fragment, and the
#    stub really applies the curated config when the shell runs it.
prompt="$(HOME="$TMP/h3" SANKASI_TEST_INTERACTIVE=1 bash -c ". $TMP/guard.sh; . \$HOME/.zshrc; echo \${PROMPT-}" </dev/null 2>/dev/null)"
if grep -q '90-sankasi.zsh' "$TMP/h3/.zshrc" && [ -n "$prompt" ]; then
    pass "without a skel rc the stub seeds from the fragment and applies it"
else
    fail "the fragment fallback chain did not seed and apply the curated config"
fi
cp "$SKEL_RC" "$TMP/skel/.zshrc"

# a. an account with no startup file and a readable skel rc gets the skel rc.
HOME="$TMP/h1" SANKASI_TEST_INTERACTIVE=1 bash -c ". $TMP/guard.sh" </dev/null >/dev/null 2>&1
if diff -q "$TMP/skel/.zshrc" "$TMP/h1/.zshrc" >/dev/null 2>&1; then
    pass "an interactive zsh with no rc seeds ~/.zshrc from the skel"
else
    fail "the guard did not seed a missing ~/.zshrc from the skel"
fi

# b. a seed never overwrites the account's own rc (cp -n and the guard).
printf 'mine, do not touch\n' > "$TMP/h2/.zshrc"
HOME="$TMP/h2" SANKASI_TEST_INTERACTIVE=1 bash -c ". $TMP/guard.sh" </dev/null >/dev/null 2>&1
if grep -q "mine, do not touch" "$TMP/h2/.zshrc"; then
    pass "an account's own ~/.zshrc is never overwritten"
else
    fail "the guard overwrote the account's own ~/.zshrc"
fi

# d. a non-interactive shell changes nothing (the questionnaire is interactive
#    only, so the guard has nothing to do there).
HOME="$TMP/h4" bash -c ". $TMP/guard.sh" </dev/null >/dev/null 2>&1
if [ ! -e "$TMP/h4/.zshrc" ]; then
    pass "a non-interactive shell is left alone"
else
    fail "a non-interactive shell seeded a startup file"
fi

echo
echo "image/tests/test-bl5292-newuser-guard.sh: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]