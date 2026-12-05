#!/bin/sh
# The launcher closes as a person closes it (owner PC 0.1.2611071004: its X did not close it, and after a press there
# Escape did nothing until the launcher was reopened). The real compositor, headless, with the package top bar up and
# the package launcher started as the shared toggle starts it; presses and keys go in through the compositor's own
# input handler (SANKASI_TEST_KEYS), so they reach the launcher's layer surface as a mouse and keyboard would:
#   1. a press on the X closes it;
#   2. the pointer rests on the X until its tooltip shows, then presses: it closes;
#   3. a press on empty space, then Escape: it closes (the search keeps the keys: `keep_focus`);
#   4. a press on empty space, a letter, Escape (clears the search), Escape: it closes;
#   5. with a maximised app window behind it (the X then lies over the window's title bar, as on the owner PC): a press
#      on the X closes it and starts no title bar drag on the window (e3 bf7e03d9dc; the PC's 0.1.2611071004 predates
#      it: there the press dragged and focused the window, so the X did nothing and Escape then went to the app);
#   6. with that window behind it, a press on empty space over the window, then Escape: it closes.
# Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/launcher-close-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d /tmp/sankasi-e2e.XXXX)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
UI="$R/engine/target/debug/sankasi-ui"
COMP="${SANKASI_E2E_COMPOSITOR:-$R/compositor/target/debug/sankasi-compositor}"   # another build to compare
"$UI" wl --help 2>&1 | grep -q 'usage: sankasi-ui shot' && { echo "FAIL: $UI has no Wayland host (build it with --features wayland)"; exit 1; }
CMD=$(PYTHONPATH="$R/shell" python3 -c "import shlex, sys; from sankasi_shell.compositor_panels import surface_command; \
print(shlex.join(surface_command('launcher', sys.argv[1], engine=sys.argv[2])))" "$R/apps/launcher" "$UI")

# where the X is: the launcher covers the 1920x1080 output; since DK10 its panel is centred and 2/3 of the output wide
# (1286 px), and the X is the header's last control, after the more menu (engine/tests/launcher_dk9.rs lays it out)
X=1560; Y=68

run() {   # $1 name, $2 SANKASI_TEST_KEYS, $3 "window" for an app window behind; prints "closed" or "open"
    o="$OUT/$1"
    mkdir -p "$o/home/.config/sankasi" "$o/run" "$o/state"
    (
        export HOME="$o/home" XDG_RUNTIME_DIR="$o/run" XDG_STATE_HOME="$o/state" SANKASI_NO_LIBSEAT=1 RUST_LOG=info \
            SANKASI_TEST_KEYS="$2" SANKASI_APPS_DIR="$R/apps" SANKASI_PACKAGES_DIR=/var/lib/sankasi/packages
        timeout 22 "$COMP" > "$o/compositor.log" 2>&1 &
        i=0; while [ ! -S "$o/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
        WAYLAND_DISPLAY=wayland-0 timeout 21 "$UI" wl --role panel --height 44 --app "$R/apps/top-bar" > "$o/bar.log" 2>&1 &
        sleep 3
        if [ "${3:-}" = window ]; then
            WAYLAND_DISPLAY=wayland-0 timeout 21 "$UI" wl --app "$R/apps/calculator" --maximize > "$o/window.log" 2>&1 &
            sleep 4
        fi
        start=$(date +%s)
        if WAYLAND_DISPLAY=wayland-0 SANKASI_KEYLOG=1 timeout 16 sh -c "exec $CMD" > "$o/launcher.log" 2>&1; then
            echo "closed after $(( $(date +%s) - start ))s"
        else
            echo "open"
        fi
        wait || true
    )
}

fail=0
check() {   # $1 what, $2 name, $3 keys, $4 "window"
    got=$(run "$2" "$3" "${4:-}")
    case "$got" in
        closed*) echo "ok   $1 ($got)" ;;
        *) echo "FAIL: $1: the launcher stayed open (logs in $OUT/$2)"; fail=1 ;;
    esac
}
check "a press on the X closes it" x "9000:click=$X,$Y"
check "the X closes with its tooltip showing" x-tip "8000:move=$X,$Y;10000:click=$X,$Y"
check "a press on empty space, then Escape, closes it" empty-esc "9000:click=300,700;11000:1"
check "a press on empty space, a letter, Escape, Escape closes it" empty-type "9000:click=300,700;10000:46;11000:1;12000:1"
check "with an app window behind it, a press on the X closes it" x-window "12000:click=$X,$Y" window
check "with an app window behind it, a press on empty space, then Escape, closes it" empty-window "12000:click=300,700;14000:1" window
for c in x-window empty-window; do
    sed 's/\x1b\[[0-9;]*m//g' "$OUT/$c/compositor.log" | grep -q 'new_toplevel' || { echo "FAIL ($c): no app window was behind the launcher"; fail=1; }
    sed 's/\x1b\[[0-9;]*m//g' "$OUT/$c/compositor.log" | grep -q 'titlebar drag begin' && { echo "FAIL ($c): the press dragged the window behind the launcher"; fail=1; }
    grep -q 'wl_pointer.press' "$OUT/$c/window.log" && { echo "FAIL ($c): the window behind the launcher got the press"; fail=1; }
done
grep -q 'tip shown "Close"' "$OUT/x-tip/launcher.log" || { echo "FAIL: the X's tooltip never showed"; fail=1; }
[ $fail = 0 ] && echo "PASS launcher close e2e ($OUT)" || exit 1
