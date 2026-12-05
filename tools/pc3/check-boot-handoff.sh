#!/usr/bin/env bash
# check-boot-handoff: the Plymouth -> compositor hand-off of THIS boot, read back from the journal (BL888, BL898, BL905).
#
# Run on the test machine over ssh as user sankasi after a reboot (it reads the journal of the current boot; no input, no screen, no lock).
# The pieces, in the order they must happen:
#   1. greetd.service ExecStartPre runs `sankasi-plymouth-handoff deactivate` (Plymouth stops drawing, the splash stays lit):
#      journal lines "deactivate begin/end rc=0 by=greetd" (tag sankasi-plymouth-handoff);
#   2. the compositor starts, sees plymouthd and holds its own first frame: "boot hand-off: a splash is up, holding the first frame...";
#   3. the greeter presents the splash replica: "SANKASI_GREETER_BOOT_FADE splash-frame-presented WxH" (only at boot, Reduce Motion off);
#   4. the compositor ends the hold: "boot hand-off: hold over (a window drew) after N ms" ("timeout" = the greeter was too late);
#   5. after its first presented frame it runs `quit --retain-splash`: "boot hand-off: first frame presented, asked Plymouth to quit
#      ..." and the wrapper's "quit --retain-splash begin/end rc=0 by=compositor" lines ("by=safety-net" = the 25 s fallback did it);
#   6. plymouthd is gone afterwards (no /run/plymouth/pid, no process).
# The verdict line reports the gaps in milliseconds: deactivate end -> quit begin (the time the splash was held frozen, with
# nobody drawing), the hold, and deactivate -> greeter splash frame. FAIL names the first thing out of order or missing.
#
# Reads the journal with journalctl (the user may need to be in adm/systemd-journal; falls back to `sudo -n`), and the compositor
# lines also from ~/.local/state/sankasi/session.log when the journal has none. Evidence: the matched lines, in
# ~/.local/state/sankasi/evidence/boot-handoff-<time>.txt. Outputs exactly one line: PASS boot-handoff <evidence> ... or FAIL boot-handoff <reason>.
# Rule 17: nothing here closes a pipe early (no head/grep -q/-m1 behind a pipe under pipefail).

set -uo pipefail
ROW="boot-handoff"
EVID_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
mkdir -p "$EVID_DIR"
EVID="$EVID_DIR/boot-handoff-$(date +%Y%m%d-%H%M%S).txt"
fail() { echo "FAIL $ROW $1"; [ -s "$EVID" ] && echo "(evidence: $EVID)" >> /dev/null; exit 0; }

jc() { journalctl -b 0 --no-pager -o short-iso-precise "$@" 2>/dev/null || sudo -n journalctl -b 0 --no-pager -o short-iso-precise "$@" 2>/dev/null; }
strip() { sed 's/\x1b\[[0-9;]*m//g'; }

# the wrapper's lines (tag sankasi-plymouth-handoff), then every journal line that carries one of the other markers
WRAP=$(jc -t sankasi-plymouth-handoff | strip)
ALL=$(jc | strip)
MARK=$(printf '%s\n' "$ALL" | grep -E "boot hand-off:|SANKASI_GREETER_BOOT_FADE" | sed -n 'p')
if ! printf '%s\n' "$MARK" | grep "boot hand-off:" >/dev/null && [ -f "$SESSION_LOG" ]; then
    # the compositor's own log, scoped to its last start (the log is large: whole-file grep for the start line, then a bounded read)
    START=$(grep -an "SC4 exec_boottime_ms=" "$SESSION_LOG" | tail -1 | cut -d: -f1) || true
    [ -n "$START" ] && MARK=$(printf '%s\n' "$MARK"; sed -n "${START},$((START + 99999))p;$((START + 100000))q" "$SESSION_LOG" | strip | grep "boot hand-off:")
fi
{ echo "# wrapper lines"; printf '%s\n' "$WRAP"; echo "# markers"; printf '%s\n' "$MARK"; } > "$EVID"

[ -n "$WRAP" ] || fail "no sankasi-plymouth-handoff lines in this boot's journal: the greetd drop-in did not run the wrapper (sankasi-desktop not updated, or the journal is not readable by this user)"

# ISO timestamp (first field) of the first line matching a pattern -> epoch milliseconds; empty when there is no such line
ts_ms() {  # $1 = text, $2 = pattern
    local line t
    line=$(printf '%s\n' "$1" | grep -E "$2" | sed -n 1p) || true
    [ -n "$line" ] || return 0
    t=$(printf '%s' "$line" | cut -d' ' -f1)
    date -d "$t" +%s%3N 2>/dev/null || true
}
ts_ms_last() {
    local line t
    line=$(printf '%s\n' "$1" | grep -E "$2" | tail -1) || true
    [ -n "$line" ] || return 0
    t=$(printf '%s' "$line" | cut -d' ' -f1)
    date -d "$t" +%s%3N 2>/dev/null || true
}

