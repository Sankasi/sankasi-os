#!/bin/sh
# Alt+Tab, window snapping and Super, end to end (no GPU, no seat): the real compositor, headless, with the top bar
# and dock packages started as sankasi-session starts them (compositor_panels), three app windows opened from their
# installed packages, and the keys sent by tools/sankasi-keys (--compositor: the compositor's own input handler, the
# one libinput's keys go through; on the PC the same steps go through a real uinput keyboard). What happened is read
# back with `sankasi-keys --state` and checked:
#   - Super+Left / Super+Right snap the focused window to a half of the space under the top bar, Super+Up maximises
#     it there, Super+Down puts it back where it was;
#   - Alt+Tab (Alt held) shows the switcher on the previous window and switches to it when Alt is let go;
#     Alt+Tab+Tab goes one further; Escape cancels;
#   - Super alone opens Ask Sankasi, the org.sankasi.ask package, started through the shared toggle (CG7: the compositor
#     has no bar of its own, whatever layout.json says); Super again closes it.
# Private user + mount namespace, /dev/dri and /dev/input hidden: it cannot touch the real display or input.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/window-keys-e2e.sh [OUT_DIR]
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
for a in top-bar:org.sankasi.top-bar dock:org.sankasi.dock calculator:org.sankasi.calculator notes:org.sankasi.notes \
         clock:org.sankasi.clock ask-sankasi:org.sankasi.ask; do
    sign "$R/apps/${a%%:*}" "$P/${a#*:}"
done
UI="$R/engine/target/debug/sankasi-ui"
KEYS="python3 $R/tools/sankasi-keys"
export PATH="$R/engine/target/debug:$PATH" PYTHONPATH="$R/shell" SANKASI_NO_LIBSEAT=1 RUST_LOG=info \
    WAYLAND_DISPLAY=wayland-0 SANKASI_TEST_KEYS=""
# the shared toggle for on-demand surfaces (Ask Sankasi as a package), as the installed /usr/lib/sankasi/compositor-panels
printf '#!/bin/sh\nPYTHONPATH="%s/shell" exec python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$@"\n' "$R" \
    > "$OUT/compositor-panels"
chmod +x "$OUT/compositor-panels"
export SANKASI_COMPOSITOR_PANELS="$OUT/compositor-panels"

