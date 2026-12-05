#!/usr/bin/env bash
# BL4473: gsession() must prefer an active seat session over a stale one.
# After a greetd restart, loginctl list-sessions can show both the old
# (inactive) session and the new (active) session on the same seat.
# The tour's lock steps failed because gsession() picked the first row
# (the stale session), whose lock/unlock was a no-op. This test mocks
# loginctl and id to reproduce that state and asserts gsession() returns
# the active session id.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PASS=0
FAIL=0

fail() { FAIL=$((FAIL + 1)); echo "FAIL: $*"; }
pass() { PASS=$((PASS + 1)); echo "PASS: $*"; }

# Extract gsession() from screen-tour.sh
gsession_src=$(sed -n '/^gsession()/,/^}/p' "$HERE/screen-tour.sh")
if [ -z "$gsession_src" ]; then
  echo "ERROR: could not extract gsession() from $HERE/screen-tour.sh" >&2
  exit 2
fi

# Create a temp directory for mock binaries that override id and loginctl
MOCK_DIR=$(mktemp -d)
trap 'rm -rf "$MOCK_DIR"' EXIT

# Mock `id` — only handle `-un` (username); fall through to real id otherwise
cat > "$MOCK_DIR/id" << 'EOFID'
#!/usr/bin/env bash
if [ "${1:-}" = "-un" ]; then
  echo "testuser"
else
  /usr/bin/id "$@"
fi
EOFID
chmod +x "$MOCK_DIR/id"

# --- Test 1: active session preferred over stale ---
cat > "$MOCK_DIR/loginctl" << 'EOFLOGINCTL'
#!/usr/bin/env bash
case "${1:-}" in
  list-sessions)
    # SESSION UID USER SEAT TTY
    printf '314 1000 testuser seat0 tty1\n'
    printf '441 1000 testuser seat0 tty2\n'
    ;;
  show-session)
    shift
    sid="" ; prop=""
    while [ $# -gt 0 ]; do
      case "$1" in
        -p) shift; prop="$1" ;;
        --value) ;;
        *) sid="$1" ;;
      esac
      shift
    done
    case "$sid:$prop" in
      314:Active) echo "no" ;;
      441:Active) echo "yes" ;;
      314:Type)   echo "wayland" ;;
      441:Type)   echo "wayland" ;;
      *)          echo "" ;;
    esac
    ;;
  *) echo "" ;;
esac
EOFLOGINCTL
chmod +x "$MOCK_DIR/loginctl"

result=$(
  export PATH="$MOCK_DIR:$PATH"
  unset TOUR_SESSION XDG_SESSION_ID
  eval "$gsession_src"
  gsession
)

if [ "$result" = "441" ]; then
  pass "gsession() picks active session 441 over stale 314"
else
  fail "gsession() returned '$result', expected '441' (active session)"
fi

# --- Test 2: fallback when no session is active ---
cat > "$MOCK_DIR/loginctl" << 'EOFLOGINCTL2'
#!/usr/bin/env bash
case "${1:-}" in
  list-sessions)
    printf '314 1000 testuser seat0 tty1\n'
    printf '441 1000 testuser seat0 tty2\n'
    ;;
  show-session)
    shift
    sid="" ; prop=""
    while [ $# -gt 0 ]; do
      case "$1" in
        -p) shift; prop="$1" ;;
        --value) ;;
        *) sid="$1" ;;
      esac
      shift
    done
    case "$prop" in
      Active) echo "no" ;;
      Type)   echo "wayland" ;;
      *)      echo "" ;;
    esac
    ;;
  *) echo "" ;;
esac
EOFLOGINCTL2
chmod +x "$MOCK_DIR/loginctl"

result2=$(
  export PATH="$MOCK_DIR:$PATH"
  unset TOUR_SESSION XDG_SESSION_ID
  eval "$gsession_src"
  gsession
)

if [ "$result2" = "314" ]; then
  pass "gsession() falls back to first seat session when none is active"
else
  fail "gsession() fallback returned '$result2', expected '314'"
fi

echo ""
echo "BL4473: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1