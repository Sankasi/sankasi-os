#!/bin/sh
# DP7 banners end to end (no GPU, no seat): the real compositor, headless, with the session's compositor-panels and the
# top bar, notification banner and notification centre packages installed as on the PC. A notification posted to the
# user's store (as any app's `notify` does) brings up the banner package on the Top layer at the top right; it shows
# for a few seconds and closes itself. With Do Not Disturb on, the next notification brings up no banner, and it is in
# the history. Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/notification-banner-e2e.sh [OUT_DIR]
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
mkdir -p "$P" "$OUT/home/.config/sankasi" "$OUT/run" "$OUT/data"
# S3: the session starts only an install signed by a key it trusts: signed copies, as the registry leaves them, and that
# test key trusted (tests/signed_install.py)
sign() {   # $1 the app folder, $2 where it is installed
    PYTHONPATH="$R" python3 -c 'import sys; from tests.signed_install import sign_copy; sign_copy(sys.argv[1], sys.argv[2])' "$1" "$2"
}
TRUSTED=$(PYTHONPATH="$R" python3 -c 'from tests.signed_install import PLATFORM_KEY; print(PLATFORM_KEY)')
# a HOME of its own below must not take away this user's Python packages (cryptography checks the signatures)
USERBASE=$(python3 -c 'import site; print(site.getuserbase())')
export SANKASI_TRUSTED_SIGNING_KEY="$TRUSTED" PYTHONUSERBASE="${PYTHONUSERBASE:-$USERBASE}"
for a in top-bar:org.sankasi.top-bar notification-banner:org.sankasi.notification-banner \
         notification-centre:org.sankasi.notification-centre; do
    sign "$R/apps/${a%%:*}" "$P/${a#*:}"
done
printf '{"schema": 1, "dock": {"use_package_dock": false}}\n' > "$OUT/home/.config/sankasi/layout.json"
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" XDG_DATA_HOME="$OUT/data" SANKASI_NO_LIBSEAT=1 RUST_LOG=info \
    WAYLAND_DISPLAY=wayland-0 PATH="$R/engine/target/debug:$PATH" PYTHONPATH="$R/shell:$R"
timeout 300 "$R/compositor/target/debug/sankasi-compositor" > "$OUT/compositor.log" 2>&1 &
comp=$!
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
timeout 290 python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$comp" \
    > "$OUT/panels.log" 2>&1 &
post() { python3 -c "import sys; from runtime.notification_store import Store; print(Store().post('com.example.mail', sys.argv[1], 'From the e2e test'))" "$1"; }
log() { sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log"; }
until_log() {  # $1 pattern, $2 count at least, $3 seconds
    n=0; while [ "$(log | grep -c "$1")" -lt "$2" ]; do n=$((n+1)); [ $n -gt $(($3 * 4)) ] && return 1; sleep 0.25; done
}
fail=0
until_log 'kind=TopBar' 1 120 || { echo "FAIL: the top bar never came"; fail=1; }
post "New mail" > /dev/null
if until_log 'namespace=ciyora-overlay' 1 90; then echo "ok   a notification brings up the banner (a top-layer overlay)"
else echo "FAIL: no banner surface for a notification"; fail=1; fi
if until_log 'layer surface destroyed' 1 60; then echo "ok   the banner closes itself"
else echo "FAIL: the banner stayed"; fail=1; fi
python3 -c "from runtime.notification_store import Store; Store().set_dnd(True)"
post "During a meeting" > /dev/null
sleep 15
if [ "$(log | grep -c 'namespace=ciyora-overlay')" -eq 1 ]; then echo "ok   Do Not Disturb: no banner"
else echo "FAIL: a banner came while Do Not Disturb was on"; fail=1; fi
python3 -c "
from runtime.notification_store import Store
t = [i['title'] for i in Store().items()]
assert t == ['During a meeting', 'New mail'], t
print('ok   both are in the history')" || fail=1
# Clean up test notifications so they don't persist on the test PC
python3 -c "from runtime.notification_store import Store; Store().clear()" 2>/dev/null || true
kill $comp 2>/dev/null || true
wait 2>/dev/null || true
[ $fail = 0 ] && echo "PASS notification banner e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
