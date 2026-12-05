#!/bin/sh
# The launcher opens from the real session chain (owner PC 0.1.2611070630: clicking the top bar's logo did nothing,
# `compositor-panels toggle launcher` printed "opened" and no window came; run by hand the launcher said "compositor has
# no wlr-layer-shell"). No GPU, no seat. The installed scripts run as they are: sankasi-session execs compositor-supervise,
# which runs compositor-panels --with-compositor, which makes the shell broker (CG11) and execs the real compositor.
# Their absolute paths are pointed at this build (sed over a copy of sankasi-session), and nothing else is changed.
# Then:
#   1. the top bar comes, on a trusted connection; the layer shell filter is on from start-up (DG14);
#   2. a launcher started by hand on wayland-0 is refused layer shell (the filter is what CG11 says it is);
#   3. `compositor-panels toggle launcher` from a shell with no broker (as the top bar's logo, Control Centre and bell
#      run it through launcher.toggle, and as it is run by hand) prints "opened", and the launcher's layer surface
#      appears and stays; a second toggle closes it;
#      the same for the Control Centre and the notification centre;
#   4. the top bar has WAYLAND_DISPLAY, so what it opens (Help, through sankasi-open and ciy/run.py's sandbox) can reach
#      the compositor;
#   5. Super+Space, the compositor's own toggle, still opens it.
# Private user + mount namespace, /dev/dri and /dev/input hidden; systemctl is a stub, so no user service is touched.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/session-launcher-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d /tmp/sankasi-e2e.XXXX)}   # short: the toggle socket path must fit AF_UNIX
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
P=/var/lib/sankasi/packages
mkdir -p "$P"
# S3: the session starts only an install signed by a key it trusts: signed copies, as the registry leaves them, and
# that test key trusted (tests/signed_install.py)
for a in top-bar:org.sankasi.top-bar launcher:org.sankasi.launcher quick-panel:org.sankasi.quickpanel \
         notification-centre:org.sankasi.notification-centre; do
    PYTHONPATH="$R" python3 -c 'import sys; from tests.signed_install import sign_copy; sign_copy(sys.argv[1], sys.argv[2])' \
        "$R/apps/${a%%:*}" "$P/${a#*:}"
done
TRUSTED=$(PYTHONPATH="$R" python3 -c 'from tests.signed_install import PLATFORM_KEY; print(PLATFORM_KEY)')
# a HOME of its own below must not take away this user's Python packages (cryptography checks the signatures)
USERBASE=$(python3 -c 'import site; print(site.getuserbase())')
UI="$R/engine/target/debug/sankasi-ui"
COMP="$R/compositor/target/debug/sankasi-compositor"
for b in "$UI" "$COMP"; do [ -x "$b" ] || { echo "FAIL: build $b first"; exit 1; }; done

# the installed files, at a root of their own
ROOT="$OUT/root"
mkdir -p "$ROOT/usr/lib/sankasi" "$ROOT/usr/bin" "$OUT/bin"
cp "$R/image/files/usr/lib/sankasi/compositor-supervise" "$ROOT/usr/lib/sankasi/"
# as image/build-deb.sh installs it
printf '#!/usr/bin/python3\nimport sys\nfrom sankasi_shell.compositor_panels import main\nsys.exit(main())\n' \
    > "$ROOT/usr/lib/sankasi/compositor-panels"
ln -s "$COMP" "$ROOT/usr/bin/sankasi-compositor"
sed -e "s#/usr/lib/sankasi/#$ROOT/usr/lib/sankasi/#g" -e "s#/usr/bin/sankasi-compositor#$ROOT/usr/bin/sankasi-compositor#g" \
    "$R/image/files/usr/bin/sankasi-session" > "$OUT/sankasi-session"
printf '#!/bin/sh\nexit 1\n' > "$OUT/bin/systemctl"
chmod +x "$ROOT/usr/lib/sankasi/"* "$OUT/sankasi-session" "$OUT/bin/systemctl"
PANELS="$ROOT/usr/lib/sankasi/compositor-panels"

mkdir -p "$OUT/home/.config/sankasi" "$OUT/run"
printf '{"schema": 1, "dock": {"use_package_dock": false}}\n' > "$OUT/home/.config/sankasi/layout.json"
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 RUST_LOG=info \
    SANKASI_TRUSTED_SIGNING_KEY="$TRUSTED" PYTHONUSERBASE="${PYTHONUSERBASE:-$USERBASE}" \
    PATH="$OUT/bin:$R/engine/target/debug:$PATH" PYTHONPATH="$R/shell:$R" SANKASI_COMPOSITOR_PANELS="$PANELS" \
    SANKASI_TEST_KEYS=""
