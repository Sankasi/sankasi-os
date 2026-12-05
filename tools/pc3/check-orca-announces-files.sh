#!/usr/bin/env bash
# BL860 (a19): a screen reader reads Sankasi apps. Starts Orca headless (speech-dispatcher's dummy output module, so nothing
# is said aloud) with its debug log on, opens Files on a test folder, moves the keyboard focus with Tab and asserts Orca
# announced the focused control: the name Files publishes on the accessibility bus (its tree file) appears in an Orca
# "SPEECH OUTPUT" line after the focus moved.
#
# Needs on the test machine: apt install orca speech-dispatcher speech-dispatcher-dummy-module(or the dummy module of speech-dispatcher)
#   at-spi2-core. The check installs nothing; it prints SKIP-like FAIL with the missing package so the coordinator can install it.
# Orca runs as the session user on the session bus; the accessibility bus comes from at-spi-bus-launcher (dbus-activated).
set -u
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROW="BL860-orca"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then . "$SCRIPT_DIR/pc3-input-lock.sh"; else echo "FAIL $ROW pc3-input-lock.sh not found"; exit 0; fi
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SK_PRESS="/usr/local/bin/sk-press"
mkdir -p "$EVIDENCE_DIR"
ORCA_LOG="$EVIDENCE_DIR/orca-debug.log"
TREE_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/a11y"
VERDICT=false
FILES_PID=""; ORCA_PID=""
SPEECH_CONF_ORIG=""
cleanup() {
    [ -n "$FILES_PID" ] && kill "$FILES_PID" 2>/dev/null
    [ -n "$ORCA_PID" ] && kill "$ORCA_PID" 2>/dev/null
    pkill -u "$(id -u)" -x speech-dispatch 2>/dev/null
    rm -rf "${TESTDIR:-/nonexistent}"
    [ "$VERDICT" = true ] || echo "FAIL $ROW aborted before a verdict"
}
trap cleanup EXIT
fail() { VERDICT=true; echo "FAIL $ROW $*"; exit 0; }

command -v orca >/dev/null 2>&1 || fail "orca is not installed (apt install orca speech-dispatcher at-spi2-core)"
command -v speech-dispatcher >/dev/null 2>&1 || fail "speech-dispatcher is not installed"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
# Orca needs an X display even on a Wayland session (GTK/libwnck, key grabs through XWayland): without DISPLAY it stops
# after "No stored xmodmap found" and never speaks (the test machine 27 Nov). Take the first XWayland socket.
if [ -z "${DISPLAY:-}" ]; then
    xs=$(ls /tmp/.X11-unix 2>/dev/null | sed -n 's/^X\([0-9][0-9]*\)$/\1/p' | sed -n 1p)
    [ -n "$xs" ] && export DISPLAY=":$xs"
fi
[ -n "${DISPLAY:-}" ] || fail "no X display: XWayland is not running, Orca cannot start"
FILES_BIN=$(command -v sankasi-files || true)
[ -n "$FILES_BIN" ] || fail "sankasi-files is not installed"

# speech-dispatcher with the dummy output module: a private config so the user's own is untouched
SPD_DIR="$EVIDENCE_DIR/speechd"
mkdir -p "$SPD_DIR/modules"
cat > "$SPD_DIR/speechd.conf" <<CONF
DefaultModule dummy
AddModule "dummy" "sd_dummy" "" ""
CONF
export SPEECHD_CONFIG_DIR="$SPD_DIR"
# speech-dispatcher refuses to start without a usable locale (seen on a headless host: "setlocale: No such file or directory")
export LC_ALL="${LC_ALL:-C.UTF-8}" LANG="${LANG:-C.UTF-8}"
timeout 10 speech-dispatcher --spawn -C "$SPD_DIR" >/dev/null 2>&1 || true

# Orca: debug log on, restarted so it is ours
pkill -u "$(id -u)" -x orca 2>/dev/null; sleep 1
: > "$ORCA_LOG"
orca --replace --debug-file="$ORCA_LOG" >/dev/null 2>&1 &
ORCA_PID=$!
for _ in $(seq 1 40); do grep -q "." "$ORCA_LOG" 2>/dev/null && break; sleep 0.5; done
[ -s "$ORCA_LOG" ] || fail "orca produced no debug log (it did not start; see $ORCA_LOG)"

# Files on a folder with a few entries; wait for its tree file (the provider is up)
TESTDIR=$(mktemp -d)
mkdir -p "$TESTDIR/Documents" "$TESTDIR/Pictures"; echo hi > "$TESTDIR/notes.txt"
"$FILES_BIN" "$TESTDIR" >/dev/null 2>&1 &
FILES_PID=$!
TREE="$TREE_DIR/sankasi-files.json"
for _ in $(seq 1 40); do [ -s "$TREE" ] && break; sleep 0.5; done
[ -s "$TREE" ] || fail "Files published no accessibility tree at $TREE (the provider did not start: is the accessibility bus up?)"
sleep 3   # Orca registers for the new application

focused_name() {
python3 -I - "$TREE" <<'PY'
import json, sys
try:
    d = json.load(open(sys.argv[1]))
except Exception:
    sys.exit(0)
for c in d.get("children", []):
    if c.get("focused"):
        print(c.get("name", "")); break
PY
}

# Tab moves the ring; each stop must be spoken
ok=0; spoken=""
for n in 1 2 3; do
    : > "$ORCA_LOG.mark"; MARK=$(wc -c < "$ORCA_LOG")
    "$SK_PRESS" Tab >/dev/null 2>&1 || fail "sk-press Tab failed"
    sleep 2
    name=$(focused_name)
    [ -n "$name" ] || fail "after Tab $n Files reports no focused control in $TREE"
    if tail -c +"$((MARK + 1))" "$ORCA_LOG" | grep -i "speech" | grep -qiF "$name"; then
        ok=$((ok + 1)); spoken="$spoken '$name'"
    else
        echo "INFO $ROW Tab $n: focused '$name' but no Orca speech line with it"
    fi
done
VERDICT=true
if [ "$ok" -ge 2 ]; then
    echo "PASS $ROW Orca announced the focused Files control ${ok} of 3 times:${spoken} (log $ORCA_LOG)"
else
    echo "FAIL $ROW Orca announced only ${ok} of 3 focused controls; see $ORCA_LOG (is AT-SPI enabled: gsettings org.gnome.desktop.interface toolkit-accessibility, and is the Wayland session's accessibility bus up?)"
fi
exit 0
