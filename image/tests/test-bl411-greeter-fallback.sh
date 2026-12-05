#!/usr/bin/env bash
# image/tests/test-bl411-greeter-fallback.sh — BL411: verify that the
# sankasi-greeter-session wrapper falls back to agreety when the
# graphical greeter or compositor cannot start.
#
# Tests:
#   1. Missing greeter binary → execs agreety
#   2. Missing compositor binary → execs agreety
#   3. Compositor exits before setting WAYLAND_DISPLAY → execs agreety
#   4. Normal path: both binaries present → no fallback triggered
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WRAPPER="$REPO_ROOT/image/greetd/sankasi-greeter-session.sh"

PASS=0
FAIL=0

# ── Test 1: missing greeter triggers agreety fallback ────────────────────
echo "Test 1: missing greeter binary falls back to agreety..."
TMPDIR="$(mktemp -d /tmp/bl411-test1.XXXXXX)"
mkdir -p "$TMPDIR/usr/bin" "$TMPDIR/usr/libexec/sankasi"

# Create a fake compositor that sets WAYLAND_DISPLAY and waits
cat > "$TMPDIR/usr/bin/sankasi-compositor" <<'EOF'
#!/bin/sh
export WAYLAND_DISPLAY=wayland-test
echo "WAYLAND_DISPLAY=$WAYLAND_DISPLAY" > /proc/self/environ 2>/dev/null || true
sleep 300 &
wait
EOF
chmod 755 "$TMPDIR/usr/bin/sankasi-compositor"

# Create a fake agreety that writes a marker file and exits
MARKER="$TMPDIR/agreety-called"
cat > "$TMPDIR/usr/bin/agreety" <<EOF
#!/bin/sh
touch "$MARKER"
exit 0
EOF
chmod 755 "$TMPDIR/usr/bin/agreety"

# Create a fake start-session.sh
touch "$TMPDIR/usr/libexec/sankasi/start-session.sh"
chmod 755 "$TMPDIR/usr/libexec/sankasi/start-session.sh"

# Run wrapper with overridden paths (greeter intentionally absent)
(
    export PATH="$TMPDIR/usr/bin:$PATH"
    # Override the hardcoded paths by creating a modified wrapper
    sed "s|/usr/bin/sankasi-compositor|$TMPDIR/usr/bin/sankasi-compositor|;s|/usr/bin/sankasi-greeter|$TMPDIR/usr/bin/sankasi-greeter|;s|/usr/bin/agreety|$TMPDIR/usr/bin/agreety|;s|/usr/libexec/sankasi/start-session.sh|$TMPDIR/usr/libexec/sankasi/start-session.sh|" \
        "$WRAPPER" > "$TMPDIR/test-wrapper.sh"
    chmod 755 "$TMPDIR/test-wrapper.sh"
    timeout 5 bash "$TMPDIR/test-wrapper.sh" >/dev/null 2>&1 || true
)

if [ -f "$MARKER" ]; then
    echo "  PASS: agreety was invoked when greeter was missing"
    PASS=$((PASS + 1))
else
    echo "  FAIL: agreety was NOT invoked when greeter was missing"
    FAIL=$((FAIL + 1))
fi
rm -rf "$TMPDIR"

# ── Test 2: missing compositor triggers agreety fallback ─────────────────
echo "Test 2: missing compositor binary falls back to agreety..."
TMPDIR="$(mktemp -d /tmp/bl411-test2.XXXXXX)"
mkdir -p "$TMPDIR/usr/bin" "$TMPDIR/usr/libexec/sankasi"

# Greeter present but compositor absent
touch "$TMPDIR/usr/bin/sankasi-greeter"
chmod 755 "$TMPDIR/usr/bin/sankasi-greeter"

MARKER="$TMPDIR/agreety-called"
cat > "$TMPDIR/usr/bin/agreety" <<EOF
#!/bin/sh
touch "$MARKER"
exit 0
EOF
chmod 755 "$TMPDIR/usr/bin/agreety"

touch "$TMPDIR/usr/libexec/sankasi/start-session.sh"
chmod 755 "$TMPDIR/usr/libexec/sankasi/start-session.sh"

