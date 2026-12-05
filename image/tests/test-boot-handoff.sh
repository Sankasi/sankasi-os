#!/usr/bin/env bash
# Tests of the boot hand-off tooling without a boot: the logging wrapper (image/libexec/sankasi-plymouth-handoff) with a fake plymouth
# and logger, and tools/pc3/check-boot-handoff.sh against a fake journalctl carrying a good boot and each way a boot can go wrong.
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
fail() { echo "FAIL: $1"; exit 1; }

# ---- the wrapper ----
cat > "$T/plymouth" <<'P'
#!/bin/sh
echo "$@" >> "$FAKE_LOG_DIR/plymouth.calls"; exit "${FAKE_RC:-0}"
P
cat > "$T/logger" <<'P'
#!/bin/sh
echo "$@" >> "$FAKE_LOG_DIR/logger.calls"
P
chmod +x "$T/plymouth" "$T/logger"
export FAKE_LOG_DIR="$T"
W="$REPO_ROOT/image/libexec/sankasi-plymouth-handoff"
SANKASI_PLYMOUTH_BIN="$T/plymouth" SANKASI_HANDOFF_LOGGER="$T/logger" SANKASI_HANDOFF_WHO=greetd sh "$W" deactivate || fail "wrapper deactivate"
SANKASI_PLYMOUTH_BIN="$T/plymouth" SANKASI_HANDOFF_LOGGER="$T/logger" SANKASI_HANDOFF_WHO=compositor sh "$W" quit --retain-splash || fail "wrapper quit"
[ "$(cat "$T/plymouth.calls")" = "$(printf 'deactivate\nquit --retain-splash')" ] || fail "plymouth got: $(cat "$T/plymouth.calls")"
grep -q -- "-t sankasi-plymouth-handoff -p daemon.info deactivate begin by=greetd" "$T/logger.calls" || fail "no begin line: $(cat "$T/logger.calls")"
grep -q "quit --retain-splash end rc=0 by=compositor" "$T/logger.calls" || fail "no end line"
FAKE_RC=3 SANKASI_PLYMOUTH_BIN="$T/plymouth" SANKASI_HANDOFF_LOGGER="$T/logger" sh "$W" quit; [ $? = 3 ] || fail "plymouth's exit code is not passed on"
grep -q "quit end rc=3 by=unknown" "$T/logger.calls" || fail "a failure is logged with its code"
SANKASI_PLYMOUTH_BIN="$T/none" SANKASI_HANDOFF_LOGGER="$T/logger" sh "$W" deactivate; [ $? = 127 ] || fail "a missing plymouth is 127, not a crash"
sh "$W" bogus 2>/dev/null; [ $? = 2 ] || fail "an unknown word is refused"
SANKASI_PLYMOUTH_BIN="$T/plymouth" SANKASI_HANDOFF_LOGGER="$T/nologger" sh "$W" deactivate || fail "a missing logger must not break the hand-off"
echo "PASS: hand-off wrapper"

# ---- the check, against a fake journalctl ----
mkdir -p "$T/bin" "$T/home/.local/state/sankasi"
cat > "$T/bin/journalctl" <<'J'
#!/bin/sh
case " $* " in
  *" -t sankasi-plymouth-handoff "*) cat "$FAKE_WRAP" ;;
  *) cat "$FAKE_ALL" ;;
