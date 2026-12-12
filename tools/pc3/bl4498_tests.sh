#!/bin/bash
# BL4498: tests for wait_for_popup — verifies the tour waits for the correct popup namespace
# before grim, preventing captures of closed popovers/menus.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)

pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }

# Source just the wait_for_popup function and its dependency (tstate_clean/tstate) from screen-tour.sh
# by extracting them into a temp script with mocked tstate.
extract_and_test() {
    local mock_state="$1" expected_ns="$2" expect_success="$3" label="$4"
    local tmp; tmp=$(mktemp)
    cat > "$tmp" <<'EOFSCRIPT'
#!/bin/bash
tstate() { echo "$MOCK_STATE"; }
tstate_clean() {
  local s; s=$(tstate); [ -z "$s" ] && return 0
  local head=${s%%popups=*} pops=${s##*popups=}
  pops=$(echo "$pops" | tr ',' '\n' | grep -v '^sankasi-toast$' | paste -sd, -)
  [ -n "$pops" ] || pops=-
  echo "${head}popups=$pops"
}
EOFSCRIPT
    # Extract wait_for_popup from screen-tour.sh
    sed -n '/^wait_for_popup()/,/^}/p' "$HERE/screen-tour.sh" >> "$tmp"
    cat >> "$tmp" <<EOFSCRIPT
wait_for_popup "$expected_ns" 0.1 3
exit \$?
EOFSCRIPT
    chmod +x "$tmp"
    if MOCK_STATE="$mock_state" bash "$tmp"; then
        if [ "$expect_success" = true ]; then ok "$label"; else nope "$label (expected failure, got success)"; fi
    else
        if [ "$expect_success" = false ]; then ok "$label"; else nope "$label (expected success, got failure)"; fi
    fi
    rm -f "$tmp"
}

echo "=== BL4498: wait_for_popup tests ==="

# Test 1: popup present immediately
extract_and_test "capture=idle tiles=0 popups=sankasi-calendar" "sankasi-calendar" true \
    "popup present immediately"

# Test 2: popup absent (only toast, which is filtered)
extract_and_test "capture=idle tiles=0 popups=sankasi-toast" "sankasi-calendar" false \
    "popup absent (toast filtered out)"

# Test 3: different popup present
extract_and_test "capture=idle tiles=0 popups=sankasi-wifi-menu" "sankasi-calendar" false \
    "wrong popup present"

# Test 4: multiple popups including target
extract_and_test "capture=idle tiles=0 popups=sankasi-toast,sankasi-volume-menu" "sankasi-volume-menu" true \
    "target among multiple popups"

# Test 5: empty state (inspect not ready)
extract_and_test "" "sankasi-calendar" false \
    "empty inspect state"

# Test 6: no popups at all
extract_and_test "capture=idle tiles=0 popups=-" "sankasi-notifications" false \
    "no popups open"

# Test 7: verify the post-login settle loop exists in screen-tour.sh
if grep -q 'BL4498.*wait for the session to settle after login' "$HERE/screen-tour.sh"; then
    ok "post-login settle wait present in screen-tour.sh"
else
    nope "post-login settle wait missing from screen-tour.sh"
fi

# Test 8: verify bar action uses wait_for_popup with namespace mapping
if grep -q 'wait_for_popup.*ns.*0\.4.*8' "$HERE/screen-tour.sh"; then
    ok "bar action uses wait_for_popup with namespace"
else
    nope "bar action missing wait_for_popup call"
fi

# Test 9: verify window-menu action uses wait_for_popup
if grep -q 'wait_for_popup.*sankasi-window-menu' "$HERE/screen-tour.sh"; then
    ok "window-menu action uses wait_for_popup"
else
    nope "window-menu action missing wait_for_popup"
fi

# Test 10: verify switcher actions wait for the switcher (BL4798: it is a compositor-drawn overlay, not a popup namespace, so
# wait_for_popup never applied; the real state is polled by wait_switcher and the Alt is held through the key daemon, BL5589)
if grep -q 'wait_switcher' "$HERE/screen-tour.sh" && grep -q 'alt_down_tab' "$HERE/screen-tour.sh"; then
    ok "switcher actions wait for the switcher state with Alt held"
else
    nope "switcher actions missing wait_switcher"
fi

echo ""
echo "Results: $pass passed, $fail failed"
[ "$fail" = 0 ] || exit 1