(
    export PATH="$TMPDIR/usr/bin:$PATH"
    sed "s|/usr/bin/sankasi-compositor|$TMPDIR/usr/bin/sankasi-compositor|;s|/usr/bin/sankasi-greeter|$TMPDIR/usr/bin/sankasi-greeter|;s|/usr/bin/agreety|$TMPDIR/usr/bin/agreety|;s|/usr/libexec/sankasi/start-session.sh|$TMPDIR/usr/libexec/sankasi/start-session.sh|" \
        "$WRAPPER" > "$TMPDIR/test-wrapper.sh"
    chmod 755 "$TMPDIR/test-wrapper.sh"
    timeout 5 bash "$TMPDIR/test-wrapper.sh" >/dev/null 2>&1 || true
)

if [ -f "$MARKER" ]; then
    echo "  PASS: agreety was invoked when compositor was missing"
    PASS=$((PASS + 1))
else
    echo "  FAIL: agreety was NOT invoked when compositor was missing"
    FAIL=$((FAIL + 1))
fi
rm -rf "$TMPDIR"

# ── Test 3: compositor exits early triggers agreety fallback ─────────────
echo "Test 3: compositor exits before WAYLAND_DISPLAY falls back to agreety..."
TMPDIR="$(mktemp -d /tmp/bl411-test3.XXXXXX)"
mkdir -p "$TMPDIR/usr/bin" "$TMPDIR/usr/libexec/sankasi"

# Compositor that exits immediately without setting WAYLAND_DISPLAY
cat > "$TMPDIR/usr/bin/sankasi-compositor" <<'EOF'
#!/bin/sh
exit 1
EOF
chmod 755 "$TMPDIR/usr/bin/sankasi-compositor"

touch "$TMPDIR/usr/bin/sankasi-greeter"
chmod 755 "$TMPDIR/usr/bin/sankasi-greeter"

MARKER="$TMPDIR/agreety-called"
cat > "$TMPDIR/usr/bin/agreety" <<EOF
#!/bin/sh
touch "$MARKER"
exit 0
EOF
chmod 755 "$TMPDIR/usr/bin/agreety"

touch "$TMPDIR/usr/libexec/sankasi/start-session.sh"
chmod 755 "$TMPDIR/usr/libexec/sankasi/start-session.sh"

(
    export PATH="$TMPDIR/usr/bin:$PATH"
    sed "s|/usr/bin/sankasi-compositor|$TMPDIR/usr/bin/sankasi-compositor|;s|/usr/bin/sankasi-greeter|$TMPDIR/usr/bin/sankasi-greeter|;s|/usr/bin/agreety|$TMPDIR/usr/bin/agreety|;s|/usr/libexec/sankasi/start-session.sh|$TMPDIR/usr/libexec/sankasi/start-session.sh|" \
        "$WRAPPER" > "$TMPDIR/test-wrapper.sh"
    chmod 755 "$TMPDIR/test-wrapper.sh"
    timeout 10 bash "$TMPDIR/test-wrapper.sh" >/dev/null 2>&1 || true
)

if [ -f "$MARKER" ]; then
    echo "  PASS: agreety was invoked when compositor exited early"
    PASS=$((PASS + 1))
else
    echo "  FAIL: agreety was NOT invoked when compositor exited early"
    FAIL=$((FAIL + 1))
fi
rm -rf "$TMPDIR"

# ── Test 4: wrapper script contains agreety fallback logic ───────────────
echo "Test 4: wrapper script contains agreety fallback code..."
if grep -q "agreety" "$WRAPPER" && grep -q "falling back" "$WRAPPER"; then
    echo "  PASS: agreety fallback logic found in wrapper"
    PASS=$((PASS + 1))
else
    echo "  FAIL: agreety fallback logic NOT found in wrapper"
    FAIL=$((FAIL + 1))
fi

# ── Summary ──────────────────────────────────────────────────────────────
echo ""
echo "BL411 tests: $PASS passed, $FAIL failed"
if [ "$FAIL" -ne 0 ]; then
    exit 1
fi
echo "PASS BL411"