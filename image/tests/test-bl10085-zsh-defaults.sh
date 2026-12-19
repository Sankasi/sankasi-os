#!/usr/bin/env bash
# BL10085 (owner, 17 Dec): zsh is the OS shell.
#   1. sankasi-core (the metapackage build-deb.sh writes) Depends on zsh,
#      zsh-autosuggestions and zsh-syntax-highlighting.
#   2. build-deb.sh ships /etc/skel/.zshrc into the image.
#   3. The skel .zshrc has the owner's confirmed behaviour: menu completion,
#      case-insensitive matching, prefix history on Up/Down, autosuggestions,
#      syntax highlighting and the "%n@%m %1~ %# " prompt.
#   4. Every account-creation path (installer, welcome wizard, Settings Users
#      pane) creates the account with -s /usr/bin/zsh, falling back to
#      /bin/bash only on an image built without zsh.
# The Rust side (Terminal default shell = the user's login shell, migration of
# the old 13 px defaults, 80x24 default frame, Ctrl+T) is tested by
# apps/terminal/src/bl10085_tests.rs and the installer's own test suite.
#
# Usage: bash image/tests/test-bl10085-zsh-defaults.sh
set -u
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PASS=0
FAIL=0
pass() { echo " PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

BUILD_DEB="$ROOT/image/build-deb.sh"
SKEL_RC="$ROOT/image/skel/etc/skel/.zshrc"

# --- 1. sankasi-core Depends on the three zsh packages -----------------------
# The Depends line of the sankasi-core control file build-deb.sh writes.
CORE_DEPENDS="$(sed -n '/^Package: sankasi-core$/,/^Description:/p' "$BUILD_DEB" | grep '^Depends:' | head -1)"
for pkg in zsh zsh-autosuggestions zsh-syntax-highlighting; do
    if echo "$CORE_DEPENDS" | grep -qE "(^|[ ,])$pkg([ ,)]|$)"; then
        pass "sankasi-core Depends: $pkg"
    else
        fail "sankasi-core Depends is missing $pkg: $CORE_DEPENDS"
    fi
done

# --- 2. /etc/skel/.zshrc is shipped -----------------------------------------
if [ -f "$SKEL_RC" ]; then
    pass "image/skel/etc/skel/.zshrc exists"
else
    fail "image/skel/etc/skel/.zshrc is missing — new accounts get no zsh config"
fi
if grep -q 'skel/\.zshrc' "$BUILD_DEB"; then
    pass "build-deb.sh stages the skel .zshrc into the image"
else
    fail "build-deb.sh does not stage the skel .zshrc into the image"
fi
if grep -q 'newuser guard' "$BUILD_DEB" && grep -q '90-sankasi.zsh' "$BUILD_DEB"; then
    pass "zshenv seeds missing user rc before the new-user wizard"
else
    fail "zshenv does not seed missing user rc before the new-user wizard"
fi

# --- 3. the skel .zshrc carries the owner's confirmed behaviour --------------
if [ -f "$SKEL_RC" ]; then
    grep -q "menu select" "$SKEL_RC" \
        && pass "menu completion (zstyle menu select)" \
        || fail "no menu completion in the skel .zshrc"
    grep -q "matcher-list 'm:{a-zA-Z}={A-Za-z}'" "$SKEL_RC" \
        && pass "case-insensitive completion" \
        || fail "no case-insensitive matcher in the skel .zshrc"
    grep -q "up-line-or-beginning-search" "$SKEL_RC" && grep -q "down-line-or-beginning-search" "$SKEL_RC" \
        && pass "prefix history on Up/Down" \
        || fail "no prefix-history Up/Down bindings in the skel .zshrc"
    grep -q "zsh-autosuggestions.zsh" "$SKEL_RC" \
        && pass "autosuggestions are sourced" \
        || fail "the skel .zshrc does not source zsh-autosuggestions"
    grep -q "zsh-syntax-highlighting.zsh" "$SKEL_RC" \
        && pass "syntax highlighting is sourced" \
        || fail "the skel .zshrc does not source zsh-syntax-highlighting"
    grep -q "PROMPT='%n@%m %1~ %# '" "$SKEL_RC" \
        && pass "PROMPT='%n@%m %1~ %# '" \
        || fail "the prompt is not '%n@%m %1~ %# '"
    # a syntax check of the rc itself
    if zsh -n "$SKEL_RC" 2>/dev/null || bash -n "$SKEL_RC" 2>/dev/null; then
        pass "the skel .zshrc parses"
    else
        fail "the skel .zshrc does not parse (zsh -n / bash -n)"
    fi
fi

# --- 4. every account-creation path uses -s /usr/bin/zsh --------------------
check_shell_flag() { # <file> <label>
    if grep -q '/usr/bin/zsh' "$1"; then
        pass "$2 creates accounts with /usr/bin/zsh"
    else
        fail "$2 does not create accounts with /usr/bin/zsh"
    fi
}
check_shell_flag "$ROOT/apps/installer/src/install.rs" "the installer"
check_shell_flag "$ROOT/apps/installer/src/state.rs" "the installer plan (CreateUser)"
check_shell_flag "$ROOT/apps/welcome/src/backends.rs" "the welcome wizard"
check_shell_flag "$ROOT/apps/settings/src/accounts.rs" "the Settings Users pane"
# and the fallback must be bash, never an empty shell
grep -q '/bin/bash' "$ROOT/apps/installer/src/install.rs" \
    && pass "the installer falls back to /bin/bash without zsh" \
    || fail "the installer has no bash fallback"

echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] && echo "PASS" || echo "FAIL"
[ "$FAIL" -eq 0 ]