# BL930: greetd now quits Plymouth plainly before its VT switch (a deactivated Plymouth kept tty1 in graphics mode and greetd never
# started the session on the test machine); the compositor's later retain-splash quit then finds nothing to do. That is the shipped design.
if printf '%s\n' "$WRAP" | grep -E "quit end rc=0 by=greetd" >/dev/null && ! printf '%s\n' "$WRAP" | grep -E "deactivate begin" >/dev/null; then
    S_ALL=$(printf '%s\n%s\n' "$WRAP" "$MARK" | grep -E "session opened|greetd" | sed -n 1p) || true
    if [ -e /run/plymouth/pid ] && [ -d "/proc/$(cat /run/plymouth/pid 2>/dev/null || echo 0)" ]; then fail "plymouthd is still running after the hand-off"; fi
    echo "PASS $ROW $EVID greetd quit Plymouth plainly before its VT switch (reliable mode); Plymouth gone"
    exit 0
fi

D_BEGIN=$(ts_ms "$WRAP" "deactivate begin")
D_END=$(ts_ms "$WRAP" "deactivate end rc=")
[ -n "$D_BEGIN" ] && [ -n "$D_END" ] || fail "no 'plymouth deactivate begin/end' lines: greetd did not deactivate Plymouth before the compositor"
printf '%s\n' "$WRAP" | grep -E "deactivate end rc=0" >/dev/null || fail "plymouth deactivate failed: $(printf '%s\n' "$WRAP" | grep 'deactivate end' | sed -n 1p)"

Q_BEGIN=$(ts_ms "$WRAP" "quit --retain-splash begin")
[ -n "$Q_BEGIN" ] || fail "no 'plymouth quit --retain-splash' after the deactivate: Plymouth was never told to go (or was quit without --retain-splash: $(printf '%s\n' "$WRAP" | grep -E ' quit ' | sed -n 1p))"
Q_LINE=$(printf '%s\n' "$WRAP" | grep -E "quit --retain-splash begin" | sed -n 1p)
case "$Q_LINE" in
    *by=safety-net*) fail "the 25 s safety net quit Plymouth, not the compositor: no frame was presented in time ($Q_LINE)" ;;
    *by=compositor*) ;;
    *) fail "quit --retain-splash was run by something other than the compositor: $Q_LINE" ;;
esac
printf '%s\n' "$WRAP" | grep -E "quit --retain-splash end rc=0" >/dev/null || fail "plymouth quit --retain-splash failed: $(printf '%s\n' "$WRAP" | grep 'quit --retain-splash end' | sed -n 1p)"
[ "$Q_BEGIN" -ge "$D_END" ] || fail "the quit ($Q_BEGIN) came BEFORE the deactivate finished ($D_END): the screen is blanked before anything has taken it over"

HOLD_LINE=$(printf '%s\n' "$MARK" | grep "boot hand-off: a splash is up, holding the first frame" | sed -n 1p)
[ -n "$HOLD_LINE" ] || fail "the compositor did not hold its first frame: no 'a splash is up' line (Plymouth was not running when the compositor looked at its pid file, so the deactivated splash was already gone, or this compositor predates BL905)"
HOLD_OVER=$(printf '%s\n' "$MARK" | grep "boot hand-off: hold over" | sed -n 1p)
[ -n "$HOLD_OVER" ] || fail "the first-frame hold never ended in the log"
case "$HOLD_OVER" in
    *"(timeout)"*) fail "the compositor's 1.5 s hold ran out before the greeter drew (the screen showed the compositor's own background in between): $HOLD_OVER" ;;
esac
HELD_MS=$(printf '%s\n' "$HOLD_OVER" | sed -n 's/.*after \([0-9][0-9]*\) ms.*/\1/p')
printf '%s\n' "$MARK" | grep "boot hand-off: first frame presented, asked Plymouth to quit" >/dev/null || fail "no 'first frame presented, asked Plymouth to quit' line from the compositor"

G_MS=$(ts_ms "$MARK" "SANKASI_GREETER_BOOT_FADE splash-frame-presented")
G_NOTE=""
if [ -n "$G_MS" ]; then
    [ "$G_MS" -ge "$D_END" ] || fail "the greeter's splash frame ($G_MS) is older than the deactivate ($D_END)"
    G_NOTE=" greeter splash frame +$((G_MS - D_END)) ms after the deactivate;"
else
    G_NOTE=" no greeter splash-replica marker (Reduce Motion, or not a fresh boot, or a greeter without BL905);"
fi

# plymouthd gone
if [ -e /run/plymouth/pid ] && [ -d "/proc/$(cat /run/plymouth/pid 2>/dev/null || echo 0)" ]; then
    fail "plymouthd is still running after the hand-off"
fi
PS=$(ps -eo comm= 2>/dev/null | grep -x plymouthd) || true
[ -z "$PS" ] || fail "a plymouthd process is still running after the hand-off"

GAP=$((Q_BEGIN - D_END))
DEACT=$((D_END - D_BEGIN))
echo "PASS $ROW $EVID deactivate took ${DEACT} ms; splash held frozen ${GAP} ms (deactivate end -> quit --retain-splash by the compositor); compositor held its first frame ${HELD_MS} ms until the greeter's window;${G_NOTE} Plymouth gone"
exit 0