unset WAYLAND_DISPLAY WAYLAND_SOCKET SANKASI_SHELL_FD 2>/dev/null || true
LOG="$OUT/home/.local/share/sddm/wayland-session.log"
plain() { sed 's/\x1b\[[0-9;]*m//g' "$LOG" 2>/dev/null; }
until_log() {   # $1 pattern, $2 count, $3 tries of 0.25 s
    n=0; until [ "$(plain | grep -c "$1")" -ge "$2" ]; do n=$((n+1)); [ $n -gt "$3" ] && return 1; sleep 0.25; done
}

timeout 300 "$OUT/sankasi-session" &
session=$!
fail=0
until_log 'kind=TopBar' 1 480 || { echo "FAIL: the top bar never came"; fail=1; }
# DG14: in a session (sankasi-session handed the compositor its broker) the filter is on from start-up
until_log "layer shell is the desktop's surfaces' alone from the start" 1 40 \
    || { echo "FAIL: the layer shell filter was not on from the start"; fail=1; }
export WAYLAND_DISPLAY=wayland-0
sleep 2

# 2. by hand on wayland-0: refused
timeout 20 "$UI" wl --role overlay --anchor top,bottom,left,right --kbd exclusive --app "$P/org.sankasi.launcher" \
    --exit-after-ms 3000 > "$OUT/by-hand.log" 2>&1 || true
grep -q 'no wlr-layer-shell' "$OUT/by-hand.log" && echo "ok   a launcher started by hand on wayland-0 gets no layer shell" \
    || { echo "FAIL: a client of wayland-0 got layer shell: the filter is off"; fail=1; }

# 3. the toggle, from a shell with no broker
before=$(plain | grep -c 'layer surface first commit' || true)
got=$(timeout 30 "$PANELS" toggle launcher 2>>"$OUT/toggle.log" || true)
echo "toggle launcher: $got"
[ "$got" = opened ] || { echo "FAIL: toggle said $got"; fail=1; }
until_log 'layer surface first commit' $((before + 1)) 120 \
    && echo "ok   the launcher's layer surface is on screen" \
    || { echo "FAIL: no launcher surface after the toggle"; fail=1; }
sleep 2
pid=$(cat "$XDG_RUNTIME_DIR/sankasi/surfaces/launcher.pid" 2>/dev/null || echo 0)
if [ "$pid" != 0 ] && kill -0 "$pid" 2>/dev/null; then echo "ok   the launcher (pid $pid) is still running"
else echo "FAIL: the launcher exited"; fail=1; fi
got=$(timeout 30 "$PANELS" toggle launcher 2>>"$OUT/toggle.log" || true)
[ "$got" = closed ] && echo "ok   a second toggle closes it" || { echo "FAIL: second toggle said $got"; fail=1; }

# 3b. the top bar's Control Centre and bell go the same way
for s in control-centre notification-centre; do
    before=$(plain | grep -c 'layer surface first commit' || true)
    got=$(timeout 30 "$PANELS" toggle $s 2>>"$OUT/toggle.log" || true)
    if [ "$got" = opened ] && until_log 'layer surface first commit' $((before + 1)) 120; then
        echo "ok   $s opens from a shell with no broker"
    else
        echo "FAIL: $s: toggle said $got, surface: $(tail -2 "$XDG_RUNTIME_DIR/sankasi/surfaces/$s.log" 2>/dev/null)"; fail=1
    fi
    timeout 30 "$PANELS" toggle $s > /dev/null 2>&1 || true
done

# 4. the top bar keeps WAYLAND_DISPLAY for what it opens (read from /proc, by its own command line)
python3 - <<'PY' || fail=1
import os, sys
for p in os.listdir("/proc"):
    if not p.isdigit():
        continue
    try:
        cmd = open(f"/proc/{p}/cmdline", "rb").read().split(b"\0")
        env = open(f"/proc/{p}/environ", "rb").read().split(b"\0")
    except OSError:
        continue
    if any(c.endswith(b"org.sankasi.top-bar") for c in cmd):
        if b"WAYLAND_DISPLAY=wayland-0" in env:
            print("ok   the top bar has WAYLAND_DISPLAY for the apps it opens")
            sys.exit(0)
        sys.exit("FAIL: the top bar has no WAYLAND_DISPLAY: Help and every app it opens get no Wayland socket")
sys.exit("FAIL: no top bar process")
PY

# 5. Super+Space, the compositor's own toggle
before=$(plain | grep -c 'layer surface first commit' || true)
timeout 40 python3 "$R/tools/sankasi-keys" --compositor super+space > "$OUT/keys.log" 2>&1 || true
until_log 'layer surface first commit' $((before + 1)) 120 \
    && echo "ok   Super+Space opens it too" || { echo "FAIL: Super+Space did not open the launcher (see $OUT/keys.log)"; fail=1; }

kill -TERM $session 2>/dev/null || true
wait $session 2>/dev/null || true
[ $fail = 0 ] && echo "PASS session launcher e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