esac
J
chmod +x "$T/bin/journalctl"
H=deb
good_wrap() { cat <<L
2026-11-26T11:20:41.100000-07:00 $H sankasi-plymouth-handoff[501]: deactivate begin by=greetd
2026-11-26T11:20:41.180000-07:00 $H sankasi-plymouth-handoff[501]: deactivate end rc=0 by=greetd
2026-11-26T11:20:43.020000-07:00 $H sankasi-plymouth-handoff[777]: quit --retain-splash begin by=compositor
2026-11-26T11:20:43.090000-07:00 $H sankasi-plymouth-handoff[777]: quit --retain-splash end rc=0 by=compositor
L
}
good_all() { cat <<L
2026-11-26T11:20:41.600000-07:00 $H sankasi-compositor[700]: INFO boot hand-off: a splash is up, holding the first frame for the greeter's
2026-11-26T11:20:42.700000-07:00 $H sankasi-greeter[710]: SANKASI_GREETER_BOOT_FADE splash-frame-presented 1920x1080
2026-11-26T11:20:42.710000-07:00 $H sankasi-compositor[700]: INFO boot hand-off: hold over (a window drew) after 1110 ms
2026-11-26T11:20:43.000000-07:00 $H sankasi-compositor[700]: INFO boot hand-off: first frame presented, asked Plymouth to quit and keep its last frame
L
}
run() {  # $1 = wrap file, $2 = all file; prints the verdict line
    FAKE_WRAP="$1" FAKE_ALL="$2" HOME="$T/home" PATH="$T/bin:$PATH" bash "$REPO_ROOT/tools/pc3/check-boot-handoff.sh" 2>&1 | sed -n 1p
}
good_wrap > "$T/w.good"; good_all > "$T/a.good"
v=$(run "$T/w.good" "$T/a.good"); case "$v" in "PASS boot-handoff "*"splash held frozen 1840 ms"*"held its first frame 1110 ms"*"+1520 ms after the deactivate"*) ;; *) fail "good boot: $v" ;; esac
check_fail() {  # $1 = name, $2 = expected text in the verdict, then the wrap/all files
    v=$(run "$3" "$4"); case "$v" in "FAIL boot-handoff "*"$2"*) ;; *) fail "$1: $v" ;; esac
}
: > "$T/empty"
check_fail "no wrapper lines" "no sankasi-plymouth-handoff lines" "$T/empty" "$T/a.good"
grep -v "deactivate" "$T/w.good" > "$T/w.nodeact"; check_fail "no deactivate" "no 'plymouth deactivate" "$T/w.nodeact" "$T/a.good"
sed 's/deactivate end rc=0/deactivate end rc=1/' "$T/w.good" > "$T/w.deactfail"; check_fail "deactivate failed" "deactivate failed" "$T/w.deactfail" "$T/a.good"
grep -v "quit" "$T/w.good" > "$T/w.noquit"; check_fail "no quit" "no 'plymouth quit --retain-splash'" "$T/w.noquit" "$T/a.good"
sed 's/by=compositor/by=safety-net/' "$T/w.good" > "$T/w.net"; check_fail "safety net" "safety net quit Plymouth" "$T/w.net" "$T/a.good"
sed 's/11:20:43.020000/11:20:41.150000/' "$T/w.good" > "$T/w.early"; check_fail "quit before deactivate end" "came BEFORE the deactivate finished" "$T/w.early" "$T/a.good"
grep -v "holding the first frame" "$T/a.good" > "$T/a.nohold"; check_fail "no hold" "did not hold its first frame" "$T/w.good" "$T/a.nohold"
sed 's/(a window drew) after 1110/(timeout) after 1500/' "$T/a.good" > "$T/a.timeout"; check_fail "hold timeout" "hold ran out before the greeter drew" "$T/w.good" "$T/a.timeout"
grep -v "asked Plymouth to quit" "$T/a.good" > "$T/a.noask"; check_fail "no compositor quit line" "no 'first frame presented, asked Plymouth to quit'" "$T/w.good" "$T/a.noask"
grep -v SANKASI_GREETER_BOOT_FADE "$T/a.good" > "$T/a.nogreeter"
v=$(run "$T/w.good" "$T/a.nogreeter"); case "$v" in "PASS boot-handoff "*"no greeter splash-replica marker"*) ;; *) fail "no greeter marker is a note, not a failure: $v" ;; esac
printf '%s\n' "2026-11-26T11:20:41.100000-07:00 $H sankasi-plymouth-handoff[501]: quit begin by=greetd" "2026-11-26T11:20:41.180000-07:00 $H sankasi-plymouth-handoff[501]: quit end rc=0 by=greetd" > "$T/w.plain"
v=$(run "$T/w.plain" "$T/a.nogreeter"); case "$v" in "PASS boot-handoff "*"plainly before its VT switch"*) ;; *) fail "plain greetd quit: $v" ;; esac
echo "PASS: boot hand-off check"