session() {   # $1 name, $2 layout.json, $3 the checks (python reading $OUT/$1/*.json)
    o="$OUT/$1"
    mkdir -p "$o/home/.config/sankasi" "$o/run/sankasi"
    printf '%s\n' "$2" > "$o/home/.config/sankasi/layout.json"
    export HOME="$o/home" XDG_RUNTIME_DIR="$o/run"
    SANKASI_DUMP_FRAME="$o/frame.png" timeout 400 "$R/compositor/target/debug/sankasi-compositor" > "$o/compositor.log" 2>&1 &
    comp=$!
    i=0; while [ ! -S "$o/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
    timeout 390 python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$comp" \
        > "$o/panels.log" 2>&1 &
    for app in org.sankasi.calculator org.sankasi.notes org.sankasi.clock; do
        timeout 390 "$UI" wl --app "$P/$app" --size 640x480 > "$o/$app.log" 2>&1 &
        n=0
        until $KEYS --state 2>/dev/null | python3 -c "import json,sys; d=json.load(sys.stdin); sys.exit(0 if d['focused']=='$app' else 1)" 2>/dev/null; do
            n=$((n+1)); [ $n -gt 120 ] && { echo "FAIL ($1): $app never got a focused window"; return 1; }
            sleep 0.5
        done
    done
    rc=0
    python3 - "$o" "$3" "$R/tools/sankasi-keys" <<'PY' || rc=1
import json, subprocess, sys, time
o, mode, tool = sys.argv[1:4]
fail = []
def keys(*steps, wait=True):
    p = subprocess.Popen([sys.executable, tool, "--compositor", *steps])
    return p.wait() if wait else p
def state():
    r = subprocess.run([sys.executable, tool, "--state"], capture_output=True, text=True)
    try:
        return json.loads(r.stdout) if r.returncode == 0 else None
    except ValueError:
        return None
def until(pred, what, secs=20):
    """Poll the compositor's state until pred holds (a window resize goes through the app: configure, redraw, commit)."""
    end, d = time.monotonic() + secs, None
    while time.monotonic() < end:
        d = state()
        if d and pred(d):
            print("ok   " + what)
            return d
        time.sleep(0.25)
    print("FAIL " + what + f": last state {json.dumps(d)[:600]}")
    fail.append(what)
    return d
win = lambda d, app: next(w for w in d["windows"] if w["app_id"] == app)
geo = lambda w: (w["x"], w["y"], w["w"], w["h"])
st = until(lambda d: [w["app_id"] for w in d["windows"]] == ["org.sankasi.calculator", "org.sankasi.notes", "org.sankasi.clock"],
           "three app windows, the last opened focused") or sys.exit("no state from the compositor")
wa, tb = st["work_area"], st["titlebar"]
print(("ok   " if wa["y"] == 44 else "FAIL ") + f"the work area starts under the 44 px top bar {wa}")
CL = "org.sankasi.clock"
own = geo(win(st, CL))
top = lambda w: wa["y"] + (tb if w["chrome"] else 0)
hgt = lambda w: wa["h"] - (tb if w["chrome"] else 0)
half = wa["w"] // 2
keys("super+left")
until(lambda d: (w := win(d, CL))["snapped"] == "left" and (w["x"], w["y"], w["h"]) == (wa["x"], top(w), hgt(w)) and abs(w["w"] - half) <= 1,
      "Super+Left: the left half of the work area")
keys("super+right")
until(lambda d: (w := win(d, CL))["snapped"] == "right" and abs(w["x"] + w["w"] - (wa["x"] + wa["w"])) <= 1 and abs(w["w"] - half) <= 1 and w["y"] == top(w),
      "Super+Right: the right half")
keys("super+up")
until(lambda d: (w := win(d, CL))["maximized"] and (w["x"], w["y"], w["w"], w["h"]) == (wa["x"], top(w), wa["w"], hgt(w)),
      "Super+Up: maximised over the work area")
keys("super+down")
until(lambda d: not (w := win(d, CL))["maximized"] and w["snapped"] is None and geo(w) == own,
      f"Super+Down: back to its own size and place {own}")
p = keys("down:alt", "tab", "sleep:12", "up:alt", wait=False)
until(lambda d: d["switcher"] is not None and d["switcher"]["index"] == 1 and d["switcher"]["order"][:2] == [CL, "org.sankasi.notes"],
      "Alt+Tab, Alt held: the switcher is up on the previous window", secs=12)
p.wait()
until(lambda d: d["switcher"] is None and d["focused"] == "org.sankasi.notes", "Alt let go: Notes has the focus")
p = keys("down:alt", "tab", "tab", "sleep:12", "up:alt", wait=False)
until(lambda d: d["switcher"] is not None and d["switcher"]["index"] == 2, "Alt+Tab+Tab held: the switcher two along", secs=12)
p.wait()
until(lambda d: d["switcher"] is None and d["focused"] == "org.sankasi.calculator", "... and Alt let go: the Calculator has the focus")
keys("down:alt", "tab", "escape", "up:alt")
until(lambda d: d["switcher"] is None and d["focused"] == "org.sankasi.calculator", "Alt+Tab then Escape: cancelled, the focus stays")
import re
log = lambda: re.sub(r"\x1b\[[0-9;]*m", "", open(f"{o}/compositor.log", errors="replace").read())
keys("super")
until(lambda d: "Super tap toggled the Ask Sankasi package" in log(), "Super alone toggles the Ask Sankasi package")
until(lambda d: "namespace=ciyora-overlay" in log().split("Super tap toggled the Ask Sankasi package", 1)[-1],
      "... and its overlay surface maps")
keys("super")
until(lambda d: log().count("Super tap toggled the Ask Sankasi package") >= 2 and "layer surface destroyed" in log().split("Super tap toggled the Ask Sankasi package")[-1],
      "Super again closes it")
sys.exit(1 if fail else 0)
PY
    cp "$o/frame.png" "$o/last-frame.png" 2>/dev/null || true
    kill $comp 2>/dev/null || true
    wait 2>/dev/null || true
    return $rc
}

fail=0
session default '{"schema": 1}' default || fail=1
[ $fail = 0 ] && echo "PASS window keys e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
