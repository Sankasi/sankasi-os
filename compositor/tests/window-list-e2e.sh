#!/bin/sh
# DP9 window list end to end (no GPU, no seat): the real compositor and the engine's Wayland host
# (engine/src/window_list.rs). Two app windows are open; the overview package (apps/overview) asks windows.list.
#   1. As the session starts it (compositor-panels --with-compositor: the shell broker, CG11), the desktop's own
#      surfaces are the trusted clients; an overview started as any app is started (an ordinary window: it may not
#      have a layer surface either) is not one, and gets no windows.
#   2. Without a broker (a desktop whose compositor-panels predates CG11: every client is treated as before), the
#      overview lists both windows by app id and title, through ext_foreign_toplevel_list_v1.
# Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/window-list-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
P=/var/lib/sankasi/packages
mkdir -p "$P"
# S3: the session starts only an install signed by a key it trusts: signed copies, as the registry leaves them, and that
# test key trusted (tests/signed_install.py)
sign() {   # $1 the app folder, $2 where it is installed
    PYTHONPATH="$R" python3 -c 'import sys; from tests.signed_install import sign_copy; sign_copy(sys.argv[1], sys.argv[2])' "$1" "$2"
}
TRUSTED=$(PYTHONPATH="$R" python3 -c 'from tests.signed_install import PLATFORM_KEY; print(PLATFORM_KEY)')
# a HOME of its own below must not take away this user's Python packages (cryptography checks the signatures)
USERBASE=$(python3 -c 'import site; print(site.getuserbase())')
export SANKASI_TRUSTED_SIGNING_KEY="$TRUSTED" PYTHONUSERBASE="${PYTHONUSERBASE:-$USERBASE}"
sign "$R/apps/top-bar" "$P/org.sankasi.top-bar"
UI="$R/engine/target/debug/sankasi-ui"
COMP="$R/compositor/target/debug/sankasi-compositor"
export SANKASI_NO_LIBSEAT=1 RUST_LOG=info WAYLAND_DISPLAY=wayland-0 PATH="$R/engine/target/debug:$PATH" PYTHONPATH="$R/shell:$R" \
    SANKASI_RECONNECT_S=0

run() {   # $1 name, $2 how the compositor starts (broker | plain); prints the overview's windows
    o="$OUT/$1"
    mkdir -p "$o/home/.config/sankasi" "$o/run"
    printf '{"schema": 1, "dock": {"use_package_dock": false}}\n' > "$o/home/.config/sankasi/layout.json"
    export HOME="$o/home" XDG_RUNTIME_DIR="$o/run"
    if [ "$2" = broker ]; then
        # as installed (/usr/lib/sankasi/compositor-panels): a script, since --with-compositor starts itself again
        printf '#!/usr/bin/python3\nimport sys\nfrom sankasi_shell.compositor_panels import main\nsys.exit(main())\n' > "$OUT/compositor-panels"
        chmod +x "$OUT/compositor-panels"
        timeout 240 "$OUT/compositor-panels" --with-compositor "$COMP" > "$o/compositor.log" 2>&1 &
    else
        timeout 240 "$COMP" > "$o/compositor.log" 2>&1 &
    fi
    i=0; while [ ! -S "$o/run/wayland-0" ] && [ $i -lt 120 ]; do sleep 0.25; i=$((i+1)); done
    if [ "$2" = broker ]; then
        n=0; until sed 's/\x1b\[[0-9;]*m//g' "$o/compositor.log" | grep -q 'kind=TopBar'; do
            n=$((n+1)); [ $n -gt 480 ] && { echo "FAIL ($1): the trusted top bar never came"; return 1; }; sleep 0.25; done
    fi
    for a in calculator notes; do
        timeout 200 "$UI" wl --app "$R/apps/$a" --size 480x360 > "$o/$a.log" 2>&1 &
    done
    n=0; until [ "$(sed 's/\x1b\[[0-9;]*m//g' "$o/compositor.log" | grep -c 'created WindowState for new toplevel')" -ge 2 ]; do
        n=$((n+1)); [ $n -gt 480 ] && { echo "FAIL ($1): the two app windows never came"; return 1; }; sleep 0.25; done
    sleep 3
    # an app's client: with the broker on it may not have a layer surface (CG11), so it opens as an ordinary window
    if [ "$2" = broker ]; then role=""; else role="--role overlay --layer top --anchor top,bottom,left,right --exclusive 0"; fi
    timeout 120 "$UI" wl --app "$R/apps/overview" $role --exit-after-ms 12000 --dump-data "$o/overview.json" \
        > "$o/overview.log" 2>&1 || true
    python3 -c "import json,sys; print(json.dumps(sorted((w['app_id'], w['title']) for w in json.load(open(sys.argv[1]))['data'].get('windows', []))))" \
        "$o/overview.json"
}

fail=0
got=$(run broker broker) || fail=1
echo "with the broker, an overview started as an app sees: $got"
[ "$got" = "[]" ] || { echo "FAIL: an app saw other apps' windows"; fail=1; }
got=$(run plain plain) || fail=1
echo "without a broker, the overview sees: $got"
case "$got" in
    *'"org.sankasi.calculator", "Calculator"'*'"org.sankasi.notes", "Notes"'*) echo "ok   both windows, by app id and title" ;;
    *) echo "FAIL: the overview did not get the open windows"; fail=1 ;;
esac
[ $fail = 0 ] && echo "PASS window list e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
